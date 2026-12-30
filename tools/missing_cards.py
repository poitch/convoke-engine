#!/usr/bin/env python3
"""Compare Scryfall's "oracle cards" bulk file with what XMage can make.

    python3 -I missing_cards.py <oracle cards file> <xmage checkout> [<newer checkout>] --out <folder> [--today yyyy-mm-dd]

The bulk file may be a JSON array, one JSON object per line, or an API list; gzipped or not.
xmage_cards.py has to be in the same folder as this script.

Writes to the folder:
  missing.tsv     every missing card, by group, and in each the most played first
  mechanics.md    missing Commander cards by the mechanic that holds them up
  respelled.tsv   cards XMage has whose Scryfall name our engine would not find
  xmage_only.tsv  names of XMage's that are no Scryfall card (a check on the matching)

Notes on the data: `games`, `set` and `released_at` belong to the one printing Scryfall chose for the
file. A card is taken to be on paper if that printing is, or if it is legal in Commander.
"""
import argparse, collections, datetime, gzip, importlib.util, io, json, os, re, sys, unicodedata

here = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location('xmage_cards', os.path.join(here, 'xmage_cards.py'))
xc = importlib.util.module_from_spec(spec)
spec.loader.exec_module(xc)

# Objects that are not cards one plays with.
NOT_CARDS = {'art_series', 'token', 'double_faced_token', 'emblem', 'front_card'}
SPECIAL = {'planar': 'planes and phenomena', 'scheme': 'schemes', 'vanguard': 'vanguard avatars'}
WHOLE = {'split'}  # both halves are in XMage's name; of the rest only the front is

# What a card needs that is a mechanic of its own, by its text or type. First match does not win: a
# card can need several.
PHRASES = [
    ('stickers', r'\bsticker(?:s|ed)?\b|\{TK\}|ticket counter'),
    ('attractions', r'\battractions?\b'),
    ('contraptions', r'\bcontraptions?\b'),
    ('the draft itself (Conspiracy)', r'\bdraft(?:ed|ing|s)?\b|\bhidden agenda\b'),
    ('face-down 2/2 Cybermen', r'2/2 Cyberman'),
    ('swapping text boxes', r'\btext box'),
    ('changing words in text', r'change the text of|swap the text'),
    ('changing a die roll already made', r'increase or decrease the result|exchange one result'),
    ('ante', r'\bante\b'),
    ('dexterity', r'from a height|\bflips? .{0,40} onto the (?:battlefield|table)'),
    ('subgames', r'\bsubgame'),
    ('host and augment', r'\baugment\b|\bhost\b'),
]
# Asked only of cards that are not on paper.
DIGITAL = [
    ('perpetual changes', r'\bperpetually\b'),
    ('conjure', r'\bconjures?\b'),
    ('seek', r'\bseeks?\b'),
    ('spellbooks', r'\bspellbook\b'),
    ('intensity', r'\bintensity\b|\bintensif'),
]


def cards(path):
    f = open(path, 'rb')
    if f.read(2) == b'\x1f\x8b':
        f.close()
        f = gzip.open(path, 'rb')
    else:
        f.seek(0)
    text = io.TextIOWrapper(f, encoding='utf-8')
    whole, opened = None, ''
    for line in text:
        s = line.strip().rstrip(',')
        if s == '[':
            opened = s
        if s in ('', '[', ']'):
            continue
        try:
            c = json.loads(s)
        except ValueError:
            # It goes over several lines, so all of it is read at once, with what came before.
            whole = opened + line + text.read()
            break
        if isinstance(c, list):
            yield from c
        elif c.get('object') == 'list':
            yield from (x for x in c['data'] if isinstance(x, dict))
        else:
            yield c
    if whole is not None:
        c = json.loads(whole)
        yield from (c['data'] if isinstance(c, dict) else c)


FOLD = str.maketrans({'’': "'", '‘': "'", '“': '"', '”': '"', 'Æ': 'Ae', 'æ': 'ae', 'Œ': 'Oe', 'œ': 'oe', 'ø': 'o', 'Ø': 'O', 'ß': 'ss', '–': '-', '—': '-', '‑': '-'})


def fold(s):
    s = unicodedata.normalize('NFKD', s.translate(FOLD))
    return ''.join(c for c in s if not unicodedata.combining(c)).lower()


def squash(s):
    return re.sub(r'[^a-z0-9/]', '', fold(s).replace('&', 'and'))


# Our engine's own folding (plain_name in src/game.rs), to see what it would find.
def plain(name):
    out = []
    for c in name.lower().replace(' / ', ' // '):
        if 'à' <= c <= 'å' or c == 'ā': c = 'a'
        elif c == 'æ': c = 'ae'
        elif c == 'ç': c = 'c'
        elif 'è' <= c <= 'ë' or c == 'ē': c = 'e'
        elif 'ì' <= c <= 'ï' or c == 'ī': c = 'i'
        elif c == 'ñ': c = 'n'
        elif 'ò' <= c <= 'ö' or c in 'øō': c = 'o'
        elif 'ù' <= c <= 'ü' or c == 'ū': c = 'u'
        elif c in 'ýÿ': c = 'y'
        elif c == '꞉': c = ''
        elif c in '’‘': c = "'"
        elif c in '“”': c = '"'
        out.append(c)
    return ''.join(out)


def text(c):
    t = [c.get('oracle_text') or ''] + [f.get('oracle_text') or '' for f in c.get('card_faces', [])]
    return '\n'.join(x for x in t if x)


def forms(c):
    """The names XMage could have the card under."""
    name = c['name']
    if ' // ' not in name:
        return [name]
    front = name.split(' // ')[0]
    return [name] if c['layout'] in WHOLE else [front, name]


def index(x):
    by = {}
    for name, (st, cls, where) in xc.names(x).items():
        if st == 'class_only':
            continue
        for k in (fold(name), '~' + squash(name)):
            if k not in by or xc.RANK.index(st) < xc.RANK.index(by[k][0]):
                by[k] = (st, name, cls, where)
    return by


def find(by, c):
    """(status, XMage's name, class, how it matched)"""
    best = None
    for how, key in (('name', fold), ('spelling', lambda n: '~' + squash(n))):
        for n in forms(c):
            hit = by.get(key(n))
            if hit and (best is None or xc.RANK.index(hit[0]) < xc.RANK.index(best[0])):
                best = (hit[0], hit[1], hit[2], how)
        if best and best[0] == 'ok':
            break
    return best


def main():
    args = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    args.add_argument('bulk', help='Scryfall\'s "oracle cards" file')
    args.add_argument('checkout', help='of the XMage in use')
    args.add_argument('newer', nargs='?', help='a checkout of a newer one')
    args.add_argument('--out', required=True, help='the folder to write to')
    args.add_argument('--today', default=datetime.date.today().isoformat(), help='yyyy-mm-dd')
    args = args.parse_args()
    bulk, out, today = args.bulk, args.out, args.today
    ours, newer = xc.load(args.checkout), xc.load(args.newer) if args.newer else None
    os.makedirs(out, exist_ok=True)
    a, b = index(ours), index(newer) if newer else {}
    last_set = max(s['date'] for s in ours['sets'].values() if s['date'] <= today)

    kinds, have, missing, respelled, used = collections.Counter(), [], [], [], set()
    has_kw, lacks_kw = collections.Counter(), collections.Counter()
    phrase_have = collections.Counter()
    total = 0
    for c in cards(bulk):
        total += 1
        lay, typ = c['layout'], c.get('type_line') or ''
        hit = find(a, c)
        if hit and hit[0] == 'ok':
            used.add(hit[1])
        if lay in NOT_CARDS or c['set_type'] in ('token', 'minigame') or re.match(r'(Token|Emblem|Card|Stickers|Dungeon|Hero|Boss)\b', typ) and not c.get('mana_cost'):
            kinds['sticker sheets' if typ == 'Stickers' else 'dungeons' if typ.startswith('Dungeon') else 'tokens, emblems, art cards and the like'] += 1
            continue
        if lay in SPECIAL:
            kinds[SPECIAL[lay] + (' (XMage has it)' if hit and hit[0] == 'ok' else '')] += 1
            continue
        cmd = c['legalities'].get('commander')
        stamp, joke = c.get('security_stamp'), c['set_type'] == 'funny' or c.get('border_color') == 'silver'
        unreleased = c['released_at'] > today and not c.get('reprint')
        paper = 'paper' in c['games'] or cmd in ('legal', 'banned')
        if cmd == 'legal': group = 'commander'
        elif cmd == 'banned': group = 'banned in commander'
        elif unreleased and not joke: group = 'not out yet'
        elif not paper: group = 'digital only'
        elif stamp == 'acorn' or joke: group = 'un-cards'
        else: group = 'other paper cards'
        if c['set_type'] == 'memorabilia' : group = 'memorabilia'
        t = text(c)
        plain_text = re.sub(r'\([^()]*\)', '', t) + '\n' + typ
        needs = [n for n, r in PHRASES + (DIGITAL if group == 'digital only' else []) if re.search(r, plain_text, re.I)]
        rec = dict(c=c, group=group, hit=hit, needs=needs, t=t, paper=paper, unreleased=unreleased)
        ok = bool(hit and hit[0] == 'ok')
        for k in c.get('keywords', []):
            (has_kw if ok else lacks_kw)[k] += 1
        if ok:
            have.append(rec)
            for n in needs: phrase_have[n] += 1
            if xc.engine_sees(ours, plain(c['name'])) != 'yes':
                respelled.append(rec)
        else:
            missing.append(rec)
    # A keyword counts as missing from XMage when next to none of its cards are there. Those of one or
    # two cards are flavour words, which Scryfall lists with the keywords, and not mechanics.
    said = {'Open an Attraction', 'Roll to Visit Your Attractions', 'Hidden agenda', 'Double agenda', 'Augment', 'Intensity'}
    new_kw = {k for k, n in lacks_kw.items() if n >= 3 and k not in said and has_kw[k] <= max(1, n // 10)}
    # Sets the newer XMage has more cards of than ours: work on them goes on.
    going = collections.Counter(r['c']['set'] for r in missing if b and (find(b, r['c']) or ('',))[0] == 'ok')

    for r in missing:
        c, hit = r['c'], r['hit']
        nw = find(b, c) if b else None
        r['in_newer'] = bool(nw and nw[0] == 'ok')
        r['needs'] += ['keyword: ' + k for k in c.get('keywords', []) if k in new_kw]
        why = []
        if r['in_newer']: why.append('in the newer XMage')
        if r['unreleased']: why.append('not released yet')
        if hit: why.append({'commented': 'switched off in XMage', 'unfinished': 'unfinished in XMage'}.get(hit[0], hit[0]))
        if c.get('security_stamp') == 'acorn' or r['group'] == 'un-cards': why.append('Un-set')
        if not r['paper']: why.append('digital only')
        if r['needs']: why.append('mechanic: ' + ', '.join(r['needs']))
        if not r['unreleased'] and not r['in_newer'] and c['released_at'] > last_set and not c.get('reprint'): why.append('newer than our XMage')
        if not why and going[c['set']]: why.append('XMage is still working on this set')
        r['why'] = why or ['not done']
    rank = lambda r: (r['c'].get('edhrec_rank') or 10**9, r['c']['name'])
    order = ['commander', 'banned in commander', 'not out yet', 'other paper cards', 'un-cards', 'digital only', 'memorabilia']
    missing.sort(key=lambda r: (order.index(r['group']),) + rank(r))

    with open(os.path.join(out, 'missing.tsv'), 'w', encoding='utf-8') as f:
        print('group', 'edhrec_rank', 'name', 'type', 'set', 'released', 'reprint', 'commander', 'paper', 'why', 'keywords', 'text', sep='\t', file=f)
        for r in missing:
            c = r['c']
            print(r['group'], c.get('edhrec_rank') or '', c['name'], c.get('type_line', ''), c['set'].upper(), c['released_at'], 'yes' if c.get('reprint') else 'no', c['legalities'].get('commander'), 'yes' if r['paper'] else 'no',
                  '; '.join(r['why']), ', '.join(c.get('keywords', [])), r['t'].replace('\n', ' / ').replace('\t', ' '), sep='\t', file=f)
    with open(os.path.join(out, 'respelled.tsv'), 'w', encoding='utf-8') as f:
        for r in sorted(respelled, key=rank):
            print(r['group'], r['c'].get('edhrec_rank') or '', r['c']['name'], r['hit'][1], r['hit'][3], xc.engine_sees(ours, plain(r['c']['name'])), sep='\t', file=f)
    with open(os.path.join(out, 'xmage_only.tsv'), 'w', encoding='utf-8') as f:
        for name, (st, cls, where) in sorted(xc.names(ours).items()):
            if st == 'ok' and name not in used:
                print(name, cls, ','.join(where[:6]), sep='\t', file=f)

    say = []
    say.append('%d objects in the file; left out: %s' % (total, dict(kinds)))
    g_have, g_miss = collections.Counter(r['group'] for r in have), collections.Counter(r['group'] for r in missing)
    say.append('| group | cards | in XMage | missing | of those in the newer XMage |\n|---|---|---|---|---|')
    for g in order:
        if g_have[g] + g_miss[g]:
            say.append('| %s | %d | %d | %d | %d |' % (g, g_have[g] + g_miss[g], g_have[g], g_miss[g], sum(r['in_newer'] for r in missing if r['group'] == g)))
    say.append('newest set of our XMage that is out: %s; keywords it has next to none of: %s' % (last_set, ', '.join('%s (%d of %d)' % (k, has_kw[k], has_kw[k] + lacks_kw[k]) for k in sorted(new_kw, key=lambda k: -lacks_kw[k]))))
    print('\n'.join(say))

    left = [r for r in missing if r['group'] == 'commander' and not r['in_newer']]
    bands = [1000, 2500, 5000, 10000, 15000, 20000, 25000, 10**10]
    in_band = lambda rs, lo, hi: sum(lo < (r['c'].get('edhrec_rank') or 10**9) <= hi for r in rs)
    cmd_have, cmd_miss = ([r for r in x if r['group'] == 'commander'] for x in (have, missing))
    band = ['| EDHREC rank | cards | missing | missing in the newer XMage too |', '|---|---|---|---|']
    for lo, hi in zip([0] + bands, bands):
        band.append('| %s | %d | %d | %d |' % ('%d to %d' % (lo + 1, hi) if hi < 10**9 else 'later or none', in_band(cmd_have + cmd_miss, lo, hi), in_band(cmd_miss, lo, hi), in_band(left, lo, hi)))
    per = collections.Counter(r['c']['set'] for r in cmd_miss)
    all_of = collections.Counter(r['c']['set'] for r in cmd_have + cmd_miss)
    still = collections.Counter(r['c']['set'] for r in left)
    title = {r['c']['set']: (r['c']['set_name'], r['c']['released_at']) for r in missing}
    by_set = ['| set | out | Commander cards in the file | missing | in the newer XMage too |', '|---|---|---|---|---|']
    for k, n in per.most_common():
        by_set.append('| %s (%s) | %s | %d | %d | %d |' % (title[k][0], k.upper(), title[k][1], all_of[k], n, still[k]))
    print('\n'.join(band)); print('\n'.join(by_set[:16]))
    groups = collections.defaultdict(list)
    for r in left:
        for n in r['needs'] or ['nothing special']:
            groups[n].append(r)
    with open(os.path.join(out, 'mechanics.md'), 'w', encoding='utf-8') as f:
        f.write('\n'.join(say) + '\n\n# Missing cards legal in Commander, by what they need\n\nNot counting those the newer XMage already has. "Nothing else needed" counts cards that need that one mechanic only.\n\n| needs | cards | nothing else needed | best rank | cards of it XMage has |\n|---|---|---|---|---|\n')
        for n, rs in sorted(groups.items(), key=lambda x: -len(x[1])):
            k = n[9:] if n.startswith('keyword: ') else None
            f.write('| %s | %d | %d | %s | %s |\n' % (n, len(rs), sum(len(r['needs']) <= 1 for r in rs), min((r['c']['edhrec_rank'] for r in rs if r['c'].get('edhrec_rank')), default='none'), has_kw[k] if k else phrase_have[n] if n != 'nothing special' else ''))
        f.write('\n# Missing cards legal in Commander, by how much they are played\n\n' + '\n'.join(band) + '\n\n# The same, by set\n\n' + '\n'.join(by_set) + '\n\n# The cards\n')
        for n, rs in sorted(groups.items(), key=lambda x: -len(x[1])):
            f.write('\n## %s (%d)\n\n' % (n, len(rs)))
            for r in sorted(rs, key=rank):
                f.write('- %s %s, %s (%s %s)%s\n' % (r['c'].get('edhrec_rank') or 'no rank', r['c']['name'], r['c'].get('type_line'), r['c']['set'].upper(), r['c']['released_at'], '' if len(r['needs']) <= 1 else ' also needs ' + ', '.join(m for m in r['needs'] if m != n)))
    print('mechanics:', [(n, len(rs)) for n, rs in sorted(groups.items(), key=lambda x: -len(x[1]))][:40])
    print('spelled so that our engine misses it:', len(respelled), '; names only XMage has: see xmage_only.tsv')


if __name__ == '__main__':
    main()
