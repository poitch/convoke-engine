//! Whether two cards are the same thing, however their classes are written: everything one consists of, as
//! text, without the names that a card gives to its own classes and fields.
use crate::java::ast::m;
use crate::java::sym::{intern, Sym};
use crate::vm::program::Class;
use crate::vm::run::Vm;
use crate::vm::value::*;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write;

struct Look<'a> {
    vm: &'a Vm,
    /// What the name of the card's class and of those it brings along begin with.
    card: String,
    own: Vec<Cls>,
    ids: HashMap<u32, usize>,
    path: Vec<H>,
    times: BTreeMap<H, usize>,
    text: String,
}
/// A text that has the number of something in it is the same with another number.
fn without_ids(mut s: String) -> String {
    const LONG: usize = 36;
    let id = |t: &str| t.bytes().enumerate().all(|(i, b)| if [8, 13, 18, 23].contains(&i) { b == b'-' } else { b.is_ascii_hexdigit() });
    let mut i = 0;
    while i + LONG <= s.len() {
        if s.get(i..i + LONG).is_some_and(id) {
            s.replace_range(i..i + LONG, "ID");
        }
        i += 1;
    }
    // Something without a text of its own is told by where it is in memory: `Value@12`.
    let mut out = String::new();
    let mut left = s.as_str();
    while let Some(at) = left.find('@') {
        out += &left[..=at];
        left = left[at + 1..].trim_start_matches(|c: char| c.is_ascii_digit());
    }
    out + left
}
impl<'a> Look<'a> {
    fn new(vm: &'a Vm, class: &str) -> Look<'a> {
        Look { vm, card: class.rsplit_once('.').map_or(class, |c| c.0).to_string() + ".", own: vec![], ids: HashMap::new(), path: vec![], times: BTreeMap::new(), text: String::new() }
    }
    fn class(&mut self, c: Cls) -> String {
        let full = self.vm.prog.name(c);
        if !full.str().starts_with(&self.card) {
            return full.to_string();
        }
        let i = self.own.iter().position(|o| *o == c).unwrap_or_else(|| {
            self.own.push(c);
            self.own.len() - 1
        });
        format!("own{i}")
    }
    fn see(&mut self, v: &V, deep: usize) {
        match v {
            V::Id(i) => {
                let n = self.ids.len();
                let n = *self.ids.entry(*i).or_insert(n);
                write!(self.text, "id{n}").unwrap();
            }
            V::Obj(h) => self.object(*h, deep),
            V::Fun(f) => {
                self.text += "does(";
                for v in f.values() {
                    self.see(v, deep + 1);
                    self.text += ", ";
                }
                self.text += ")";
            }
            V::Enum(c, i) => {
                let c = self.class(*c);
                write!(self.text, "{c}#{i}").unwrap();
            }
            V::Class(c) => {
                let c = self.class(*c);
                self.text += &c;
            }
            V::Dbl(d) => write!(self.text, "{d:?}").unwrap(),
            v => self.text += &without_ids(format!("{v:?}")),
        }
    }
    fn object(&mut self, h: H, deep: usize) {
        *self.times.entry(h).or_default() += 1;
        // What holds itself is told by how far up it is.
        if let Some(at) = self.path.iter().rposition(|p| *p == h) {
            write!(self.text, "up{}", self.path.len() - at).unwrap();
            return;
        }
        self.path.push(h);
        let o = self.vm.heap.get(h).clone();
        let k: &Class = self.vm.prog.class(o.cls);
        let name = self.class(o.cls);
        write!(self.text, "{name} ").unwrap();
        if name.starts_with("own") {
            let mut on: Vec<&str> = k.anc.keys().map(|c| self.vm.prog.name(*c).str()).filter(|c| !c.starts_with(&self.card)).collect();
            on.sort();
            write!(self.text, "is {} ", on.join(" ")).unwrap();
        }
        self.text += "{\n";
        let pad = "  ".repeat(deep + 1);
        let mine: Vec<Sym> = if name.starts_with("own") { k.decl.iter().flat_map(|d| &d.fields).filter(|f| f.mods & m::STATIC == 0).map(|f| f.name).collect() } else { vec![] };
        for (i, (f, _)) in k.fields.iter().enumerate() {
            // What a class is written inside of is nothing about the card.
            if f.str().starts_with("this$") {
                continue;
            }
            let v = o.f.at(i);
            // The ones of its own come last, by their place.
            match mine.iter().position(|m| m == f).filter(|_| i + mine.len() >= k.fields.len()) {
                Some(n) => write!(self.text, "{pad}my{n} = ").unwrap(),
                None => write!(self.text, "{pad}{f} = ").unwrap(),
            }
            self.see(&v, deep + 1);
            self.text += "\n";
        }
        o.base.each(&mut |v| {
            self.text += &pad;
            self.see(v, deep + 1);
            self.text += "\n";
        });
        if let Base::Sb(s) = &o.base {
            writeln!(self.text, "{pad}{s:?}").unwrap();
        }
        write!(self.text, "{}}}", "  ".repeat(deep)).unwrap();
        self.path.pop();
    }
    /// What is there once and held in several places, by class, and which classes the constants of the
    /// card's own are of. Our definitions say what those are wherever they are used.
    fn shared(&mut self) -> [BTreeSet<String>; 2] {
        let (mut constant, mut open): (HashSet<H>, Vec<H>) = Default::default();
        for c in &self.own {
            if let Some(Some(all)) = self.vm.heap.statics.get(self.vm.prog.class(*c).place as usize) {
                all.iter().for_each(|v| v.refs(&mut |h| open.push(h)));
            }
        }
        while let Some(h) = open.pop() {
            if constant.insert(h) {
                self.vm.heap.get(h).refs(&mut |h| open.push(h));
            }
        }
        let held: Vec<H> = self.times.iter().filter(|(_, n)| **n > 1).map(|(h, _)| *h).collect();
        [held, constant.into_iter().collect()].map(|v| v.into_iter().map(|h| self.class(self.vm.heap.get(h).cls)).collect())
    }
}
pub struct Seen {
    pub text: String,
    shared: [BTreeSet<String>; 2],
}
impl Seen {
    /// Where another one differs first, if it does.
    pub fn differs(&self, o: &Seen) -> Option<String> {
        if let Some((a, b)) = self.text.lines().zip(o.text.lines()).find(|(a, b)| a != b) {
            return Some(format!("{} and {}", a.trim(), b.trim()));
        }
        let held = |s: &Seen| -> BTreeSet<String> { s.shared[0].iter().filter(|c| !self.shared[1].contains(*c) && !o.shared[1].contains(*c)).cloned().collect() };
        let (a, b) = (held(self), held(o));
        (a != b).then(|| format!("held in several places: {:?} and {:?}", &a - &b, &b - &a))
    }
}
/// A card and its copy, taken apart.
pub fn look(vm: &mut Vm, class: &str, card: &V) -> Result<Seen, String> {
    let copy = vm.call(card, intern("copy"), &[]).map_err(|e| vm.describe(&e))?;
    let mut l = Look::new(vm, class);
    l.see(card, 0);
    l.text += "\ncopy: ";
    l.see(&copy, 0);
    let shared = l.shared();
    Ok(Seen { text: l.text, shared })
}
