//! Reads what there is to see in a game at one moment: once for everybody, with who may see what.
//! Numbers of things are the game's own ids here; `desk` gives each viewer their own.
use crate::proto::{Card, Counter, Counters, Ids, Mana, Object, Pile, Player, Step, Sticker, StickerKind, Texts, Turn, Wound, Zone};
use crate::vm::host;
use crate::vm::jdk::items;
use crate::vm::run::{Vm, R};
use crate::vm::value::{Base, Cls, V};
use buffa::Message;
use indexmap::IndexSet;
use rustc_hash::FxHashMap;

/// A set of viewers: a bit for each seat, from the first, and the highest for those who only watch.
pub type Eyes = u32;
pub const WATCH: Eyes = 1 << 31;
pub const ALL: Eyes = u32::MAX;

/// What is remembered of a game from one moment to the next.
#[derive(Default)]
pub struct Known {
    /// Every way a card has read so far, written down. Its number is its place, from 1.
    looks: IndexSet<Box<[u8]>>,
    /// Which card a half of one belongs to.
    pub mains: FxHashMap<u32, u32>,
    /// How XMage writes its constants.
    words: FxHashMap<(Cls, u16), String>,
    pub rounds: Rounds,
}
impl Known {
    pub fn number(&mut self, c: &Card) -> u32 {
        self.looks.insert_full(c.encode_to_vec().into()).0 as u32 + 1
    }
    pub fn look(&self, n: u32) -> Option<Card> {
        Card::decode_from_slice(self.looks.get_index(n.checked_sub(1)? as usize)?).ok()
    }
    /// Hands over what has to be kept, and forgets the rest.
    pub fn sleep(&mut self) -> Vec<Box<[u8]>> {
        (self.mains, self.words) = Default::default();
        std::mem::take(&mut self.looks).into_iter().collect()
    }
    pub fn wake<'b>(&mut self, kept: impl Iterator<Item = &'b [u8]>) {
        self.looks = kept.map(Box::from).collect();
    }
}

/// Turns as people count them. XMage has one count for everybody's.
#[derive(Default, Clone)]
pub struct Rounds(Vec<Counted>);
#[derive(Default, Clone, Copy)]
pub struct Counted {
    pub number: u32,
    seat: usize,
    /// Whether it is besides the usual one that everybody has in a round.
    extra: bool,
    pub round: u32,
    /// The seat, counted from whoever began.
    pub place: u32,
}
impl Rounds {
    pub fn now(&self) -> Counted {
        self.0.last().copied().unwrap_or_default()
    }
    /// It is this turn, by XMage's count, of the player in this one of so many seats.
    pub fn turn(&mut self, number: u32, seat: usize, seats: usize, extra: bool) {
        let last = self.now();
        if (number, seat, extra) == (last.number, last.seat, last.extra) {
            return;
        }
        if number < last.number {
            // A card begins the game anew, or this is a log that has a move in it that was taken back.
            self.0.truncate(self.0.partition_point(|t| t.number < number));
        } else if number == last.number && self.0.iter().rev().skip(1).find(|t| !t.extra).is_none_or(|t| t.seat == last.seat) {
            // XMage counts on before it says whose turn it is. A turn that is skipped has the number of the
            // next one as well, but counts as had.
            self.0.pop();
        }
        // The next round begins with whoever has had their usual turn in this one. This holds whoever is out,
        // and whichever way round the turns go.
        let round = self.now().round.max(1);
        let had = !extra && self.0.iter().any(|t| !t.extra && (t.round, t.seat) == (round, seat));
        let first = self.0.first().map_or(seat, |t| t.seat);
        self.0.push(Counted { number, seat, extra, round: round + had as u32, place: ((seat + seats - first) % seats) as u32 + 1 });
    }
}

/// Something in the game, and who sees it.
pub struct Seen {
    pub object: Object,
    pub to: Eyes,
    /// Who knows which card it is although it lies face down, and that card.
    pub known: Eyes,
    pub card: u32,
}
#[derive(Default)]
pub struct Moment {
    pub players: Vec<Player>,
    pub objects: Vec<Seen>,
    pub turn: Turn,
    pub piles: Vec<(Eyes, Pile)>,
    at: FxHashMap<u32, usize>,
}

impl Moment {
    #[cfg(test)]
    pub fn of(turn: Turn, objects: Vec<Object>) -> Moment {
        let at = objects.iter().enumerate().map(|(i, o)| (o.id, i)).collect();
        Moment { turn, at, objects: objects.into_iter().map(|object| Seen { object, to: ALL, known: 0, card: 0 }).collect(), ..Default::default() }
    }
    pub fn object(&self, id: u32) -> Option<&Seen> {
        self.at.get(&id).map(|i| &self.objects[*i])
    }
    /// Whether any of these see it.
    pub fn sees(&self, eyes: Eyes, id: u32) -> bool {
        self.players.iter().any(|p| p.id == id) || self.at.get(&id).is_some_and(|i| self.objects[*i].to & eyes != 0)
    }
}

/// Cards that come with a question, for whoever is asked.
#[derive(Clone, Debug)]
pub struct Extra {
    pub title: String,
    pub cards: Vec<V>,
}

struct Classes {
    double: Cls,
    half: Cls,
    option: Cls,
    split: Cls,
    permanent: Cls,
    token: Cls,
    spell: Cls,
    card: Cls,
    commander: Cls,
}

/// XMage's markup as plain text.
pub fn plain(t: &str) -> String {
    unmarked(t).trim().to_string()
}
/// The same for a part of a text, which may begin or end with a space.
pub fn unmarked(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(i) = rest.find(['<', '&']) {
        out += &rest[..i];
        rest = &rest[i..];
        if rest.starts_with('<') {
            let Some(end) = rest.find('>') else { break };
            if rest[1..end].trim_end_matches('/').trim().eq_ignore_ascii_case("br") {
                out.push('\n');
            }
            rest = &rest[end + 1..];
        } else {
            const NAMES: &[(&str, &str)] = &[
                ("&mdash;", "—"), ("&ndash;", "–"), ("&bull;", "•"), ("&bull", "•"), ("&quot;", "\""), ("&amp;", "&"), ("&lt;", "<"), ("&gt;", ">"), ("&nbsp;", " "), ("&#39;", "'"),
            ];
            let (from, to) = NAMES.iter().find(|n| rest.starts_with(n.0)).unwrap_or(&("&", "&"));
            out += to;
            rest = &rest[from.len()..];
        }
    }
    out += rest;
    for icon in ["ICON_DUNGEON_ROOM_CURRENT", "ICON_DUNGEON_ROOM_NEXT", "ICON_GOOD", "ICON_BAD", "ICON_RESTRICT", "ICON_REQUIRE"] {
        if out.contains(icon) {
            out = out.replace(icon, "");
        }
    }
    // Things of the same name are told apart by number here, not by the start of their id.
    while let Some(i) = out.match_indices(" [").map(|m| m.0).find(|i| short_id(&out[*i..])) {
        out.replace_range(i..i + 6, "");
    }
    out
}
/// Whether this starts with ` [1a2]`, as XMage writes behind a name.
pub fn short_id(t: &str) -> bool {
    let b = t.as_bytes();
    b.len() >= 6 && b[0] == b' ' && b[1] == b'[' && b[5] == b']' && b[2..5].iter().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

pub struct Reader<'a> {
    pub vm: &'a mut Vm,
    pub game: V,
    state: V,
    known: &'a mut Known,
    /// Players, in the order they sit.
    seats: &'a [u32],
    /// Whoever watches sees everything.
    open: bool,
    /// Nothing is read that only others would see.
    need: Eyes,
    c: Classes,
    /// Spells go by the number of their card.
    spells: FxHashMap<u32, u32>,
    out: Moment,
}

impl<'a> Reader<'a> {
    pub fn new(vm: &'a mut Vm, game: &V, known: &'a mut Known, seats: &'a [u32], open: bool, need: Eyes) -> R<Reader<'a>> {
        let class = |n: &str| match vm.prog.find_str(n) {
            Some(c) => Ok(c),
            None => Err(format!("no class {n}")),
        };
        let classes = || Ok::<_, String>(Classes {
            double: class("mage.cards.DoubleFacedCard")?,
            half: class("mage.cards.DoubleFacedCardHalf")?,
            option: class("mage.cards.CardWithSpellOption")?,
            split: class("mage.cards.SplitCard")?,
            permanent: class("mage.game.permanent.Permanent")?,
            token: class("mage.game.permanent.PermanentToken")?,
            spell: class("mage.game.stack.Spell")?,
            card: class("mage.cards.Card")?,
            commander: class("mage.game.command.Commander")?,
        });
        let c = match classes() {
            Ok(c) => c,
            Err(e) => return Err(vm.fatal(e)),
        };
        let state = vm.call_str(game, "getState", &[])?;
        let mut r = Reader { vm, game: game.clone(), state, known, seats, open, need, c, spells: Default::default(), out: Default::default() };
        let stack = r.get(&r.state.clone(), "getStack")?;
        for x in r.list(&stack)? {
            if r.vm.is_a(&x, r.c.spell)? && !r.is(&x, "isCopy")? {
                let (id, card) = (r.id(&x, "getId")?, r.id(&x, "getSourceId")?);
                let card = r.main(card)?;
                r.spells.insert(id, card);
            }
        }
        Ok(r)
    }

    pub fn get(&mut self, v: &V, what: &str) -> R<V> {
        self.vm.call_str(v, what, &[])
    }
    /// The same, for a method that wants the game as well.
    pub fn now(&mut self, v: &V, what: &str) -> R<V> {
        let g = self.game.clone();
        self.vm.call_str(v, what, &[g])
    }
    pub fn text(&mut self, v: &V, what: &str) -> R<String> {
        match self.get(v, what)? {
            V::Null => Ok(String::new()),
            t => self.vm.str(&t),
        }
    }
    /// What it is called.
    pub fn name(&mut self, id: u32) -> R<String> {
        let g = self.game.clone();
        let player = self.vm.call_str(&g, "getPlayer", &[V::Id(id)])?;
        if !player.is_null() {
            return self.text(&player, "getName");
        }
        let o = self.vm.call_str(&g, "getObject", &[V::Id(id)])?;
        if o.is_null() { Ok(String::new()) } else { self.text(&o, "getName") }
    }
    pub fn id(&mut self, v: &V, what: &str) -> R<u32> {
        Ok(if let V::Id(n) = self.get(v, what)? { n } else { 0 })
    }
    pub fn int(&mut self, v: &V, what: &str) -> R<i32> {
        let n = self.get(v, what)?;
        self.vm.int(&n)
    }
    pub fn is(&mut self, v: &V, what: &str) -> R<bool> {
        Ok(self.get(v, what)?.truthy())
    }
    pub fn list(&mut self, v: &V) -> R<Vec<V>> {
        if v.is_null() { Ok(vec![]) } else { items(self.vm, v) }
    }
    pub fn ids(&mut self, v: &V) -> R<Vec<u32>> {
        Ok(self.list(v)?.iter().filter_map(|x| if let V::Id(n) = x { Some(*n) } else { None }).collect())
    }
    pub fn map(&mut self, v: &V) -> R<Vec<(V, V)>> {
        let V::Obj(h) = v else { return Ok(vec![]) };
        Ok(match &self.vm.heap.get(*h).base {
            Base::Map(m, _) => m.values().cloned().collect(),
            _ => vec![],
        })
    }
    /// A constant the way XMage writes it, such as "Legendary".
    fn word(&mut self, v: &V) -> R<String> {
        let V::Enum(c, i) = v else { return self.vm.str(v) };
        if let Some(w) = self.known.words.get(&(*c, *i)) {
            return Ok(w.clone());
        }
        let w = self.text(v, "toString")?;
        self.known.words.insert((*c, *i), w.clone());
        Ok(w)
    }
    fn words(&mut self, v: &V) -> R<Vec<String>> {
        self.list(v)?.iter().map(|x| self.word(x)).collect()
    }
    /// The number something goes by. A half of a card is the card.
    pub fn main(&mut self, id: u32) -> R<u32> {
        if let Some(m) = self.spells.get(&id).or_else(|| self.known.mains.get(&id)) {
            return Ok(*m);
        }
        let g = self.game.clone();
        let card = self.vm.call_str(&g, "getCard", &[V::Id(id)])?;
        if card.is_null() {
            return Ok(id);
        }
        let main = self.get(&card, "getMainCard")?;
        let main = if main.is_null() { id } else { self.id(&main, "getId")? };
        self.known.mains.insert(id, main);
        Ok(main)
    }
    pub fn seat(&self, player: u32) -> Eyes {
        self.seats.iter().position(|p| *p == player).map_or(0, |i| 1 << i)
    }
    fn watchers(&self) -> Eyes {
        if self.open { WATCH } else { 0 }
    }
    fn counters(&mut self, of: &V) -> R<Counters> {
        let mut all = vec![];
        if !of.is_null() {
            let values = self.get(of, "values")?;
            for c in self.list(&values)? {
                let n = self.int(&c, "getCount")?;
                if n > 0 {
                    all.push(Counter { name: self.text(&c, "getName")?, count: n as u32 });
                }
            }
        }
        Ok(Counters { all })
    }
    fn symbols(&mut self, c: &V) -> R<String> {
        let l = self.get(c, "getManaCostSymbols")?;
        Ok(self.words(&l)?.concat())
    }

    /// How a card, a permanent or a spell reads now, and what XMage adds about it. For one that lies face
    /// down that is not what it notes on commanders, which would say that this is one.
    fn look(&mut self, c: &V, hidden: bool) -> R<(Card, Vec<String>)> {
        let (permanent, token) = (self.vm.is_a(c, self.c.permanent)?, self.vm.is_a(c, self.c.token)?);
        let types = self.now(c, "getCardType")?;
        let (supertypes, subtypes) = (self.now(c, "getSuperType")?, self.now(c, "getSubtype")?);
        let color = self.now(c, "getColor")?;
        let mut card = Card {
            name: self.text(c, "getName")?,
            set: self.text(c, "getExpansionSetCode")?,
            number: self.text(c, "getCardNumber")?,
            token,
            image: self.int(c, "getImageNumber")?.max(0) as u32,
            cost: self.symbols(c)?,
            supertypes: self.words(&supertypes)?,
            types: self.words(&types)?,
            subtypes: self.words(&subtypes)?,
            ..Default::default()
        };
        if card.number == "0" {
            card.number.clear();
        }
        if !token {
            card.image = 0;
        }
        if !color.is_null() {
            for (name, letter) in [("white", 'W'), ("blue", 'U'), ("black", 'B'), ("red", 'R'), ("green", 'G')] {
                if self.vm.field_str(&color, name)?.truthy() {
                    card.colors.push(letter);
                }
            }
        }
        let (power, toughness) = (self.get(c, "getPower")?, self.get(c, "getToughness")?);
        if !power.is_null() && !toughness.is_null() {
            let (p, t) = (self.text(&power, "toString")?, self.text(&toughness, "toString")?);
            if card.types.iter().any(|t| t == "Creature") || card.subtypes.iter().any(|t| t == "Vehicle") || p != "0" || t != "0" {
                (card.power, card.toughness) = (p, t);
            }
        }
        for (what, to) in [("getStartingLoyalty", &mut card.loyalty), ("getStartingDefense", &mut card.defense)] {
            *to = match self.int(c, what)? {
                -1 => String::new(),
                -2 => "X".into(),
                n => n.to_string(),
            };
        }
        // Its rules, then what was noted on it, then XMage's hints.
        let mut notes = vec![];
        let mut noted = vec![];
        if permanent {
            let info = self.vm.field_str(c, "info")?;
            noted.extend(self.map(&info)?);
        }
        let (state, id) = (self.state.clone(), self.get(c, "getId")?);
        let about = self.vm.call_str(&state, "getCardState", &[id])?;
        if !about.is_null() {
            let info = self.get(&about, "getInfo")?;
            noted.extend(self.map(&info)?);
        }
        let noted: Vec<(String, String)> = noted.iter().map(|x| Ok((self.vm.str(&x.0)?, self.vm.str(&x.1)?))).collect::<R<_>>()?;
        let option = self.vm.is_a(c, self.c.option)?;
        let rules = self.now(c, if option { "getSharedRules" } else { "getRules" })?;
        let mut hints = false;
        for r in self.list(&rules)? {
            let r = self.vm.str(&r)?;
            hints |= r.contains("<hintstart/>");
            let note = noted.iter().find(|n| n.1 == r);
            if hidden && note.is_some_and(|n| n.0.starts_with("Commander")) {
                continue;
            }
            let to = if hints || note.is_some() { &mut notes } else { &mut card.rules };
            let r = plain(&r);
            if !r.is_empty() {
                to.push(r);
            }
        }
        Ok((card, notes))
    }
    /// The same for a card with two sides, two halves or an adventure, with the other part in it.
    fn whole(&mut self, c: &V) -> R<(Card, Vec<String>)> {
        let (mut card, notes) = self.look(c, false)?;
        if self.vm.is_a(c, self.c.split)? {
            let (left, right) = (self.get(c, "getLeftHalfCard")?, self.get(c, "getRightHalfCard")?);
            // XMage has the costs of both in one, and the rules of the right half after the left's.
            card.cost = self.symbols(&left)?;
            let right = self.look(&right, false)?.0;
            for r in right.rules.iter().rev() {
                if let Some(i) = card.rules.iter().rposition(|x| x == r) {
                    card.rules.remove(i);
                }
            }
            card.other = right.into();
            return Ok((card, notes));
        }
        // What it becomes is only made when it flips.
        let flips = if self.is(c, "isFlipCard")? { self.text(c, "getFlipCardName")? } else { String::new() };
        if !flips.is_empty() && flips != card.name {
            card.other = Card { name: flips, set: card.set.clone(), number: card.number.clone(), ..Default::default() }.into();
            return Ok((card, notes));
        }
        let other = if self.vm.is_a(c, self.c.double)? {
            self.get(c, "getRightHalfCard")?
        } else if self.vm.is_a(c, self.c.option)? {
            self.get(c, "getSpellCard")?
        } else if self.vm.is_a(c, self.c.permanent)? && self.is(c, "isTransformable")? {
            self.get(c, "getOtherFace")?
        } else {
            V::Null
        };
        if self.vm.is_a(&other, self.c.card)? {
            let mut o = self.look(&other, false)?.0;
            o.back = self.vm.is_a(c, self.c.double)?;
            card.other = o.into();
        }
        Ok((card, notes))
    }

    /// Adds something, or who sees it if it is there already.
    fn put(&mut self, s: Seen) -> Option<&mut Object> {
        if (s.to | s.known) & self.need == 0 || s.object.id == 0 {
            return None;
        }
        if let Some(&i) = self.out.at.get(&s.object.id) {
            self.out.objects[i].to |= s.to;
            return None;
        }
        self.out.at.insert(s.object.id, self.out.objects.len());
        self.out.objects.push(s);
        self.out.objects.last_mut().map(|s| &mut s.object)
    }
    /// A card anywhere but on the battlefield and the stack.
    fn card(&mut self, c: &V, zone: Zone, to: Eyes) -> R<u32> {
        let id = self.id(c, "getId")?;
        let id = self.main(id)?;
        if self.out.at.contains_key(&id) || to & self.need == 0 {
            if let Some(&i) = self.out.at.get(&id) {
                self.out.objects[i].to |= to;
            }
            return Ok(id);
        }
        let owner = self.id(c, "getOwnerId")?;
        let mut o = Object { id, zone: Some(zone.into()), owner: Some(owner), ..Default::default() };
        let counters = self.now(c, "getCounters")?;
        o.counters = self.counters(&counters)?.into();
        let hidden = zone == Zone::ZONE_EXILE && self.now(c, "isFaceDown")?.truthy();
        if !hidden {
            let (card, notes) = self.whole(c)?;
            o.card = Some(self.known.number(&card));
            o.notes = Texts { all: notes }.into();
            self.put(Seen { object: o, to, known: 0, card: 0 });
            return Ok(id);
        }
        o.face_down = Some(true);
        let known = self.lookers(c, owner)?;
        let card = if known & self.need == 0 { 0 } else { self.under(c)? };
        self.put(Seen { object: o, to, known, card });
        Ok(id)
    }
    /// Who may look at a card that lies face down.
    fn lookers(&mut self, c: &V, whose: u32) -> R<Eyes> {
        let g = self.game.clone();
        if self.is(&g, "hasEnded")? {
            return Ok(ALL);
        }
        let mut out = self.seat(whose) | self.watchers();
        for (i, p) in self.seats.iter().enumerate() {
            if out & 1 << i == 0 && host::call_static(self.vm, "convoke.Look", "mayLook", &[c.clone(), V::Id(*p), g.clone()])?.truthy() {
                out |= 1 << i;
            }
        }
        Ok(out)
    }
    /// The number of the card that lies face down here.
    fn under(&mut self, c: &V) -> R<u32> {
        let id = self.get(c, "getId")?;
        let g = self.game.clone();
        let card = self.vm.call_str(&g, "getCard", &[id])?;
        if card.is_null() {
            return Ok(0);
        }
        let main = self.get(&card, "getMainCard")?;
        // As it is printed, since what it is now is a card without a name.
        let was = std::mem::replace(&mut self.game, V::Null);
        let out = self.whole(&main);
        self.game = was;
        Ok(self.known.number(&out?.0))
    }
    /// The number of something face down with what it really is, for those who may know. That is what
    /// `c` is or has under it.
    fn beneath(&mut self, c: &V, now: &Card) -> R<u32> {
        let n = self.under(c)?;
        let Some(real) = self.known.look(n) else { return Ok(0) };
        Ok(self.known.number(&Card { other: real.into(), ..now.clone() }))
    }
    /// How big a creature is.
    fn size(&mut self, c: &V, card: &Card, o: &mut Object) -> R<()> {
        if card.types.iter().any(|t| t == "Creature") {
            for (what, to) in [("getPower", &mut o.power), ("getToughness", &mut o.toughness)] {
                let v = self.get(c, what)?;
                *to = Some(self.int(&v, "getValue")?);
            }
        }
        Ok(())
    }

    fn permanent(&mut self, p: &V) -> R<()> {
        let own = self.id(p, "getId")?;
        let id = self.main(own)?;
        let (owner, controller) = (self.id(p, "getOwnerId")?, self.id(p, "getControllerId")?);
        let hidden = self.now(p, "isFaceDown")?.truthy();
        let (mut card, notes) = if hidden { self.look(p, true)? } else { self.whole(p)? };
        if hidden {
            // XMage has a picture for these, which is not a printing.
            (card.name, card.set, card.number, card.image) = Default::default();
        } else if self.is(p, "isTransformed")? {
            card.back = true;
        } else if own != id {
            let g = self.game.clone();
            let c = self.vm.call_str(&g, "getCard", &[V::Id(own)])?;
            card.back = self.vm.is_a(&c, self.c.half)? && self.is(&c, "isBackSide")?;
        }
        let counters = self.now(p, "getCounters")?;
        let mut o = Object {
            id,
            zone: Some(Zone::ZONE_BATTLEFIELD.into()),
            owner: Some(owner),
            controller: Some(controller),
            tapped: Some(self.is(p, "isTapped")?),
            sick: Some(self.is(p, "hasSummoningSickness")?),
            face_down: Some(hidden),
            transformed: Some(self.is(p, "isTransformed")?),
            flipped: Some(self.is(p, "isFlipped")?),
            phased_out: Some(!self.is(p, "isPhasedIn")?),
            copy: Some(self.is(p, "isCopy")?),
            damage: Some(self.int(p, "getDamage")?.max(0) as u32),
            counters: self.counters(&counters)?.into(),
            attached_to: Some(match self.id(p, "getAttachedTo")? {
                0 => 0,
                to => self.main(to)?,
            }),
            notes: Texts { all: notes }.into(),
            ..Default::default()
        };
        self.size(p, &card, &mut o)?;
        let known = if hidden { self.lookers(p, controller)? } else { 0 };
        let below = if known & self.need != 0 { self.beneath(p, &card)? } else { 0 };
        o.card = Some(self.known.number(&card));
        self.put(Seen { object: o, to: ALL, known, card: below });
        Ok(())
    }

    fn stack(&mut self, x: &V) -> R<()> {
        let id = self.id(x, "getId")?;
        let mut o = Object { id, zone: Some(Zone::ZONE_STACK.into()), controller: Some(self.id(x, "getControllerId")?), copy: Some(self.is(x, "isCopy")?), ..Default::default() };
        let g = self.game.clone();
        let source = self.id(x, "getSourceId")?;
        let (ability, mut known, mut below) = if self.vm.is_a(x, self.c.spell)? {
            let ability = self.get(x, "getSpellAbility")?;
            if o.copy != Some(true) {
                o.id = self.main(source)?;
            }
            o.owner = Some(self.id(x, "getOwnerId")?);
            let as_cast = self.now(&ability, "getCharacteristics")?;
            let as_cast = if as_cast.is_null() { x.clone() } else { as_cast };
            let hidden = self.now(x, "isFaceDown")?.truthy();
            let (mut card, notes) = self.look(&as_cast, hidden)?;
            let (mut known, mut below) = (0, 0);
            if hidden {
                (card.name, card.set, card.number, card.image) = Default::default();
                o.face_down = Some(true);
                known = self.lookers(x, o.controller.unwrap_or(0))?;
                let c = self.get(x, "getCard")?;
                if known & self.need != 0 {
                    below = self.beneath(&c, &card)?;
                }
            } else {
                let c = self.vm.call_str(&g, "getCard", &[V::Id(source)])?;
                card.back = self.vm.is_a(&c, self.c.half)? && self.is(&c, "isBackSide")?;
            }
            self.size(&as_cast, &card, &mut o)?;
            o.card = Some(self.known.number(&card));
            o.notes = Texts { all: notes }.into();
            (ability, known, below)
        } else {
            let ability = self.get(x, "getStackAbility")?;
            o.source = Some(match host::call_static(self.vm, "convoke.Look", "source", &[ability.clone(), g.clone()])? {
                V::Id(id) => self.main(id)?,
                _ => 0,
            });
            let from = self.vm.call_str(&g, "getObject", &[V::Id(source)])?;
            let mut card = Card::default();
            let mut name = String::new();
            if !from.is_null() {
                name = self.text(&from, "getName")?;
                card.set = self.text(&from, "getExpansionSetCode")?;
                card.number = self.text(&from, "getCardNumber")?;
                card.token = self.vm.is_a(&from, self.c.token)? || !self.vm.is_a(&from, self.c.card)?;
                if card.number == "0" {
                    card.number.clear();
                }
                if card.token {
                    card.image = self.int(&from, "getImageNumber")?.max(0) as u32;
                }
                if self.vm.is_a(&from, self.c.permanent)? {
                    card.back = self.is(&from, "isTransformed")?;
                }
                if self.vm.is_a(&from, self.c.card)? && self.now(&from, "isFaceDown")?.truthy() {
                    (name, card.set, card.number) = Default::default();
                }
            }
            let rule = self.vm.call_str(&ability, "getRule", &[V::str(&name)])?;
            card.name = name;
            card.rules = vec![plain(&self.vm.str(&rule)?)];
            o.card = Some(self.known.number(&card));
            (ability, 0, 0)
        };
        let targets = host::call_static(self.vm, "convoke.Look", "targets", &[ability.clone(), g.clone()])?;
        let mut all = vec![];
        for t in self.ids(&targets)? {
            all.push(self.main(t)?);
        }
        o.targets = Ids { all }.into();
        let x = host::call_static(self.vm, "convoke.Look", "x", &[ability.clone(), g])?;
        o.x = Some(self.vm.int(&x)?.max(0));
        let modes = host::call_static(self.vm, "convoke.Look", "modes", &[ability])?;
        for m in self.list(&modes)? {
            let m = plain(&self.vm.str(&m)?);
            o.notes.get_or_insert_default().all.push(format!("Chosen: {m}"));
        }
        if known & self.need == 0 {
            (known, below) = (0, 0);
        }
        self.put(Seen { object: o, to: ALL, known, card: below });
        Ok(())
    }

    fn command(&mut self, x: &V) -> R<()> {
        let controller = self.id(x, "getControllerId")?;
        if self.vm.is_a(x, self.c.commander)? {
            let id = self.get(x, "getSourceId")?;
            let g = self.game.clone();
            let card = self.vm.call_str(&g, "getCard", &[id])?;
            if !card.is_null() {
                let id = self.card(&card, Zone::ZONE_COMMAND, ALL)?;
                if let Some(&i) = self.out.at.get(&id) {
                    self.out.objects[i].object.controller = Some(controller);
                }
            }
            return Ok(());
        }
        // An emblem, a dungeon or a plane.
        let abilities = self.get(x, "getAbilities")?;
        let rules = self.get(&abilities, "getRules")?;
        let mut card = Card { name: self.text(x, "getName")?, set: self.text(x, "getExpansionSetCode")?, token: true, image: self.int(x, "getImageNumber")?.max(0) as u32, ..Default::default() };
        for r in self.list(&rules)? {
            card.rules.push(plain(&self.vm.str(&r)?));
        }
        let o = Object {
            id: self.id(x, "getId")?, zone: Some(Zone::ZONE_COMMAND.into()), owner: Some(controller), controller: Some(controller), card: Some(self.known.number(&card)), ..Default::default()
        };
        self.put(Seen { object: o, to: ALL, known: 0, card: 0 });
        Ok(())
    }

    pub fn zone_of(&mut self, c: &V) -> R<Zone> {
        let (state, id) = (self.state.clone(), self.get(c, "getId")?);
        let z = self.vm.call_str(&state, "getZone", &[id])?;
        let name = if let V::Enum(c, i) = z { self.vm.class(c).consts[i as usize].str() } else { "" };
        Ok(match name {
            "HAND" => Zone::ZONE_HAND,
            "LIBRARY" => Zone::ZONE_LIBRARY,
            "BATTLEFIELD" => Zone::ZONE_BATTLEFIELD,
            "GRAVEYARD" => Zone::ZONE_GRAVEYARD,
            "EXILED" => Zone::ZONE_EXILE,
            "STACK" => Zone::ZONE_STACK,
            "COMMAND" => Zone::ZONE_COMMAND,
            _ => Zone::ZONE_OUTSIDE,
        })
    }
    /// Cards shown for now.
    fn pile(&mut self, title: String, cards: &[V], to: Eyes, secret: bool) -> R<()> {
        let mut pile = Pile { title, secret, ..Default::default() };
        for c in cards {
            let id = self.id(c, "getId")?;
            let id = self.main(id)?;
            if !self.out.at.contains_key(&id) {
                let zone = self.zone_of(c)?;
                self.card(c, zone, to)?;
            } else {
                self.out.objects[self.out.at[&id]].to |= to;
            }
            pile.objects.push(id);
        }
        if !pile.objects.is_empty() {
            self.out.piles.push((to, pile));
        }
        Ok(())
    }
    fn piles(&mut self, of: &V, to: Eyes, secret: bool, outside: bool) -> R<()> {
        for (name, cards) in self.map(of)? {
            let cards = self.now(&cards, "getCards")?;
            let cards = self.list(&cards)?;
            if outside && !cards.iter().map(|c| self.zone_of(c)).collect::<R<Vec<_>>>()?.contains(&Zone::ZONE_OUTSIDE) {
                continue;
            }
            let name = self.vm.str(&name)?;
            self.pile(plain(&name), &cards, to, secret)?;
        }
        Ok(())
    }

    fn player(&mut self, id: u32, p: &V) -> R<Player> {
        let g = self.game.clone();
        let (hand, library, pool) = (self.get(p, "getHand")?, self.get(p, "getLibrary")?, self.get(p, "getManaPool")?);
        let mut n = [0; 6];
        // Mana that can only be spent on some things is kept apart.
        let only = self.get(&pool, "getConditionalMana")?;
        for mana in std::iter::once(pool.clone()).chain(self.list(&only)?) {
            for (n, what) in n.iter_mut().zip(["getWhite", "getBlue", "getBlack", "getRed", "getGreen", "getColorless"]) {
                *n += self.int(&mana, what)?.max(0) as u32;
            }
        }
        let mut titles = vec![];
        for (what, title) in [("getMonarchId", "Monarch"), ("getInitiativeId", "Initiative")] {
            if self.id(&g, what)? == id {
                titles.push(title.to_string());
            }
        }
        let all = self.get(p, "getDesignations")?;
        for d in self.list(&all)? {
            titles.push(self.text(&d, "getName")?);
        }
        let counters = self.get(p, "getCountersAsCopy")?;
        Ok(Player {
            id,
            name: Some(self.text(p, "getName")?),
            life: Some(self.int(p, "getLife")?),
            hand: Some(self.int(&hand, "size")?.max(0) as u32),
            library: Some(self.int(&library, "size")?.max(0) as u32),
            mana: Mana { white: n[0], blue: n[1], black: n[2], red: n[3], green: n[4], colorless: n[5], ..Default::default() }.into(),
            counters: self.counters(&counters)?.into(),
            titles: Texts { all: titles }.into(),
            // Whoever won or drew is not "in the game" to XMage either.
            out: Some(!self.is(p, "isInGame")? && !self.is(p, "hasWon")? && !self.is(p, "hasDrew")?),
            computer: Some(!self.is(p, "isHuman")?),
            ..Default::default()
        })
    }

    fn combat(&mut self) -> R<()> {
        let c = self.get(&self.state.clone(), "getCombat")?;
        let groups = self.get(&c, "getGroups")?;
        for g in self.list(&groups)? {
            let whom = self.id(&g, "getDefenderId")?;
            let whom = self.main(whom)?;
            let (attackers, blockers) = (self.get(&g, "getAttackers")?, self.get(&g, "getBlockers")?);
            let (attackers, blockers) = (self.ids(&attackers)?, self.ids(&blockers)?);
            let mut mains = vec![];
            for a in attackers {
                let a = self.main(a)?;
                mains.push(a);
                if let Some(&i) = self.out.at.get(&a) {
                    self.out.objects[i].object.attacking = Some(whom);
                }
            }
            for b in blockers {
                let b = self.main(b)?;
                if let Some(&i) = self.out.at.get(&b) {
                    self.out.objects[i].object.blocking.get_or_insert_default().all.extend(&mains);
                }
            }
        }
        Ok(())
    }
    /// Spells cast this turn and what commanders have dealt, which XMage has its watchers count.
    fn counts(&mut self) -> R<()> {
        let watchers = self.vm.field_str(&self.state.clone(), "watchers")?;
        for (key, w) in self.map(&watchers)? {
            let key = self.vm.str(&key)?;
            if key.ends_with("CastSpellLastTurnWatcher") {
                let by = self.get(&w, "getAmountOfSpellsCastOnCurrentTurn")?;
                for (p, n) in self.map(&by)? {
                    let n = self.vm.int(&n)?.max(0) as u32;
                    if let Some(p) = self.out.players.iter_mut().find(|x| matches!(p, V::Id(n) if n == x.id)) {
                        p.spells = Some(n);
                    }
                    self.out.turn.storm += n;
                }
            } else if key.contains("CommanderInfoWatcher") {
                let from = self.id(&w, "getSourceId")?;
                let by = self.get(&w, "getDamageToPlayer")?;
                let by = self.map(&by)?;
                if by.is_empty() {
                    continue;
                }
                let g = self.game.clone();
                let c = self.vm.call_str(&g, "getCard", &[V::Id(from)])?;
                let name = if c.is_null() { String::new() } else { self.text(&c, "getName")? };
                for (p, n) in by {
                    let damage = self.vm.int(&n)?.max(0) as u32;
                    if let Some(p) = self.out.players.iter_mut().find(|x| matches!(p, V::Id(n) if n == x.id)) {
                        p.wounds.get_or_insert_default().all.push(Wound { from: name.clone(), damage });
                    }
                }
            }
        }
        Ok(())
    }

    /// What is stuck on things, and the sheets it is from. Few games have any.
    fn stickers(&mut self) -> R<()> {
        let kept = self.vm.call_str(&self.state.clone(), "getValue", &[V::str("stickers")])?;
        if kept.is_null() {
            return Ok(());
        }
        let g = self.game.clone();
        let mut players = std::mem::take(&mut self.out.players);
        for p in &mut players {
            let sheets = host::call_static(self.vm, "convoke.stickers.Stickers", "sheets", &[V::Id(p.id), g.clone()])?;
            for s in self.list(&sheets)? {
                p.sheets.get_or_insert_default().all.push(self.text(&s, "getName")?);
            }
        }
        self.out.players = players;
        let stuck = self.vm.call_str(&kept, "getStuck", &[])?;
        for s in self.list(&stuck)? {
            let on = self.id(&s, "getOn")?;
            let Some(&i) = self.out.at.get(&on) else { continue };
            let s = self.get(&s, "getSticker")?;
            let kind = self.get(&s, "getKind")?;
            let kind = match self.word(&kind)?.as_str() {
                "name" => StickerKind::STICKER_KIND_NAME,
                "art" => StickerKind::STICKER_KIND_ART,
                "ability" => StickerKind::STICKER_KIND_ABILITY,
                _ => StickerKind::STICKER_KIND_SIZE,
            };
            let sheet = self.get(&s, "getSheet")?;
            let new = Sticker { kind: kind.into(), text: self.text(&s, "getText")?, sheet: self.text(&sheet, "getName")?, ..Default::default() };
            self.out.objects[i].object.stickers.get_or_insert_default().all.push(new);
        }
        Ok(())
    }

    /// The junkyards, and how many Attractions everyone has left to open. Few games have any.
    fn attractions(&mut self) -> R<()> {
        let kept = self.vm.call_str(&self.state.clone(), "getValue", &[V::str("attractions")])?;
        if kept.is_null() {
            return Ok(());
        }
        let g = self.game.clone();
        let mut players = std::mem::take(&mut self.out.players);
        for p in &mut players {
            let left = host::call_static(self.vm, "convoke.attractions.Attractions", "left", &[V::Id(p.id), g.clone()])?;
            p.attractions = u32::try_from(self.vm.int(&left)?).ok();
        }
        self.out.players = players;
        let junk = self.vm.call_str(&kept, "getJunkyard", &[])?;
        for id in self.list(&junk)? {
            let card = self.vm.call_str(&g, "getCard", &[id])?;
            if !card.is_null() {
                self.card(&card, Zone::ZONE_COMMAND, ALL)?;
            }
        }
        Ok(())
    }

    /// Everything, with cards that only this question shows to those eyes.
    pub fn read(&mut self, extra: &[Extra], asked: Eyes, waiting: u32) -> R<Moment> {
        let (g, state) = (self.game.clone(), self.state.clone());
        let mut players = vec![];
        let mut commanders = vec![];
        for id in self.seats {
            let p = self.vm.call_str(&g, "getPlayer", &[V::Id(*id)])?;
            let mine = self.get(&p, "getCommandersIds")?;
            commanders.extend(self.ids(&mine)?);
            players.push((*id, p));
        }
        for (id, p) in &players {
            let p = self.player(*id, p)?;
            self.out.players.push(p);
        }
        let command = self.get(&state, "getCommand")?;
        for x in self.list(&command)? {
            self.command(&x)?;
        }
        let field = self.get(&state, "getBattlefield")?;
        let all = self.get(&field, "getAllPermanents")?;
        for x in self.list(&all)? {
            self.permanent(&x)?;
        }
        // The stack has its newest first.
        let stack = self.get(&state, "getStack")?;
        for x in self.list(&stack)?.iter().rev() {
            self.stack(x)?;
        }
        for (_, p) in &players {
            let pile = self.get(p, "getGraveyard")?;
            let pile = self.now(&pile, "getCards")?;
            for c in self.list(&pile)? {
                self.card(&c, Zone::ZONE_GRAVEYARD, ALL)?;
            }
        }
        let exile = self.get(&state, "getExile")?;
        let zones = self.get(&exile, "getExileZones")?;
        for z in self.list(&zones)? {
            let name = plain(&self.text(&z, "getName")?);
            let cards = self.now(&z, "getCards")?;
            for c in self.list(&cards)? {
                let id = self.card(&c, Zone::ZONE_EXILE, ALL)?;
                if let Some(&i) = self.out.at.get(&id) {
                    self.out.objects[i].object.pile = Some(name.clone());
                }
            }
        }
        for (id, p) in &players {
            let mut to = self.seat(*id) | self.watchers();
            let by = self.id(p, "getTurnControlledBy")?;
            to |= self.seat(by);
            if to & self.need != 0 {
                let hand = self.get(p, "getHand")?;
                let hand = self.now(&hand, "getCards")?;
                for c in self.list(&hand)? {
                    self.card(&c, Zone::ZONE_HAND, to)?;
                }
                let outside = self.get(p, "getSideboard")?;
                let outside = self.now(&outside, "getCards")?;
                for c in self.list(&outside)? {
                    self.card(&c, Zone::ZONE_OUTSIDE, to)?;
                }
            }
            if self.is(p, "isTopCardRevealed")? {
                let library = self.get(p, "getLibrary")?;
                let top = self.now(&library, "getFromTop")?;
                if !top.is_null() {
                    self.card(&top, Zone::ZONE_LIBRARY, ALL)?;
                }
            }
        }
        let shown = self.get(&state, "getRevealed")?;
        self.piles(&shown, ALL, false, false)?;
        let shown = self.get(&state, "getCompanion")?;
        self.piles(&shown, ALL, false, true)?;
        for (id, _) in &players {
            let to = self.seat(*id) | self.watchers();
            if to & self.need != 0 {
                let shown = self.vm.call_str(&state, "getLookedAt", &[V::Id(*id)])?;
                self.piles(&shown, to, true, false)?;
            }
        }
        let to = asked | self.watchers();
        for x in if to & self.need != 0 { extra } else { &[] } {
            self.pile(x.title.clone(), &x.cards, to, true)?;
        }
        // Wherever they are.
        for o in self.out.objects.iter_mut().map(|s| &mut s.object).filter(|o| commanders.contains(&o.id)) {
            o.commander = Some(true);
        }
        self.combat()?;
        self.stickers()?;
        self.attractions()?;
        let (active, priority) = (self.id(&state, "getActivePlayerId")?, self.id(&state, "getPriorityPlayerId")?);
        let step = self.get(&state, "getTurnStepType")?;
        let step = if let V::Enum(c, i) = step { self.vm.class(c).consts[i as usize].str() } else { "" };
        let r = self.known.rounds.now();
        self.out.turn = Turn { number: r.number, round: r.round, place: r.place, active, priority, waiting, step: step_of(step).into(), ..Default::default() };
        self.counts()?;
        Ok(std::mem::take(&mut self.out))
    }
}

/// What the protocol calls a step of XMage's.
pub fn step_of(name: &str) -> Step {
    match name {
        "UNTAP" => Step::STEP_UNTAP,
        "UPKEEP" => Step::STEP_UPKEEP,
        "DRAW" => Step::STEP_DRAW,
        "PRECOMBAT_MAIN" => Step::STEP_MAIN_1,
        "BEGIN_COMBAT" => Step::STEP_BEGIN_COMBAT,
        "DECLARE_ATTACKERS" => Step::STEP_ATTACKERS,
        "DECLARE_BLOCKERS" => Step::STEP_BLOCKERS,
        "FIRST_COMBAT_DAMAGE" => Step::STEP_FIRST_DAMAGE,
        "COMBAT_DAMAGE" => Step::STEP_DAMAGE,
        "END_COMBAT" => Step::STEP_END_COMBAT,
        "POSTCOMBAT_MAIN" => Step::STEP_MAIN_2,
        "END_TURN" => Step::STEP_END,
        "CLEANUP" => Step::STEP_CLEANUP,
        _ => Step::STEP_UNSPECIFIED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_goes_away() {
        assert_eq!(plain("{T}, Sacrifice this: <i>(Then)</i> draw.<br>&bull Or &mdash; &quot;not&quot;<br/>"), "{T}, Sacrifice this: (Then) draw.\n• Or — \"not\"");
        assert_eq!(plain("ICON_GOODYou have 3 > 2 <font color='#1'>Sol Ring</font> [a1b] & [abcd]"), "You have 3 > 2 Sol Ring & [abcd]");
        assert_eq!(plain("a <b"), "a <b");
    }

    #[test]
    fn rounds_are_counted_as_people_do() {
        let mut r = Rounds::default();
        let mut at = |turns: &[(u32, char)]| turns.iter().map(|(number, who)| {
            let seat = "abcd".find(who.to_ascii_lowercase()).unwrap();
            r.turn(*number, seat, 4, who.is_uppercase());
            assert_eq!((r.now().number, r.now().seat), (*number, seat));
            format!("{}.{}", r.now().round, r.now().place)
        }).collect::<Vec<_>>().join(" ");
        // The third one begins.
        assert_eq!(at(&[(1, 'c'), (1, 'c'), (2, 'd'), (3, 'a'), (4, 'b'), (5, 'c')]), "1.1 1.1 1.2 1.3 1.4 2.1");
        // An extra turn right away, and one of somebody who had theirs before, or has it yet to come.
        assert_eq!(at(&[(6, 'C'), (7, 'd'), (8, 'C'), (9, 'B'), (10, 'a'), (11, 'b'), (12, 'c')]), "2.1 2.2 2.1 2.4 2.3 2.4 3.1");
        // The count goes on before the turn does, for a moment, also before and after an extra one.
        assert_eq!(at(&[(13, 'c'), (13, 'C'), (14, 'C'), (14, 'c'), (14, 'd')]), "4.1 3.1 3.1 4.1 3.2");
        assert_eq!(at(&[(15, 'A'), (16, 'd'), (16, 'a'), (17, 'b'), (18, 'c')]), "3.3 4.2 3.3 3.4 4.1");
        // Turns that are skipped, one of them by whoever would be the only one left to have one in this round.
        assert_eq!(at(&[(19, 'c'), (19, 'd'), (19, 'a'), (19, 'b'), (20, 'b'), (20, 'c'), (20, 'a')]), "5.1 4.2 4.3 4.4 5.4 5.1 5.3");
        // From now on the turns go the other way, and one is out. In the end everybody skips theirs.
        assert_eq!(at(&[(21, 'c'), (22, 'b'), (23, 'a'), (24, 'c'), (24, 'b'), (24, 'a'), (24, 'c')]), "6.1 6.4 6.3 7.1 7.4 7.3 8.1");
        // A log has the moves that were taken back.
        assert_eq!(at(&[(25, 'b'), (26, 'a'), (25, 'C'), (26, 'b')]), "8.4 8.3 8.1 8.4");
        // A card begins the game anew. For a moment that seems to be in the turn it was in.
        assert_eq!(at(&[(1, 'd'), (1, 'a'), (2, 'b'), (3, 'c'), (4, 'd'), (5, 'a')]), "1.1 1.1 1.2 1.3 1.4 2.1");
    }
}
