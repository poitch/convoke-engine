use super::compile::Code;
use crate::java::sym::Sym;
use indexmap::IndexMap;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use std::sync::Arc;

#[path = "pack.rs"]
mod pack;
#[path = "small.rs"]
mod small;
pub use pack::Frozen;
pub use small::{Fields, Omap, Thin};

pub type Cls = u32;

/// A reference to an object in a [`Heap`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct H(pub u32);

#[derive(Clone, Debug, Default)]
pub enum V {
    #[default]
    Null,
    Bool(bool),
    Int(i32),
    Long(i64),
    Dbl(f64),
    Char(char),
    Str(Arc<String>),
    /// A `java.util.UUID`; only ever unique within a game.
    Id(u32),
    /// An enum constant: its class and position.
    Enum(Cls, u16),
    Obj(H),
    Class(Cls),
    Fun(Arc<Fun>),
}

#[derive(Debug, Clone)]
pub struct Fun {
    pub k: FunK,
    /// The interface it was passed as, once known, for that interface's default methods.
    pub iface: Cls,
}
#[derive(Debug, Clone)]
pub enum FunK {
    Lambda(&'static Code, Box<[V]>),
    /// `target::name`
    Bound(V, Sym),
    /// `Class::name`
    Ref(Cls, Sym),
    /// Something the library made: `Comparator.comparing(f)`, `p.negate()`, a collector.
    Lib(Sym, Vec<V>),
}

impl Fun {
    /// What it took along.
    pub fn values(&self) -> &[V] {
        match &self.k {
            FunK::Lambda(_, c) => c,
            FunK::Lib(_, c) => c,
            FunK::Bound(v, _) => std::slice::from_ref(v),
            FunK::Ref(..) => &[],
        }
    }
    /// The same function, with something else for each of those.
    pub fn with(&self, f: impl Fn(&V) -> V) -> V {
        let k = match &self.k {
            FunK::Lambda(c, x) => FunK::Lambda(c, x.iter().map(f).collect()),
            FunK::Lib(n, x) => FunK::Lib(*n, x.iter().map(f).collect()),
            FunK::Bound(v, n) => FunK::Bound(f(v), *n),
            FunK::Ref(c, n) => FunK::Ref(*c, *n),
        };
        V::Fun(Arc::new(Fun { k, iface: self.iface }))
    }
}

impl V {
    pub fn str(s: impl Into<String>) -> V {
        V::Str(Arc::new(s.into()))
    }
    pub fn is_null(&self) -> bool {
        matches!(self, V::Null)
    }
    pub fn truthy(&self) -> bool {
        matches!(self, V::Bool(true))
    }
    /// Every object this holds directly.
    pub fn refs(&self, see: &mut impl FnMut(H)) {
        match self {
            V::Obj(h) => see(*h),
            V::Fun(f) => f.values().iter().for_each(|v| v.refs(see)),
            _ => {}
        }
    }
    /// The same value with its objects swapped for others.
    fn moved(&self, to: &impl Fn(H) -> H) -> V {
        match self {
            V::Obj(h) => V::Obj(to(*h)),
            V::Fun(f) if !f.values().is_empty() => f.with(|v| v.moved(to)),
            _ => self.clone(),
        }
    }
    pub fn lib(n: Sym, a: Vec<V>) -> V {
        V::Fun(Arc::new(Fun { k: FunK::Lib(n, a), iface: 0 }))
    }
}

/// What a value is when it is used as a key: by content where Java's `equals` is.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum K {
    Null,
    Bool(bool),
    Int(i64),
    Str(Arc<String>),
    Id(u32),
    Enum(Cls, u16),
    Obj(u32),
    Cls(Cls),
    Struct(Thin<K>),
}

impl K {
    fn moved(self, to: &impl Fn(H) -> H) -> K {
        match self {
            K::Obj(h) => K::Obj(to(H(h)).0),
            K::Struct(x) => K::Struct(x.into_vec().into_iter().map(|k| k.moved(to)).collect()),
            k => k,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub enum Base {
    #[default]
    None,
    List(Thin<V>),
    /// Insertion-ordered; the flag marks the sorted kinds.
    Map(Omap, bool),
    Set(Omap, bool),
    Sb(Box<String>),
    /// The items, the position, the collection they are from, and which was returned last.
    Iter(Box<(Vec<V>, usize, V, usize)>),
    /// `keySet()`, `values()` or `entrySet()` of a map.
    View(H, View),
    /// An earlier turn of a game, until it is asked for.
    Frozen(Arc<Frozen>),
}
impl Base {
    pub fn bytes(&self) -> usize {
        match self {
            Base::List(l) => l.bytes(),
            Base::Map(m, _) | Base::Set(m, _) => m.bytes(),
            Base::Iter(b) => b.0.capacity() * size_of::<V>() + 64,
            Base::Sb(s) => s.capacity() + 32,
            Base::Frozen(z) => z.size(),
            Base::None | Base::View(..) => 0,
        }
    }
    /// Every value in this.
    pub fn each(&self, see: &mut impl FnMut(&V)) {
        match self {
            Base::List(l) => l.iter().for_each(see),
            Base::Map(m, _) | Base::Set(m, _) => m.values().for_each(|(k, v)| {
                see(k);
                see(v);
            }),
            Base::Iter(b) => {
                b.0.iter().for_each(&mut *see);
                see(&b.2);
            }
            Base::View(h, _) => see(&V::Obj(*h)),
            Base::Frozen(z) => z.held().iter().for_each(see),
            Base::None | Base::Sb(_) => {}
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Keys,
    Values,
    Entries,
}

#[derive(Clone, Debug)]
pub struct Obj {
    pub cls: Cls,
    /// The mark this was made or last logged under.
    seen: u32,
    pub f: Fields,
    pub base: Base,
}
impl Obj {
    pub fn new(cls: Cls, f: impl Into<Fields>, base: Base) -> Obj {
        Obj { cls, seen: 0, f: f.into(), base }
    }
    /// Roughly how many bytes this takes, besides the text it holds.
    pub fn size(&self) -> usize {
        size_of::<Option<Obj>>() + self.f.bytes() + self.base.bytes()
    }
    pub fn refs(&self, see: &mut impl FnMut(H)) {
        self.f.refs(see);
        self.base.each(&mut |v| v.refs(see));
    }
    /// Whether this has room it does not use.
    fn loose(&self) -> bool {
        match &self.base {
            Base::List(l) => l.loose(),
            Base::Map(m, _) | Base::Set(m, _) => m.loose(),
            Base::Sb(s) => s.capacity() > s.len(),
            _ => false,
        }
    }
    fn trim(&mut self) {
        match &mut self.base {
            Base::List(l) => l.trim(),
            Base::Map(m, _) | Base::Set(m, _) => m.trim(),
            Base::Sb(s) => s.shrink_to_fit(),
            _ => {}
        }
    }
    fn move_refs(&mut self, to: &impl Fn(H) -> H) {
        self.f.place(to);
        match &mut self.base {
            Base::List(l) => l.iter_mut().for_each(|v| *v = v.moved(to)),
            Base::Map(m, _) | Base::Set(m, _) => m.place(to),
            Base::Iter(b) => {
                b.0.iter_mut().for_each(|v| *v = v.moved(to));
                b.2 = b.2.moved(to);
            }
            Base::View(h, _) => *h = to(*h),
            Base::Frozen(z) => *z = Arc::new(z.moved(to)),
            Base::None | Base::Sb(_) => {}
        }
    }
}

const PAGE: usize = 64;

#[derive(Clone)]
struct Page {
    objs: [Option<Obj>; PAGE],
    /// The epoch in which the log last took down that something was made here. A slot that is swept
    /// and used again in the same epoch need not be taken down again.
    made: [u32; PAGE],
}
impl Page {
    fn new() -> Page {
        Page { objs: [const { None }; PAGE], made: [0; PAGE] }
    }
}

pub type Statics = Option<Arc<Vec<V>>>;

/// How to put one thing back.
#[derive(Clone)]
enum Undo {
    Obj(u32, Obj),
    Statics(u32, Statics),
}

/// A point the heap can go back to.
#[derive(Clone)]
struct Mark {
    log: usize,
    fresh: usize,
    /// The epoch that was current, and how many sweeps there had been.
    epoch: u32,
    sweeps: u32,
    next: usize,
    next_id: u32,
    rng: u64,
}

/// Every object of one game. Cloning shares pages, and a page is copied when next written. Within
/// a game, going back is done from a log of what was written since a mark.
#[derive(Clone)]
pub struct Heap {
    pages: Vec<Arc<Page>>,
    /// Where the next object goes when no freed slot is left.
    next: usize,
    /// Slots the last sweep freed.
    free: Vec<u32>,
    pub live_after_gc: usize,
    pub allocs: usize,
    pub next_id: u32,
    pub rng: u64,
    /// Static fields by `Class::place`, absent until the class is initialized.
    pub statics: Vec<Statics>,
    log: Vec<Undo>,
    /// Where something was made that has to be gone again. In a slot that had something else, that is
    /// in the log and goes back after.
    fresh: Vec<u32>,
    marks: Vec<Mark>,
    epoch: u32,
    sweeps: u32,
    /// Everything on the pages, while there are none.
    asleep: Option<Box<pack::Asleep>>,
}

thread_local! {
    static SPARE: std::cell::Cell<Vec<Undo>> = const { std::cell::Cell::new(vec![]) };
}

impl Default for Heap {
    fn default() -> Self {
        Heap { pages: vec![], next: 0, free: vec![], live_after_gc: 0, allocs: 0, next_id: 1, rng: 0x9E37_79B9_7F4A_7C15, statics: vec![Some(Default::default())], log: vec![], fresh: vec![], marks: vec![], epoch: 1, sweeps: 0, asleep: None }
    }
}

/// A page to write to, copied first if another heap has it too.
#[inline]
fn own(p: &mut Arc<Page>) -> &mut Page {
    if Arc::strong_count(p) == 1 {
        // No weak references are ever made, so this is the only one.
        return unsafe { &mut *(Arc::as_ptr(p) as *mut Page) };
    }
    Arc::make_mut(p)
}

impl Heap {
    pub fn pages(&self) -> usize {
        self.pages.len()
    }
    pub fn alloc(&mut self, mut o: Obj) -> H {
        self.allocs += 1;
        o.seen = self.epoch;
        let i = match self.free.pop() {
            Some(i) => i as usize,
            None => {
                if self.next == self.pages.len() * PAGE {
                    self.pages.push(Arc::new(Page::new()));
                }
                self.next += 1;
                self.next - 1
            }
        };
        let page = own(&mut self.pages[i / PAGE]);
        if !self.marks.is_empty() && page.made[i % PAGE] != self.epoch {
            page.made[i % PAGE] = self.epoch;
            self.fresh.push(i as u32);
        }
        page.objs[i % PAGE] = Some(o);
        H(i as u32)
    }
    #[inline]
    pub fn get(&self, h: H) -> &Obj {
        self.pages[h.0 as usize / PAGE].objs[h.0 as usize % PAGE].as_ref().expect("object was collected")
    }
    #[inline]
    pub fn get_mut(&mut self, h: H) -> &mut Obj {
        let o = own(&mut self.pages[h.0 as usize / PAGE]).objs[h.0 as usize % PAGE].as_mut().expect("object was collected");
        if o.seen != self.epoch {
            if !self.marks.is_empty() {
                self.log.push(Undo::Obj(h.0, o.clone()));
            }
            o.seen = self.epoch;
        }
        o
    }
    pub fn objects(&self) -> impl Iterator<Item = &Obj> {
        self.pages.iter().flat_map(|p| p.objs.iter().flatten())
    }
    pub fn all(&self) -> impl Iterator<Item = (H, &Obj)> {
        self.pages.iter().enumerate().flat_map(|(p, page)| page.objs.iter().enumerate().filter_map(move |(i, o)| Some((H((p * PAGE + i) as u32), o.as_ref()?))))
    }
    pub fn len(&self) -> usize {
        self.next - self.free.len()
    }
    /// Whether there is a moment to go back to.
    pub fn marked(&self) -> bool {
        !self.marks.is_empty()
    }
    /// How much there is to undo.
    pub fn logged(&self) -> usize {
        self.log.len() + self.fresh.len() / 8
    }
    pub fn is_empty(&self) -> bool {
        self.next == 0
    }
    pub fn statics_at(&self, place: u32) -> &[V] {
        self.statics[place as usize].as_ref().unwrap()
    }
    pub fn set_statics(&mut self, place: u32, v: Vec<V>) {
        if self.statics.len() <= place as usize {
            self.statics.resize(place as usize + 1, None);
        }
        self.log_statics(place);
        self.statics[place as usize] = Some(Arc::new(v));
    }
    pub fn set_static(&mut self, place: u32, i: u16, v: V) {
        self.log_statics(place);
        Arc::make_mut(self.statics[place as usize].as_mut().unwrap())[i as usize] = v;
    }
    /// Takes the static fields of every class back to what they were then; a class that was not initialized then
    /// is not now either. The objects they hold are not looked into. What is in `then` has to have been among
    /// the roots of every sweep since.
    pub fn restore_statics(&mut self, then: Vec<Statics>) {
        for (place, old) in then.into_iter().chain(std::iter::repeat(None)).take(self.statics.len()).enumerate() {
            if self.statics[place].as_ref().map(Arc::as_ptr) != old.as_ref().map(Arc::as_ptr) {
                self.log_statics(place as u32);
                self.statics[place] = old;
            }
        }
    }
    fn log_statics(&mut self, place: u32) {
        if !self.marks.is_empty() {
            self.log.push(Undo::Statics(place, self.statics[place as usize].clone()));
        }
    }

    /// Remember this moment. Marks nest; the number is what `undo` and `release` take.
    pub fn mark(&mut self) -> usize {
        if self.log.capacity() == 0 {
            self.log = SPARE.take();
        }
        self.marks.push(Mark {
            log: self.log.len(), fresh: self.fresh.len(), epoch: self.epoch, sweeps: self.sweeps, next: self.next, next_id: self.next_id, rng: self.rng,
        });
        self.epoch += 1;
        self.marks.len() - 1
    }
    /// Gives the room for the log to whichever game runs next here.
    pub fn lend(&mut self) {
        if self.marks.is_empty() && self.log.capacity() > 0 {
            self.log.clear();
            // All but what a game that ran away needed.
            self.log.shrink_to(1 << 19);
            SPARE.set(std::mem::take(&mut self.log));
        }
    }
    /// Forget a mark and any made after it, keeping what has happened.
    pub fn release(&mut self, m: usize) {
        if let Some(x) = self.marks.get(m) {
            if (x.log, x.fresh) == (self.log.len(), self.fresh.len()) {
                self.epoch = x.epoch;
            }
        }
        self.marks.truncate(m);
        if m == 0 {
            self.log.clear();
            self.log.shrink_to(1 << 12);
            self.fresh.clear();
            self.fresh.shrink_to(1 << 12);
        }
    }
    /// Counts everything since there were this many as made since the last sweep.
    pub fn recount(&mut self, base: usize) {
        self.allocs = self.len().saturating_sub(base);
        self.live_after_gc = base;
    }
    /// Go back to a mark, which stays in place. Marks made after it are forgotten.
    pub fn undo(&mut self, m: usize) {
        let to = self.marks[m].clone();
        // One mark after the other, from the last: what was made under one can have been changed under
        // the next.
        for (log, fresh) in self.marks[m..].iter().rev().map(|x| (x.log, x.fresh)) {
            for i in self.fresh.drain(fresh..).rev() {
                let page = own(&mut self.pages[i as usize / PAGE]);
                page.made[i as usize % PAGE] = 0;
                page.objs[i as usize % PAGE] = None;
                if (i as usize) < to.next {
                    self.free.push(i);
                }
            }
            for u in self.log.drain(log..).rev() {
                match u {
                    Undo::Obj(i, o) => own(&mut self.pages[i as usize / PAGE]).objs[i as usize % PAGE] = Some(o),
                    Undo::Statics(place, s) => self.statics[place as usize] = s,
                }
            }
        }
        self.marks.truncate(m + 1);
        self.next = to.next;
        self.next_id = to.next_id;
        self.rng = to.rng;
        self.pages.truncate(self.next.div_ceil(PAGE));
        // Nothing written since the mark is left, so its epoch can be used again.
        self.epoch = to.epoch + 1;
        if self.sweeps != to.sweeps {
            self.sweeps = to.sweeps;
            self.free = (0..self.next as u32).rev().filter(|&i| self.pages[i as usize / PAGE].objs[i as usize % PAGE].is_none()).collect();
        }
    }
    /// Go back to a mark and forget it, but keep `v` and whatever it holds that was made since.
    pub fn undo_keeping(&mut self, m: usize, v: &V) -> V {
        let mut any = false;
        v.refs(&mut |_| any = true);
        if !any {
            let next_id = self.next_id;
            self.undo(m);
            self.release(m);
            self.next_id = next_id;
            return v.clone();
        }
        let made: FxHashSet<H> = self.fresh[self.marks[m].fresh..].iter().map(|i| H(*i)).collect();
        let mut keep: IndexMap<H, Obj, FxBuildHasher> = IndexMap::default();
        let mut todo = vec![];
        v.refs(&mut |h| todo.push(h));
        while let Some(h) = todo.pop() {
            if made.contains(&h) && !keep.contains_key(&h) {
                let o = self.get(h).clone();
                o.refs(&mut |h| todo.push(h));
                keep.insert(h, o);
            }
        }
        // Ids given out since are in use by what is kept.
        let next_id = self.next_id;
        self.undo(m);
        self.release(m);
        self.next_id = next_id;
        let to: FxHashMap<H, H> = keep.iter().map(|(&h, o)| (h, self.alloc(Obj::new(o.cls, [], Base::None)))).collect();
        let place = |h: H| to.get(&h).copied().unwrap_or(h);
        for (h, mut o) in keep {
            o.move_refs(&place);
            let n = self.get_mut(to[&h]);
            (n.f, n.base) = (o.f, o.base);
        }
        v.moved(&place)
    }
    /// A copy to run separately from here, with nothing to go back to.
    #[cfg(test)]
    pub fn fork(&self) -> Heap {
        Heap {
            pages: self.pages.clone(), free: self.free.clone(), statics: self.statics.clone(), log: vec![], fresh: vec![], marks: vec![], asleep: None,
            ..*self
        }
    }

    /// Starts the random numbers over. No two seeds have any in common. Nor has one with the game that is dealt
    /// by the same seed, which starts from the seed as it is.
    pub fn seed(&mut self, n: u64) {
        self.rng = n;
        self.rng = self.random();
    }
    pub fn random(&mut self) -> u64 {
        self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Frees what `roots` cannot reach.
    pub fn collect<'a>(&mut self, roots: impl Iterator<Item = &'a V>) {
        let mut mark = vec![false; self.pages.len() * PAGE];
        let mut todo: Vec<u32> = vec![];
        let mut see = |h: H| {
            if !std::mem::replace(&mut mark[h.0 as usize], true) {
                todo.push(h.0);
            }
        };
        roots.for_each(|v| v.refs(&mut see));
        self.statics.iter().flatten().for_each(|s| s.iter().for_each(|v| v.refs(&mut see)));
        while let Some(i) = todo.pop() {
            if let Some(o) = &self.pages[i as usize / PAGE].objs[i as usize % PAGE] {
                o.refs(&mut |h| {
                    if !std::mem::replace(&mut mark[h.0 as usize], true) {
                        todo.push(h.0);
                    }
                });
            }
        }
        self.sweeps += 1;
        self.free.clear();
        let logging = !self.marks.is_empty();
        let mut blanks: [Option<Arc<Page>>; 2] = [None, None];
        for (p, page) in self.pages.iter_mut().enumerate() {
            let m = &mark[p * PAGE..(p + 1) * PAGE];
            let bare = !m.contains(&true);
            if page.objs.iter().zip(m).any(|(o, &m)| o.is_some() && !m) {
                for (i, (o, &m)) in own(page).objs.iter_mut().zip(m).enumerate() {
                    if !m {
                        // Going back would need this one, so the log keeps it.
                        match o.take() {
                            Some(x) if logging && x.seen != self.epoch => self.log.push(Undo::Obj((p * PAGE + i) as u32, x)),
                            _ => {}
                        }
                    }
                }
            }
            // All pages with nothing on them are one, until something is. But what the log has has to be
            // known still, or it would be taken down again after every sweep.
            if bare {
                let known = if logging { page.made.iter().filter(|e| **e == self.epoch).count() } else { 0 };
                if known == 0 || known == PAGE {
                    let made = if known == 0 { 0 } else { self.epoch };
                    *page = blanks[(known > 0) as usize].get_or_insert_with(|| Arc::new(Page { made: [made; PAGE], ..Page::new() })).clone();
                }
            }
            for (i, &m) in m.iter().enumerate() {
                if !m && p * PAGE + i < self.next {
                    self.free.push((p * PAGE + i) as u32);
                }
            }
        }
        self.free.reverse();
        self.live_after_gc = self.next - self.free.len();
        self.allocs = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_seeds_share_random_numbers_or_have_those_of_a_game() {
        let some = |start: &dyn Fn(&mut Heap)| {
            let mut h = Heap::default();
            start(&mut h);
            (0..500).map(|_| h.random()).collect::<Vec<u64>>()
        };
        let of = |n| some(&|h| h.seed(n));
        assert_eq!(of(7), of(7));
        // As `Game::new` does it.
        let game = |n| some(&|h| h.rng = n);
        let all: std::collections::HashSet<u64> = (0..20).flat_map(|n| [of(n), game(n)]).flatten().collect();
        assert_eq!(all.len(), 2 * 20 * 500);
    }

    fn obj(n: i32) -> Obj {
        Obj::new(0, [V::Int(n)], Base::None)
    }
    fn n(h: &Heap, x: H) -> i32 {
        if let V::Int(n) = h.get(x).f.at(0) { n } else { panic!() }
    }

    #[test]
    fn going_back_restores_what_was_written_made_and_freed() {
        let mut h = Heap::default();
        let (a, b) = (h.alloc(obj(1)), h.alloc(obj(2)));
        let outer = h.mark();
        h.get_mut(a).f.set(0, V::Int(10));
        let inner = h.mark();
        h.get_mut(a).f.set(0, V::Int(100));
        let c = h.alloc(obj(3));
        // Only `a` and `c` are still reachable; `b` is swept, and its slot used again.
        h.collect([V::Obj(a), V::Obj(c)].iter());
        let d = h.alloc(obj(4));
        assert_eq!(d, b);
        h.undo(inner);
        assert_eq!((n(&h, a), n(&h, b)), (10, 2));
        h.get_mut(b).f.set(0, V::Int(20));
        h.undo(inner);
        assert_eq!(n(&h, b), 2);
        h.undo(outer);
        assert_eq!((n(&h, a), n(&h, b), h.len()), (1, 2, 2));
        assert_eq!(h.alloc(obj(5)), c);
    }

    #[test]
    fn a_slot_used_over_and_over_is_logged_once() {
        let mut h = Heap::default();
        let a = h.alloc(obj(1));
        let m = h.mark();
        for round in 0..3 {
            for i in 0..5 {
                h.alloc(obj(i));
                h.collect([V::Obj(a)].iter());
            }
            assert_eq!((h.len(), h.fresh.len()), (1, 1), "round {round}");
            let b = h.alloc(obj(7));
            assert_eq!(n(&h, b), 7);
            h.undo(m);
            assert_eq!((h.len(), n(&h, a), h.fresh.len()), (1, 1, 0), "round {round}");
        }
    }

    #[test]
    fn what_is_kept_moves_with_all_it_holds() {
        let mut h = Heap::default();
        let old = h.alloc(obj(1));
        let m = h.mark();
        h.get_mut(old).f.set(0, V::Int(9));
        h.alloc(obj(7));
        let new = h.alloc(obj(2));
        let set = [(K::Obj(new.0), (V::Obj(new), V::Null)), (K::Obj(old.0), (V::Obj(old), V::Null))].into_iter().collect();
        let list = h.alloc(Obj::new(0, [V::Obj(new)], Base::Set(set, false)));
        h.get_mut(new).f = [V::Obj(list)].into();
        let V::Obj(l) = h.undo_keeping(m, &V::Obj(list)) else { panic!() };
        let V::Obj(n) = h.get(l).f.at(0) else { panic!() };
        assert!(matches!(h.get(n).f.at(0), V::Obj(x) if x == l));
        let Base::Set(s, _) = &h.get(l).base else { panic!() };
        assert_eq!(s.keys().cloned().collect::<Vec<_>>(), [K::Obj(n.0), K::Obj(old.0)]);
        assert_eq!((h.len(), super::tests::n(&h, old)), (3, 1));
    }

    #[test]
    fn pages_that_are_emptied_over_and_over_are_logged_once() {
        let mut h = Heap::default();
        let a = h.alloc(obj(1));
        let m = h.mark();
        for round in 0..5 {
            for i in 0..PAGE as i32 * 4 {
                h.alloc(obj(i));
            }
            h.collect([V::Obj(a)].iter());
            assert_eq!((h.len(), h.fresh.len()), (1, PAGE * 4), "round {round}");
        }
        h.undo(m);
        assert_eq!((h.len(), n(&h, a), h.fresh.len()), (1, 1, 0));
    }

    #[test]
    fn going_back_past_several_marks_leaves_nothing_of_them() {
        let mut h = Heap::default();
        let (a, b) = (h.alloc(obj(1)), h.alloc(obj(2)));
        h.mark();
        // In the place of `b`, and changed under a later mark.
        h.collect([V::Obj(a)].iter());
        let c = h.alloc(obj(3));
        assert_eq!(c, b);
        let d = h.alloc(obj(4));
        h.mark();
        h.get_mut(c).f.set(0, V::Int(30));
        h.get_mut(d).f.set(0, V::Int(40));
        h.undo(0);
        assert_eq!((n(&h, a), n(&h, b), h.len(), h.alloc(obj(5))), (1, 2, 2, d));
    }

    #[test]
    fn a_fork_does_not_see_later_writes() {
        let mut h = Heap::default();
        let a = h.alloc(obj(1));
        let f = h.fork();
        h.get_mut(a).f.set(0, V::Int(2));
        assert_eq!((n(&h, a), n(&f, a)), (2, 1));
    }
}
