#!/usr/bin/env python3
"""List every card name XMage can make, from the source of a checkout.

    python3 -I xmage_cards.py <xmage checkout> [--out names.tsv]

Reads Mage.Sets/src/mage/sets/*.java, honoring comments and the lists some sets keep of cards
they take out again (`unfinished` + cards.removeIf), and checks that each card's class exists.

Columns of the output: status, name, class, sets (code:number, ...), what the engine makes of it.
  ok          a set lists it and its class exists
  no_class    a set lists it, its class does not exist
  commented   only in commented-out lines
  unfinished  listed, then removed by the set itself
  class_only  a card class that no set lists
The last column is what the engine's own reading of the set files (`Data::cards` in src/vm/host.rs) gives,
which is simpler than the one here: yes, no (not found), broken (found, but there is no class to make).
"""
import argparse, collections, os, re, sys

CARD = re.compile(r'new\s+(?:ExpansionSet\.)?SetCardInfo\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*"?([^",]+)"?\s*,\s*Rarity\.(\w+)\s*,\s*([\w.]+)\.class')
ENGINE = re.compile(r'new (?:ExpansionSet\.)?SetCardInfo\("((?:[^"\\]|\\.)*)",\s*"?([^",]+)"?,\s*Rarity\.(\w+),\s*([\w.]+)\.class')
SET = re.compile(r'super\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*"([^"]*)"\s*,\s*ExpansionSet\.buildDate\((\d+),\s*(\d+),\s*(\d+)\)\s*,\s*SetType\.(\w+)')
TOKENS = re.compile(r'"(?:[^"\\\n]|\\.)*"|\'(?:[^\'\\\n]|\\.)*\'|//[^\n]*|/\*.*?\*/', re.S)


def split_comments(src):
    """The code without comments, and the comments."""
    comments = []
    def f(m):
        t = m.group(0)
        if t[0] == '/':
            comments.append(t)
            return ' '
        return t
    return TOKENS.sub(f, src), '\n'.join(comments)


def unescape(s):
    s = re.sub(r'\\u([0-9a-fA-F]{4})', lambda m: chr(int(m.group(1), 16)), s)
    return re.sub(r'\\(.)', r'\1', s)


def load(root):
    sets_dir = os.path.join(root, 'Mage.Sets/src/mage/sets')
    cards_dir = os.path.join(root, 'Mage.Sets/src/mage/cards')
    basics = os.path.join(root, 'Mage/src/main/java/mage/cards/basiclands')
    classes = {}
    for d in sorted(os.listdir(cards_dir)):
        p = os.path.join(cards_dir, d)
        if os.path.isdir(p):
            for f in os.listdir(p):
                if f.endswith('.java'):
                    classes['mage.cards.%s.%s' % (d, f[:-5])] = os.path.join(p, f)
    for f in os.listdir(basics):
        if f.endswith('.java') and f != 'BasicLand.java':
            classes['mage.cards.basiclands.' + f[:-5]] = os.path.join(basics, f)

    sets, rows, engine = {}, [], collections.defaultdict(list)
    for f in sorted(os.listdir(sets_dir)):
        if not f.endswith('.java'):
            continue
        src = open(os.path.join(sets_dir, f), encoding='utf-8').read()
        code, comments = split_comments(src)
        m = SET.search(code)
        if not m:
            print('no set header in', f, file=sys.stderr)
            continue
        sc = m.group(2)
        sets[sc] = dict(name=unescape(m.group(1)), date='%s-%02d-%02d' % (m.group(3), int(m.group(4)), int(m.group(5))), type=m.group(6), file=f)
        gone = set()
        if re.search(r'\bcards\.removeIf\(\s*\w+\s*->\s*(\w+)\.contains\(', code):
            var = re.search(r'\bcards\.removeIf\(\s*\w+\s*->\s*(\w+)\.contains\(', code).group(1)
            lst = re.search(r'\b%s\s*=\s*Arrays\.asList\((.*?)\)\s*;' % var, code, re.S)
            gone = {unescape(x) for x in re.findall(r'"((?:[^"\\]|\\.)*)"', lst.group(1))} if lst else set()
        for text, dead in ((code, False), (comments, True)):
            for c in CARD.finditer(text):
                name, cls = unescape(c.group(1)), c.group(4)
                st = 'commented' if dead else 'unfinished' if name in gone else 'ok' if cls in classes else 'no_class'
                rows.append((st, name, cls, sc, c.group(2)))
        # As the engine does it: of comments it only knows lines that begin with one.
        for c in ENGINE.finditer('\n'.join(l for l in src.splitlines() if not l.lstrip().startswith('//'))):
            engine[c.group(1).replace('\\"', '"').lower()].append(c.group(4))
    return dict(classes=classes, sets=sets, rows=rows, engine=engine)


RANK = ['ok', 'no_class', 'unfinished', 'commented']


def names(x):
    """name -> (best status, class, [set:number])"""
    out = {}
    for st, name, cls, sc, no in x['rows']:
        was = out.get(name)
        if was is None or RANK.index(st) < RANK.index(was[0]):
            out[name] = was = (st, cls, [])
        if was[0] == st:
            was[2].append('%s:%s' % (sc, no))
    listed = {r[2] for r in x['rows'] if r[0] != 'commented'}
    for c in sorted(set(x['classes']) - listed):
        out['class ' + c] = ('class_only', c, [])
    return out


def engine_sees(x, plain):
    found = x['engine'].get(plain) or x['engine'].get(plain.split(' // ')[0])
    if not found:
        return 'no'
    return 'yes' if found[-1] in x['classes'] else 'broken'


if __name__ == '__main__':
    args = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    args.add_argument('checkout', help='of XMage')
    args.add_argument('--out', help='a file for the whole list')
    args = args.parse_args()
    x = load(args.checkout)
    n = names(x)
    if args.out:
        out = open(args.out, 'w', encoding='utf-8')
        for name in sorted(n):
            st, cls, where = n[name]
            print(st, name, cls, ','.join(where[:12]) + (',...' if len(where) > 12 else ''), engine_sees(x, name.lower()), sep='\t', file=out)
    count = collections.Counter(v[0] for v in n.values())
    print('sets %d, printings listed %d, commented out %d' % (len(x['sets']), sum(r[0] != 'commented' for r in x['rows']), sum(r[0] == 'commented' for r in x['rows'])))
    print('card classes %d' % len(x['classes']))
    print('names:', dict(count))
    for st in ('no_class', 'unfinished', 'class_only', 'commented'):
        some = [k for k in sorted(n) if n[k][0] == st]
        print('%s (%d): %s' % (st, len(some), '; '.join(some[:400])))
    odd = collections.defaultdict(set)
    for r in x['rows']:
        if r[0] == 'ok':
            odd[r[2]].add(r[1])
    print('one class, several names:', {k: sorted(v) for k, v in odd.items() if len(v) > 1})
    back = collections.defaultdict(set)
    for r in x['rows']:
        if r[0] == 'ok':
            back[r[1]].add(r[2])
    print('one name, several classes:', {k: sorted(v) for k, v in back.items() if len(v) > 1})
