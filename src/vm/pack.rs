//! Making a waiting game small: its objects are moved together, so that none of the room they were
//! made in is left over, and the turns it could be taken back to are written down as bytes.
use super::*;
use crate::squash::{squash, unsquash};

/// An object, and everything that was reached through it alone, written small.
pub struct Frozen {
    /// What it shares with the rest of the game, strings among them.
    held: Vec<V>,
    bytes: Box<[u8]>,
    /// How many objects there are, the first of them the one this is kept in.
    n: u32,
}
impl std::fmt::Debug for Frozen {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} objects in {} bytes", self.n, self.bytes.len())
    }
}
impl Frozen {
    pub fn size(&self) -> usize {
        size_of::<Frozen>() + self.bytes.len() + self.held.capacity() * size_of::<V>()
    }
    pub fn held(&self) -> &[V] {
        &self.held
    }
    pub fn moved(&self, to: &impl Fn(H) -> H) -> Frozen {
        Frozen { held: self.held.iter().map(|v| v.moved(to)).collect(), bytes: self.bytes.clone(), n: self.n }
    }
}

/// How a value starts. What is not here is a small number.
mod tag {
    pub const NULL: u8 = 0;
    pub const FALSE: u8 = 1;
    pub const TRUE: u8 = 2;
    pub const INT: u8 = 3;
    pub const LONG: u8 = 4;
    pub const DBL: u8 = 5;
    pub const CHAR: u8 = 6;
    pub const ID: u8 = 7;
    pub const ENUM: u8 = 8;
    /// The first mention of an object, which is given the next number.
    pub const NEXT: u8 = 9;
    pub const OBJ: u8 = 10;
    pub const HELD: u8 = 11;
    pub const CLASS: u8 = 12;
    // Only in keys.
    pub const PLAIN: u8 = 13;
    pub const STRUCT: u8 = 14;
    pub const LOST: u8 = 15;
    /// A string that nothing outside the game has.
    pub const TEXT: u8 = 16;
    pub const SMALL: u8 = 17;
}
const SMALLS: i32 = 256 - tag::SMALL as i32;

/// The key of a value that is its own.
fn plain(v: &V) -> Option<K> {
    Some(match v {
        V::Null => K::Null,
        V::Bool(b) => K::Bool(*b),
        V::Int(n) => K::Int(*n as i64),
        V::Str(x) => K::Str(x.clone()),
        V::Id(n) => K::Id(*n),
        V::Enum(c, i) => K::Enum(*c, *i),
        V::Class(c) => K::Cls(*c),
        V::Obj(h) => K::Obj(h.0),
        _ => return None,
    })
}

/// The strings of a game that falls asleep.
#[derive(Default)]
struct Texts {
    /// How often the game has each, until that is compared with how often anyone has it.
    seen: FxHashMap<*const String, (Arc<String>, u32)>,
    at: FxHashMap<*const String, u32>,
    own: Vec<Arc<String>>,
}
impl Texts {
    fn see(&mut self, x: &Arc<String>) {
        self.seen.entry(Arc::as_ptr(x)).or_insert_with(|| (x.clone(), 0)).1 += 1;
    }
    fn see_key(&mut self, k: &K) {
        match k {
            K::Str(x) => self.see(x),
            K::Struct(x) => x.iter().for_each(|k| self.see_key(k)),
            _ => {}
        }
    }
    fn see_all(&mut self, o: &Obj) {
        let mut value = |v: &V| if let V::Str(x) = v { self.see(x) };
        o.f.iter().for_each(|v| value(&v));
        o.base.each(&mut value);
        if let Base::Map(m, _) | Base::Set(m, _) = &o.base {
            m.keys().for_each(|k| self.see_key(k));
        }
    }
    /// Sorts out those only the game has. One is held here.
    fn sort(&mut self) {
        for (p, (x, n)) in std::mem::take(&mut self.seen) {
            if Arc::strong_count(&x) == n as usize + 1 {
                self.at.insert(p, 0);
            }
        }
    }
    fn number(&mut self, x: &Arc<String>) -> Option<u32> {
        let i = self.at.get_mut(&Arc::as_ptr(x))?;
        if *i == 0 {
            self.own.push(x.clone());
            *i = self.own.len() as u32;
        }
        Some(*i - 1)
    }
}

struct Writer<'a> {
    heap: &'a Heap,
    mark: &'a [u8],
    own: u8,
    out: Vec<u8>,
    held: Vec<V>,
    held_at: FxHashMap<(u8, u64), u32>,
    at: FxHashMap<H, u32>,
    order: Vec<H>,
    /// The number of the object being written, when all of them are. Then others go by how far away
    /// they are, and nothing is anybody's own.
    here: Option<u32>,
    turns: Vec<Arc<Frozen>>,
    texts: Texts,
}
impl Writer<'_> {
    fn num(&mut self, mut n: u64) {
        while n > 127 {
            self.out.push(n as u8 | 128);
            n >>= 7;
        }
        self.out.push(n as u8);
    }
    fn signed(&mut self, n: i64) {
        self.num((n << 1 ^ n >> 63) as u64);
    }
    fn tagged(&mut self, t: u8, n: u64) {
        self.out.push(t);
        self.num(n);
    }
    fn hold(&mut self, kind: u8, id: u64, v: &V) {
        let i = *self.held_at.entry((kind, id)).or_insert_with(|| {
            self.held.push(v.clone());
            self.held.len() as u32 - 1
        });
        self.tagged(tag::HELD, i as u64);
    }
    fn obj(&mut self, h: H) {
        if let Some(i) = self.here {
            self.out.push(tag::OBJ);
            return self.signed(h.0 as i64 - i as i64);
        }
        if self.mark[h.0 as usize] != self.own {
            return self.hold(0, h.0 as u64, &V::Obj(h));
        }
        match self.at.get(&h) {
            Some(&i) => self.tagged(tag::OBJ, i as u64),
            None => {
                self.at.insert(h, self.order.len() as u32);
                self.order.push(h);
                self.out.push(tag::NEXT);
            }
        }
    }
    fn value(&mut self, v: &V) {
        match v {
            V::Null => self.out.push(tag::NULL),
            V::Bool(b) => self.out.push(if *b { tag::TRUE } else { tag::FALSE }),
            V::Int(n) if (-1..SMALLS - 1).contains(n) => self.out.push((n + 1) as u8 + tag::SMALL),
            V::Int(n) => {
                self.out.push(tag::INT);
                self.signed(*n as i64);
            }
            V::Long(n) => {
                self.out.push(tag::LONG);
                self.signed(*n);
            }
            V::Dbl(x) => {
                self.out.push(tag::DBL);
                self.out.extend(x.to_bits().to_le_bytes());
            }
            V::Char(c) => self.tagged(tag::CHAR, *c as u64),
            V::Id(n) => self.tagged(tag::ID, *n as u64),
            V::Enum(c, i) => {
                self.tagged(tag::ENUM, *c as u64);
                self.num(*i as u64);
            }
            V::Class(c) => self.tagged(tag::CLASS, *c as u64),
            V::Str(x) => match self.texts.number(x) {
                Some(i) => self.tagged(tag::TEXT, i as u64),
                None => self.hold(1, Arc::as_ptr(x) as u64, v),
            },
            V::Fun(x) => self.hold(2, Arc::as_ptr(x) as u64, v),
            V::Obj(h) => self.obj(*h),
        }
    }
    fn text(&mut self, t: u8, x: &str) {
        self.tagged(t, x.len() as u64);
        self.out.extend(x.as_bytes());
    }
    fn values(&mut self, l: &[V]) {
        self.num(l.len() as u64);
        l.iter().for_each(|v| self.value(v));
    }
    fn key(&mut self, k: &K) {
        match k {
            K::Null => self.out.push(tag::NULL),
            K::Bool(b) => self.value(&V::Bool(*b)),
            K::Int(n) => {
                self.out.push(tag::INT);
                self.signed(*n);
            }
            K::Str(x) => self.value(&V::Str(x.clone())),
            K::Id(n) => self.value(&V::Id(*n)),
            K::Enum(c, i) => self.value(&V::Enum(*c, *i)),
            K::Cls(c) => self.value(&V::Class(*c)),
            // A key may name something that is gone.
            K::Obj(h) if self.here.is_some() => self.tagged(tag::LOST, *h as u64),
            K::Obj(h) if !self.mark.get(*h as usize).is_some_and(|m| *m == self.own || *m == LIVE) => self.tagged(tag::LOST, *h as u64),
            K::Obj(h) => self.obj(H(*h)),
            K::Struct(x) => {
                self.tagged(tag::STRUCT, x.len() as u64);
                x.iter().for_each(|k| self.key(k));
            }
        }
    }
    fn whole(&mut self, o: &Obj) {
        self.num(o.cls as u64);
        self.num(o.f.len() as u64);
        o.f.iter().for_each(|v| self.value(&v));
        match &o.base {
            Base::None => self.out.push(0),
            Base::List(l) => {
                self.out.push(1);
                self.values(l);
            }
            Base::Map(m, sorted) | Base::Set(m, sorted) => {
                self.out.push(2 + *sorted as u8 + 2 * matches!(o.base, Base::Set(..)) as u8);
                self.num(m.len() as u64);
                for (k, (a, b)) in m.iter() {
                    self.value(a);
                    self.value(b);
                    if plain(a).as_ref() == Some(k) { self.out.push(tag::PLAIN) } else { self.key(k) }
                }
            }
            Base::Sb(s) => self.text(6, s),
            Base::Iter(b) => {
                self.out.push(7);
                self.values(&b.0);
                self.num(b.1 as u64);
                self.value(&b.2);
                self.num(b.3 as u64);
            }
            Base::View(h, v) => {
                self.out.push(8 + *v as u8);
                self.obj(*h);
            }
            Base::Frozen(z) => {
                assert!(self.here.is_some(), "something frozen is never part of another");
                self.turns.push(z.clone());
                self.out.push(FROZEN);
            }
        }
    }
}
fn freeze(heap: &Heap, mark: &[u8], own: u8, h: H) -> Frozen {
    let mut w = Writer { heap, mark, own, out: vec![], held: vec![], held_at: Default::default(), at: [(h, 0)].into_iter().collect(), order: vec![h], here: None, turns: vec![], texts: Texts::default() };
    let mut i = 0;
    while let Some(&h) = w.order.get(i) {
        let o = w.heap.get(h);
        w.whole(o);
        i += 1;
    }
    w.held.shrink_to_fit();
    Frozen { held: w.held, bytes: squash(&w.out), n: i as u32 }
}

const FROZEN: u8 = 11;

struct Reader<'a> {
    b: &'a [u8],
    held: &'a [V],
    objs: &'a [H],
    seen: usize,
    here: Option<u32>,
    turns: std::slice::Iter<'a, Arc<Frozen>>,
    texts: Vec<Arc<String>>,
}
impl Reader<'_> {
    fn byte(&mut self) -> u8 {
        let x = self.b[0];
        self.b = &self.b[1..];
        x
    }
    fn num(&mut self) -> u64 {
        let (mut n, mut at) = (0, 0);
        loop {
            let x = self.byte();
            n |= (x as u64 & 127) << at;
            at += 7;
            if x < 128 {
                return n;
            }
        }
    }
    fn signed(&mut self) -> i64 {
        let n = self.num();
        (n >> 1) as i64 ^ -((n & 1) as i64)
    }
    fn value(&mut self) -> V {
        let t = self.byte();
        self.after(t)
    }
    fn after(&mut self, t: u8) -> V {
        match t {
            tag::NULL => V::Null,
            tag::FALSE => V::Bool(false),
            tag::TRUE => V::Bool(true),
            tag::INT => V::Int(self.signed() as i32),
            tag::LONG => V::Long(self.signed()),
            tag::DBL => V::Dbl(f64::from_bits((0..8).fold(0, |n, i| n | (self.byte() as u64) << (i * 8)))),
            tag::CHAR => V::Char(char::from_u32(self.num() as u32).unwrap()),
            tag::ID => V::Id(self.num() as u32),
            tag::ENUM => V::Enum(self.num() as Cls, self.num() as u16),
            tag::CLASS => V::Class(self.num() as Cls),
            tag::HELD => self.held[self.num() as usize].clone(),
            tag::OBJ => V::Obj(match self.here {
                Some(i) => H((i as i64 + self.signed()) as u32),
                None => self.objs[self.num() as usize],
            }),
            tag::TEXT => {
                let i = self.num() as usize;
                V::Str(self.texts[i].clone())
            }
            tag::NEXT => {
                self.seen += 1;
                V::Obj(self.objs[self.seen - 1])
            }
            t if t >= tag::SMALL => V::Int((t - tag::SMALL) as i32 - 1),
            t => unreachable!("{t} does not start a value"),
        }
    }
    fn text(&mut self) -> String {
        let n = self.num() as usize;
        let (s, rest) = self.b.split_at(n);
        self.b = rest;
        String::from_utf8(s.to_vec()).unwrap()
    }
    fn values(&mut self) -> Vec<V> {
        (0..self.num()).map(|_| self.value()).collect()
    }
    fn key(&mut self, of: &V) -> K {
        match self.byte() {
            tag::PLAIN => plain(of).unwrap(),
            tag::INT => K::Int(self.signed()),
            tag::LOST => K::Obj(self.num() as u32),
            tag::STRUCT => K::Struct((0..self.num()).map(|_| self.key(of)).collect()),
            t => plain(&self.after(t)).unwrap(),
        }
    }
    fn whole(&mut self) -> Obj {
        let cls = self.num() as Cls;
        let f = self.values();
        let base = match self.byte() {
            0 => Base::None,
            1 => Base::List(self.values().into()),
            t @ 2..=5 => {
                let mut m = Omap::default();
                for _ in 0..self.num() {
                    let e = (self.value(), self.value());
                    m.insert(self.key(&e.0), e);
                }
                if t < 4 { Base::Map(m, t == 3) } else { Base::Set(m, t == 5) }
            }
            6 => Base::Sb(Box::new(self.text())),
            FROZEN => Base::Frozen(self.turns.next().unwrap().clone()),
            7 => Base::Iter(Box::new((self.values(), self.num() as usize, self.value(), self.num() as usize))),
            t => {
                let V::Obj(h) = self.value() else { unreachable!() };
                Base::View(h, [View::Keys, View::Values, View::Entries][t as usize - 8])
            }
        };
        Obj::new(cls, f, base)
    }
}

const LIVE: u8 = 1;

/// The objects that keys made of several parts name. They keep their numbers: such keys are put in
/// order by them.
fn named(o: &Obj, see: &mut impl FnMut(H)) {
    fn inside(k: &K, see: &mut impl FnMut(H)) {
        match k {
            K::Obj(h) => see(H(*h)),
            K::Struct(x) => x.iter().for_each(|k| inside(k, see)),
            _ => {}
        }
    }
    if let Base::Map(m, _) | Base::Set(m, _) = &o.base {
        m.keys().filter(|k| matches!(k, K::Struct(_))).for_each(|k| inside(k, see));
    }
}

impl Heap {
    /// Makes this take as little room as it can. Only for a game that stands still with nothing to
    /// go back to. Everything in `held` is changed to where it is afterwards; `fixed` stays where it
    /// is. What only `cold` objects lead to is written small, and is no longer there until `thaw`;
    /// one that has little of its own is left for another time.
    pub fn squeeze(&mut self, held: &mut [&mut V], fixed: &[V], cold: &[H]) {
        assert!(self.marks.is_empty(), "there is something to go back to");
        // Whose each object is: nobody's, the game's, or that of one of those to be frozen.
        let mut mark = vec![0u8; self.next];
        let mut pinned = vec![false; self.next];
        let cold = &cold[..cold.len().min(200)];
        for h in cold {
            mark[h.0 as usize] = LIVE;
        }
        let mut todo: Vec<H> = vec![];
        let mut see = |h: H| {
            if std::mem::replace(&mut mark[h.0 as usize], LIVE) == 0 {
                todo.push(h);
            }
        };
        held.iter().for_each(|v| v.refs(&mut see));
        self.statics.iter().flatten().for_each(|s| s.iter().for_each(|v| v.refs(&mut see)));
        for v in fixed {
            v.refs(&mut see);
            v.refs(&mut |h| pinned[h.0 as usize] = true);
        }
        self.follow(&mut mark, &mut pinned, &mut todo);
        for (i, h) in cold.iter().enumerate() {
            let own = LIVE + 1 + i as u8;
            let mut mine = vec![*h];
            while let Some(h) = mine.pop() {
                let o = self.get(h);
                let mut shared = |h: H, mark: &mut [u8]| {
                    if std::mem::replace(&mut mark[h.0 as usize], LIVE) != LIVE {
                        todo.push(h);
                    }
                };
                named(o, &mut |h| if self.has(h) { shared(h, &mut mark) });
                let mut other = |h: H, alone: bool| match mark[h.0 as usize] {
                    LIVE => {}
                    m if m == own && alone => {}
                    0 if alone && !matches!(self.get(h).base, Base::Frozen(_)) => {
                        mark[h.0 as usize] = own;
                        mine.push(h);
                    }
                    _ => shared(h, &mut mark),
                };
                // A function is kept as it is, and what it holds with it.
                let mut value = |v: &V| v.refs(&mut |h| other(h, !matches!(v, V::Fun(_))));
                o.f.iter().for_each(|v| value(&v));
                o.base.each(&mut value);
                self.follow(&mut mark, &mut pinned, &mut todo);
            }
        }
        // One that a game was just taken back to shares what it holds with that game, until the game
        // moves on. Written now, all that would be left out of it for good, so it waits.
        let mut wait = vec![false; cold.len()];
        for (i, h) in cold.iter().enumerate() {
            let (mut own, mut shared) = (0, 0);
            self.get(*h).refs(&mut |h| if mark[h.0 as usize] == LIVE + 1 + i as u8 { own += 1 } else { shared += 1 });
            if shared > own {
                wait[i] = true;
                todo.push(*h);
                self.follow(&mut mark, &mut pinned, &mut todo);
            }
        }
        for (i, h) in cold.iter().enumerate().filter(|(i, _)| !wait[*i]) {
            let own = LIVE + 1 + i as u8;
            mark[h.0 as usize] = own;
            let z = freeze(self, &mark, own, *h);
            mark[h.0 as usize] = LIVE;
            let o = own_obj(&mut self.pages, *h);
            (o.f, o.base) = (Fields::default(), Base::Frozen(Arc::new(z)));
        }

        // The last ones go to where there is room among the first.
        let live = |i: usize| mark[i] == LIVE;
        let mut to = vec![0u32; self.next];
        // Not to the very first, whose number says that something did not move.
        let (mut low, mut high, mut moves) = (1, self.next, false);
        loop {
            while low < high && live(low) {
                low += 1;
            }
            while low < high && !(live(high - 1) && !pinned[high - 1]) {
                high -= 1;
            }
            if low >= high {
                break;
            }
            high -= 1;
            to[high] = low as u32;
            moves = true;
            low += 1;
        }
        let place = |h: H| match to[h.0 as usize] {
            0 => h,
            n => H(n),
        };
        for i in 0..self.next {
            let (page, at) = (i / PAGE, i % PAGE);
            let Some(o) = &self.pages[page].objs[at] else { continue };
            if !live(i) {
                own(&mut self.pages[page]).objs[at] = None;
                continue;
            }
            let mut touch = o.loose();
            if moves && !touch {
                o.refs(&mut |h| touch |= to[h.0 as usize] != 0);
            }
            if touch {
                let o = own_obj(&mut self.pages, H(i as u32));
                o.trim();
                if moves {
                    o.move_refs(&place);
                }
            }
        }
        if moves {
            for i in (0..self.next).filter(|i| to[*i] != 0) {
                let o = own(&mut self.pages[i / PAGE]).objs[i % PAGE].take();
                let n = to[i] as usize;
                let page = own(&mut self.pages[n / PAGE]);
                (page.objs[n % PAGE], page.made[n % PAGE]) = (o, 0);
            }
            held.iter_mut().for_each(|v| **v = v.moved(&place));
            for s in self.statics.iter_mut().flatten() {
                let mut touch = false;
                s.iter().for_each(|v| v.refs(&mut |h| touch |= to[h.0 as usize] != 0));
                if touch {
                    Arc::make_mut(s).iter_mut().for_each(|v| *v = v.moved(&place));
                }
            }
        }
        let there = |i: usize| self.pages[i / PAGE].objs[i % PAGE].is_some();
        let end = (0..self.next).rev().find(|&i| there(i)).map_or(0, |i| i + 1);
        self.free = (0..end).rev().filter(|&i| !there(i)).map(|i| i as u32).collect();
        self.next = end;
        self.pages.truncate(end.div_ceil(PAGE));
        self.pages.shrink_to_fit();
        self.sweeps += 1;
        self.live_after_gc = self.next - self.free.len();
        self.allocs = 0;
    }
    fn has(&self, h: H) -> bool {
        self.pages.get(h.0 as usize / PAGE).is_some_and(|p| p.objs[h.0 as usize % PAGE].is_some())
    }
    /// Marks all that these lead to as the game's own.
    fn follow(&self, mark: &mut [u8], pinned: &mut [bool], todo: &mut Vec<H>) {
        while let Some(h) = todo.pop() {
            let o = self.get(h);
            named(o, &mut |h| if (h.0 as usize) < pinned.len() { pinned[h.0 as usize] = true });
            o.refs(&mut |h| {
                if std::mem::replace(&mut mark[h.0 as usize], LIVE) != LIVE {
                    todo.push(h);
                }
            });
        }
    }
    pub fn is_frozen(&self, h: H) -> bool {
        matches!(self.get(h).base, Base::Frozen(_))
    }
    /// Puts back what was written small.
    pub fn thaw(&mut self, h: H) {
        let Base::Frozen(z) = &self.get(h).base else { return };
        let z = z.clone();
        let objs: Vec<H> = std::iter::once(h).chain((1..z.n).map(|_| self.alloc(Obj::new(0, [], Base::None)))).collect();
        let bytes = unsquash(&z.bytes);
        let mut r = Reader { b: &bytes, held: &z.held, objs: &objs, seen: 1, here: None, turns: [].iter(), texts: vec![] };
        for h in &objs {
            let o = r.whole();
            let to = self.get_mut(*h);
            (to.cls, to.f, to.base) = (o.cls, o.f, o.base);
        }
    }
}
/// Every object of a game, written small, each with the number it had.
#[derive(Clone)]
pub struct Asleep {
    held: Vec<V>,
    turns: Vec<Arc<Frozen>>,
    /// Which of its strings each turn goes without meanwhile: the turn, where, and the string.
    lent: Vec<(u32, u32, u32)>,
    texts: Box<[u8]>,
    bytes: Box<[u8]>,
    n: usize,
    /// How many places there are for static fields.
    statics: usize,
}
impl Heap {
    pub fn sleeps(&self) -> bool {
        self.asleep.is_some()
    }
    /// Writes down every object. None can be reached until `wake`.
    pub fn sleep(&mut self) {
        assert!(self.marks.is_empty(), "there is something to go back to");
        if self.sleeps() {
            return;
        }
        let mut texts = Texts::default();
        for (_, o) in self.all() {
            texts.see_all(o);
        }
        self.statics.iter().flatten().flat_map(|s| s.iter()).for_each(|v| if let V::Str(x) = v { texts.see(x) });
        texts.sort();
        let mut w = Writer { heap: self, mark: &[], own: 0, out: vec![], held: vec![], held_at: Default::default(), at: Default::default(), order: vec![], here: Some(0), turns: vec![], texts };
        for s in &self.statics {
            w.num(s.as_ref().map_or(0, |s| s.len() as u64 + 1));
            s.iter().for_each(|s| s.iter().for_each(|v| w.value(v)));
        }
        let mut next = 0;
        for (h, o) in self.all() {
            w.num((h.0 - next) as u64);
            w.here = Some(h.0);
            w.whole(o);
            next = h.0 + 1;
        }
        let Writer { out, mut held, mut turns, mut texts, .. } = w;
        held.shrink_to_fit();
        let (n, statics) = (self.len(), self.statics.len());
        // This was the other holder of the turns.
        self.pages = vec![];
        self.statics = vec![];
        self.free.shrink_to_fit();
        let mut lent = vec![];
        for (t, z) in turns.iter_mut().enumerate() {
            let Some(z) = Arc::get_mut(z) else { continue };
            for (i, v) in z.held.iter_mut().enumerate() {
                if let Some(x) = if let V::Str(x) = &*v { texts.number(x) } else { None } {
                    lent.push((t as u32, i as u32, x));
                    *v = V::Null;
                }
            }
        }
        let mut all = vec![];
        for x in &texts.own {
            all.extend((x.len() as u32).to_le_bytes());
            all.extend(x.as_bytes());
        }
        self.asleep = Some(Box::new(Asleep { held, turns, lent, texts: squash(&all), bytes: squash(&out), n, statics }));
    }
    pub fn wake(&mut self) {
        let Some(mut z) = self.asleep.take() else { return };
        let all = unsquash(&z.texts);
        let (mut b, mut texts) = (&all[..], vec![]);
        while let Some((n, rest)) = b.split_first_chunk::<4>() {
            let (x, rest) = rest.split_at(u32::from_le_bytes(*n) as usize);
            texts.push(Arc::new(String::from_utf8(x.to_vec()).unwrap()));
            b = rest;
        }
        for (t, i, x) in &z.lent {
            Arc::get_mut(&mut z.turns[*t as usize]).unwrap().held[*i as usize] = V::Str(texts[*x as usize].clone());
        }
        self.pages = (0..self.next.div_ceil(PAGE)).map(|_| Arc::new(Page::new())).collect();
        let bytes = unsquash(&z.bytes);
        let mut r = Reader { b: &bytes, held: &z.held, objs: &[], seen: 0, here: Some(0), turns: z.turns.iter(), texts };
        self.statics = (0..z.statics).map(|_| r.num().checked_sub(1).map(|n| Arc::new((0..n).map(|_| r.value()).collect()))).collect();
        let mut next = 0;
        for _ in 0..z.n {
            let i = next + r.num() as u32;
            r.here = Some(i);
            let o = r.whole();
            own(&mut self.pages[i as usize / PAGE]).objs[i as usize % PAGE] = Some(o);
            next = i + 1;
        }
    }
    /// How much is kept while asleep, besides the strings others have too.
    pub fn slept(&self) -> usize {
        self.asleep.as_ref().map_or(0, |z| z.bytes.len() + z.texts.len() + z.held.len() * size_of::<V>() + z.lent.len() * 12 + z.turns.iter().map(|t| t.size()).sum::<usize>())
    }
}
fn own_obj(pages: &mut [Arc<Page>], h: H) -> &mut Obj {
    own(&mut pages[h.0 as usize / PAGE]).objs[h.0 as usize % PAGE].as_mut().unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All that a value leads to, whatever the numbers of the objects are.
    fn shape(h: &Heap, v: &V) -> String {
        let (mut seen, mut out) = (vec![], String::new());
        if let V::Obj(x) = v {
            seen.push(*x);
        }
        let mut i = 0;
        while i < seen.len() {
            let o = h.get(seen[i]).clone();
            let mut name = |x: H| {
                let at = seen.iter().position(|s| *s == x).unwrap_or(seen.len());
                if at == seen.len() {
                    seen.push(x);
                }
                H(at as u32)
            };
            let names = std::cell::RefCell::new(&mut name);
            let to = |x: H| (names.borrow_mut())(x);
            let mut o = o;
            o.move_refs(&to);
            out += &format!("{i}: {} {:?} {:?}\n", o.cls, o.f, o.base);
            i += 1;
        }
        out
    }

    fn game() -> (Heap, V, H, H) {
        let mut h = Heap::default();
        let litter = |h: &mut Heap| (0..100).for_each(|i| { h.alloc(Obj::new(9, [V::Int(i)], Base::None)); });
        litter(&mut h);
        let shared = h.alloc(Obj::new(1, [V::str("both have this")], Base::None));
        let own = h.alloc(Obj::new(2, [V::Obj(shared), V::Int(-70_000), V::Long(1 << 40), V::Dbl(0.1), V::Char('é'), V::Id(77), V::Enum(5, 300), V::Class(8), V::Bool(true), V::Null], Base::Sb(Box::new("text".into()))));
        litter(&mut h);
        let list = h.alloc(Obj::new(3, [], Base::List([V::Obj(own), V::Int(200), V::Int(-1), V::Obj(own)].into())));
        let entry = |v: &V, x: V| (plain(v).unwrap(), (v.clone(), x));
        let odd = (K::Struct([K::Int(1 << 50), K::Obj(shared.0), K::Str(Arc::new("k".into()))].into()), (V::Obj(own), V::Obj(list)));
        let map: Omap = [entry(&V::Id(4), V::Obj(list)), entry(&V::str("a"), V::Null), entry(&V::Obj(own), V::Bool(false)), odd].into_iter().collect();
        let map = h.alloc(Obj::new(4, [], Base::Map(map, true)));
        let view = h.alloc(Obj::new(5, [], Base::View(map, View::Entries)));
        let iter = h.alloc(Obj::new(6, [], Base::Iter(Box::new((vec![V::Obj(view)], 1, V::Obj(map), 7)))));
        let old = h.alloc(Obj::new(7, [V::Obj(map), V::Obj(iter), V::Null], Base::None));
        // It leads back to itself.
        h.get_mut(old).f.set(2, V::Obj(old));
        litter(&mut h);
        let all = h.alloc(Obj::new(8, [V::Obj(old), V::Obj(shared)], Base::None));
        (h, V::Obj(all), old, shared)
    }

    #[test]
    fn what_is_written_small_comes_back_as_it_was() {
        let (mut h, mut all, old, _) = game();
        let before = shape(&h, &all);
        h.squeeze(&mut [&mut all], &[], &[]);
        assert_eq!((shape(&h, &all), h.len()), (before.clone(), 8));
        let V::Obj(top) = all else { panic!() };
        let V::Obj(old2) = h.get(top).f.at(0) else { panic!() };
        assert_ne!(old, old2);
        h.squeeze(&mut [&mut all], &[], &[old2]);
        // It, what the two share, and what both are in.
        assert_eq!(h.len(), 3);
        h.squeeze(&mut [&mut all], &[], &[]);
        let V::Obj(top) = all else { panic!() };
        let V::Obj(old) = h.get(top).f.at(0) else { panic!() };
        assert!(h.is_frozen(old));
        let m = h.mark();
        h.thaw(old);
        assert_eq!((shape(&h, &all), h.len()), (before.clone(), 8));
        h.undo(m);
        assert!(h.is_frozen(old));
        h.thaw(old);
        assert_eq!(shape(&h, &all), before);
    }

    #[test]
    fn what_two_earlier_turns_share_stays() {
        let mut h = Heap::default();
        let deep = h.alloc(Obj::new(1, [V::Int(5)], Base::None));
        let both = h.alloc(Obj::new(2, [V::Obj(deep)], Base::None));
        let turns: Vec<H> = (0..2).map(|i| {
            let mine = h.alloc(Obj::new(3, [V::Int(i), V::Obj(both)], Base::None));
            h.alloc(Obj::new(4, [V::Obj(mine)], Base::None))
        }).collect();
        let mut all = V::Obj(h.alloc(Obj::new(5, [], Base::List(turns.iter().map(|t| V::Obj(*t)).collect()))));
        let before = shape(&h, &all);
        h.squeeze(&mut [&mut all], &[], &turns);
        // No room is left between them.
        assert_eq!((h.len(), h.next), (5, 5));
        let V::Obj(l) = all else { panic!() };
        let Base::List(l) = h.get(l).base.clone() else { panic!() };
        for t in l.to_vec() {
            let V::Obj(t) = t else { panic!() };
            h.thaw(t);
        }
        assert_eq!(shape(&h, &all), before);
    }

    #[test]
    fn what_the_game_was_just_taken_back_to_waits() {
        let mut h = Heap::default();
        let parts: Vec<V> = (0..3).map(|i| {
            let deep = h.alloc(Obj::new(1, [V::Int(i)], Base::None));
            V::Obj(h.alloc(Obj::new(2, [V::Obj(deep)], Base::None)))
        }).collect();
        let saved = h.alloc(Obj::new(3, parts.clone(), Base::None));
        let now = h.alloc(Obj::new(3, parts, Base::None));
        let mut all = V::Obj(h.alloc(Obj::new(4, [V::Obj(saved), V::Obj(now)], Base::None)));
        let before = shape(&h, &all);
        h.squeeze(&mut [&mut all], &[V::Obj(saved), V::Obj(now)], &[saved]);
        assert!(!h.is_frozen(saved) && shape(&h, &all) == before);
        // The game goes on, and all of it is the saved one's alone.
        (0..3).for_each(|i| h.get_mut(now).f.set(i, V::Null));
        let before = shape(&h, &all);
        h.squeeze(&mut [&mut all], &[V::Obj(saved), V::Obj(now)], &[saved]);
        assert_eq!((h.is_frozen(saved), h.len()), (true, 3));
        h.thaw(saved);
        assert_eq!(shape(&h, &all), before);
    }

    #[test]
    fn a_game_wakes_up_as_it_fell_asleep() {
        let mut h = Heap::default();
        let text = Arc::new("shared".to_string());
        let a = h.alloc(Obj::new(3, [V::Str(text.clone()), V::Str(Arc::new("own é".into())), V::Long(i64::MIN), V::Dbl(0.1), V::Char('x')], Base::None));
        let gone = h.alloc(Obj::new(3, [], Base::None));
        let list = h.alloc(Obj::new(4, [V::Null], Base::List((0..300).map(V::Int).chain([V::Obj(a), V::Obj(H(4))]).collect())));
        let (x, y) = (V::Obj(a), V::Enum(9, 2));
        let map: Omap = [(K::Obj(a.0), (x.clone(), y.clone())), (K::Struct([K::Int(-7), K::Obj(77)].into()), (y, x)), (K::Int(5), (V::Long(5), V::Null))].into_iter().collect();
        h.alloc(Obj::new(5, [], Base::Map(map, true)));
        let old = h.alloc(Obj::new(6, [V::Obj(list), V::Null], Base::Sb(Box::new("abc".into()))));
        // A turn from before has texts too: one that others have as well and one that nobody else has.
        let own = h.alloc(Obj::new(3, [V::Int(8), V::Str(text.clone()), V::Str(Arc::new("only then".into()))], Base::None));
        h.get_mut(old).f.set(1, V::Obj(own));
        h.set_statics(2, vec![V::Obj(old)]);
        h.squeeze(&mut [&mut V::Null], &[V::Obj(H(3)), V::Obj(a), V::Obj(list), V::Obj(old)], &[old]);
        assert!(h.is_frozen(old) && !h.has(gone));
        let then = |h: &Heap| { let mut h = h.fork(); h.thaw(old); shape(&h, &V::Obj(old)) };
        let turn = then(&h);
        assert!(turn.contains("shared") && turn.contains("only then"), "{turn}");
        let all = |h: &Heap| h.all().map(|(i, o)| format!("{i:?} {} {:?} {:?}", o.cls, o.f, o.base)).collect::<Vec<_>>();
        let (was, free) = (all(&h), h.free.clone());
        h.sleep();
        assert!(h.sleeps() && h.pages() == 0 && h.slept() > 0);
        h.wake();
        assert_eq!((all(&h), &h.free, h.len()), (was.clone(), &free, was.len()));
        assert_eq!(then(&h), turn);
        h.wake();
        // It goes on as any other: what changes can be taken back.
        let m = h.mark();
        h.get_mut(a).f.set(0, V::Null);
        assert_eq!(h.alloc(Obj::new(0, [], Base::None)), gone);
        h.undo(m);
        assert_eq!(all(&h), was);
        assert_eq!(Arc::strong_count(&text), 3);
    }

    #[test]
    fn what_the_caller_holds_stays_where_it_is() {
        let (mut h, mut all, _, _) = game();
        let last = h.alloc(Obj::new(1, [V::Int(3), all.clone()], Base::None));
        h.squeeze(&mut [&mut all], &[V::Obj(last)], &[]);
        assert!(matches!(h.get(last).f.at(0), V::Int(3)));
        assert_eq!(h.len(), 9);
        let n = h.alloc(Obj::new(1, [], Base::None));
        assert!(n < last);
    }
}
