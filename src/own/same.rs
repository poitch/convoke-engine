//! Whether two cards are the same thing, however their classes are written: everything one consists of, as
//! text, without the names that a card gives to its own classes and fields.
use crate::java::ast::m;
use crate::java::sym::{intern, Sym};
use crate::vm::program::Class;
use crate::vm::run::Vm;
use crate::vm::value::*;
use std::collections::HashMap;
use std::fmt::Write;

struct Look<'a> {
    vm: &'a Vm,
    /// What the name of the card's class and of those it brings along begin with.
    card: String,
    own: Vec<Cls>,
    ids: HashMap<String, usize>,
    /// What was seen already, by when it was.
    seen: HashMap<H, usize>,
    text: String,
}
/// Something without a text of its own is told by where it is in memory: `Value@12`.
fn without_places(s: &str) -> String {
    let (mut out, mut left) = (String::new(), s);
    while let Some(at) = left.find('@') {
        out += &left[..=at];
        left = left[at + 1..].trim_start_matches(|c: char| c.is_ascii_digit());
    }
    out + left
}
impl<'a> Look<'a> {
    fn new(vm: &'a Vm, class: &str) -> Look<'a> {
        Look { vm, card: class.rsplit_once('.').map_or(class, |c| c.0).to_string() + ".", own: vec![], ids: HashMap::new(), seen: HashMap::new(), text: String::new() }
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
    /// An id is another one each time. What can be told is where it comes up again.
    fn id(&mut self, text: &str) -> String {
        let n = self.ids.len();
        format!("id{}", self.ids.entry(text.into()).or_insert(n))
    }
    /// The same for those in a text.
    fn with_ids(&mut self, s: &str) -> String {
        const LONG: usize = 36;
        let is = |t: &str| t.bytes().enumerate().all(|(i, b)| if [8, 13, 18, 23].contains(&i) { b == b'-' } else { b.is_ascii_hexdigit() });
        let (mut out, mut from, mut i) = (String::new(), 0, 0);
        while i + LONG <= s.len() {
            match s.get(i..i + LONG).filter(|t| is(t)) {
                Some(t) => {
                    out += &s[from..i];
                    out += &self.id(t);
                    i += LONG;
                    from = i;
                }
                None => i += 1,
            }
        }
        without_places(&(out + &s[from..]))
    }
    fn see(&mut self, v: &V, deep: usize) {
        match v {
            V::Id(i) => {
                let id = self.id(&self.vm.id_text(*i));
                self.text += &id;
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
            v => {
                let said = self.with_ids(&format!("{v:?}"));
                self.text += &said;
            }
        }
    }
    fn object(&mut self, h: H, deep: usize) {
        // One thing in several places is not as many that are alike.
        if let Some(n) = self.seen.get(&h) {
            write!(self.text, "the same as {n}").unwrap();
            return;
        }
        self.seen.insert(h, self.seen.len());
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
            let s = self.with_ids(&format!("{s:?}"));
            writeln!(self.text, "{pad}{s}").unwrap();
        }
        write!(self.text, "{}}}", "  ".repeat(deep)).unwrap();
    }
}
/// Where two cards differ first, if they do.
pub fn differs(a: &str, b: &str) -> Option<String> {
    let (mut a, mut b) = (a.lines(), b.lines());
    loop {
        match (a.next(), b.next()) {
            (None, None) => return None,
            (a, b) if a != b => return Some(format!("{} and {}", a.unwrap_or("nothing").trim(), b.unwrap_or("nothing").trim())),
            _ => {}
        }
    }
}
/// A card, its copy, and the constants of its classes, each by its class and its name: all of it taken apart.
/// What only happens in a game is not in there: what a function or a method does, and what is made there.
pub fn look(vm: &mut Vm, class: &str, card: &V, constants: &[(String, String)]) -> Result<String, String> {
    let copy = vm.call(card, intern("copy"), &[]).map_err(|e| vm.describe(&e))?;
    let mut all = vec![("".to_string(), card.clone()), ("copy: ".into(), copy)];
    for (i, (class, name)) in constants.iter().enumerate() {
        let c = vm.prog.find_str(class).ok_or(format!("there is no class {class}"))?;
        let at = vm.class(c).statics.get(&intern(name)).ok_or(format!("{class} has no {name}"))?.0;
        all.push((format!("constant {}: ", i + 1), vm.get_static(c, at).map_err(|e| vm.describe(&e))?));
    }
    let mut l = Look::new(vm, class);
    for (what, v) in &all {
        l.text += what;
        l.see(v, 0);
        l.text += "\n";
    }
    Ok(l.text)
}
