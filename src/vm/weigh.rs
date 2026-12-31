//! What a game's memory goes on, for finding what to make smaller.
use super::run::Vm;
use super::value::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::mem::size_of;
use std::sync::Arc;

#[derive(Default)]
struct Tally(Vec<(String, usize, usize)>, FxHashMap<String, usize>);
impl Tally {
    fn add(&mut self, what: impl Into<String>, bytes: usize) {
        let what = what.into();
        let i = *self.1.entry(what.clone()).or_insert_with(|| {
            self.0.push((what, 0, 0));
            self.0.len() - 1
        });
        self.0[i].1 += 1;
        self.0[i].2 += bytes;
    }
    fn text(mut self, title: &str, most: usize) -> String {
        self.0.sort_by_key(|x| std::cmp::Reverse((x.2, x.1)));
        let mut out = format!("{title}: {} KB\n", self.0.iter().map(|x| x.2).sum::<usize>() / 1024);
        for (what, n, b) in self.0.iter().take(most) {
            out += &format!("  {n:9} {:7} KB  {what}\n", b / 1024);
        }
        out
    }
}

/// Bytes a block takes from the allocator, which hands out multiples of 16.
fn block(n: usize) -> usize {
    n.next_multiple_of(16)
}

fn kind(v: &V) -> &'static str {
    match v {
        V::Null => "null",
        V::Bool(_) => "bool",
        V::Int(_) => "int",
        V::Long(_) => "long",
        V::Dbl(_) => "double",
        V::Char(_) => "char",
        V::Str(_) => "string",
        V::Id(_) => "id",
        V::Enum(..) => "enum",
        V::Obj(_) => "object",
        V::Class(_) => "class",
        V::Fun(_) => "function",
    }
}

impl Vm {
    pub fn weigh(&self) -> String {
        let (mut parts, mut classes, mut kinds, mut maps, mut lists) = (Tally::default(), Tally::default(), Tally::default(), Tally::default(), Tally::default());
        let mut shared: FxHashSet<usize> = Default::default();
        let size = |n: usize| match n {
            0 => "0", 1 => "1", 2 => "2", 3..=4 => "3-4", 5..=8 => "5-8", 9..=16 => "9-16", 17..=64 => "17-64", _ => "more",
        };
        fn value(v: &V, parts: &mut Tally, shared: &mut FxHashSet<usize>) {
            match v {
                V::Str(s) if shared.insert(Arc::as_ptr(s) as usize) => parts.add("strings", 48 + block(s.capacity())),
                V::Fun(f) if shared.insert(Arc::as_ptr(f) as usize) => {
                    parts.add("functions", block(16 + size_of::<Fun>()));
                    match &f.k {
                        FunK::Lambda(_, c) => c.iter().for_each(|v| value(v, parts, shared)),
                        FunK::Lib(_, c) => c.iter().for_each(|v| value(v, parts, shared)),
                        FunK::Bound(v, _) => value(v, parts, shared),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        for o in self.heap.objects() {
            classes.add(self.prog.name(o.cls).to_string(), o.size());
            parts.add("fields", o.f.bytes());
            for v in o.f.iter() {
                kinds.add(kind(&v), 8);
                value(&v, &mut parts, &mut shared);
            }
            match &o.base {
                Base::List(l) => {
                    parts.add("lists", l.bytes());
                    lists.add(size(l.len()), l.bytes());
                    l.iter().for_each(|v| value(v, &mut parts, &mut shared));
                }
                Base::Map(m, _) | Base::Set(m, _) => {
                    let set = matches!(o.base, Base::Set(..));
                    let b = m.bytes();
                    parts.add(if set { "sets" } else { "maps" }, b);
                    maps.add(format!("{} of {}", if set { "set" } else { "map" }, size(m.len())), b);
                    for (k, v) in m.values() {
                        value(k, &mut parts, &mut shared);
                        value(v, &mut parts, &mut shared);
                    }
                }
                Base::None => {}
                b => parts.add("others", b.bytes()),
            }
        }
        let (live, slots) = (self.heap.len(), self.heap.pages() * 64);
        parts.add("slots in use", live * 36);
        parts.add("slots free", (slots - live) * 36);
        // What only an earlier state of the game holds.
        let state = self.prog.find_str("mage.game.GameState");
        let states: Vec<H> = self.heap.all().filter(|(_, o)| Some(o.cls) == state).map(|x| x.0).collect();
        let now = self.roots.last().and_then(|g| {
            let V::Obj(h) = g else { return None };
            let o = self.heap.get(*h);
            let i = *self.prog.class(o.cls).slot.get(&crate::java::sym::intern("state"))?;
            if let V::Obj(s) = o.f.at(i as usize) { Some(s) } else { None }
        });
        let mut seen: FxHashSet<H> = states.iter().copied().filter(|s| Some(*s) != now).collect();
        let mut todo: Vec<H> = vec![];
        for v in self.stack.iter().chain(&self.roots).chain(self.heap.statics.iter().flatten().flat_map(|s| s.iter())) {
            v.refs(&mut |h| todo.push(h));
        }
        while let Some(h) = todo.pop() {
            if seen.insert(h) {
                self.heap.get(h).refs(&mut |h| todo.push(h));
            }
        }
        let mut earlier = Tally::default();
        for (_, o) in self.heap.all().filter(|(h, _)| !seen.contains(h)) {
            earlier.add(self.prog.name(o.cls).to_string(), o.size());
        }
        // What points at the states that are not written small, by the way there from what never moves.
        let mut from: FxHashMap<H, H> = Default::default();
        for (h, o) in self.heap.all() {
            o.refs(&mut |to| if from.get(&to).is_none_or(|f| f.0 > h.0) { from.insert(to, h); });
        }
        let mut holders = Tally::default();
        for h in states.iter().filter(|h| !self.heap.is_frozen(**h)) {
            let (mut way, mut at) = (String::new(), *h);
            for _ in 0..5 {
                let Some(f) = from.get(&at) else { break };
                let o = self.heap.get(*f);
                let slot = self.prog.class(o.cls).slot.iter().find(|(_, i)| matches!(o.f.at(**i as usize), V::Obj(x) if x == at)).map_or("", |x| x.0.str());
                way += &format!(" < {}.{slot}", self.prog.name(o.cls).to_string().rsplit('.').next().unwrap_or(""));
                at = *f;
            }
            holders.add(way, 0);
        }
        // What the states written small still have outside, that the game itself has no hold of.
        let mut inside: FxHashSet<H> = Default::default();
        let mut todo: Vec<H> = self.stack.iter().chain(&self.roots).chain(self.heap.statics.iter().flatten().flat_map(|s| s.iter())).flat_map(|v| {
            let mut x = vec![];
            v.refs(&mut |h| x.push(h));
            x
        }).collect();
        while let Some(h) = todo.pop() {
            if !self.heap.is_frozen(h) && inside.insert(h) {
                self.heap.get(h).refs(&mut |h| todo.push(h));
            }
        }
        let mut outside = Tally::default();
        for h in states.iter().filter(|h| self.heap.is_frozen(**h)) {
            let mut tops = vec![];
            self.heap.get(*h).refs(&mut |h| tops.push(h));
            for top in tops {
                let (mut n, mut todo) = (0, vec![top]);
                while let Some(h) = todo.pop() {
                    if inside.insert(h) {
                        n += self.heap.get(h).size();
                        self.heap.get(h).refs(&mut |h| todo.push(h));
                    }
                }
                if n > 0 {
                    outside.add(self.prog.name(self.heap.get(top).cls).to_string(), n);
                }
            }
        }
        let mut out = format!("{live} objects, {} states; {} bytes a value, {} an object\n", states.len(), size_of::<V>(), size_of::<Option<Obj>>());
        out += &parts.text("parts", 20);
        out += &classes.text("classes", 45);
        out += &earlier.text("held by earlier states only", 6);
        out += &holders.text("states not written small, and what holds them", 12);
        out += &outside.text("what states written small have outside, with all it leads to", 14);
        out += &kinds.text("fields hold", 12);
        out += &maps.text("maps and sets", 20);
        out += &lists.text("lists", 10);
        out
    }
}
