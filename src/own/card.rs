//! A whole card: its class and the ones it brings along, out of Java and as our definition.
use super::lib::{handed, handed_on, takes_as_many, Ends, Lib, Names, ALSO};
use super::read::{self, letter, own_name, Inner, Scope, OWN};
use super::tree::*;
use super::words::{java_name, mine, typed, Sort, Words, STAYS};
use crate::java::ast::*;
use crate::java::parse::parse;
use crate::java::sym::{intern, Sym};
use crate::java::walk;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    /// The card, and then `part1`, `part2`... in the order they are first spoken of.
    pub parts: Vec<Part>,
    /// `shared1`, `shared2`...: things that there is one of for all copies of the card.
    pub shared: Vec<(String, X)>,
    /// What stands for the changes that the engine makes in XMage's Java of it, and that are in this.
    pub mended: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub name: String,
    pub params: Vec<(String, String)>,
    /// What it is built on, with what that is given.
    pub make: X,
    /// What else it is.
    pub also: Vec<String>,
    pub fields: Vec<Field>,
    /// There is only ever one of it.
    pub single: bool,
    pub copy: Copy,
    pub lets: Vec<(String, X)>,
    pub mods: Vec<X>,
    /// What is done while it is made, if that differs from time to time.
    pub begin: Vec<St>,
    pub methods: Vec<Method>,
}
/// What a copy of something is.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Copy {
    /// The same with the same fields.
    #[default]
    Usual,
    /// Not of its own kind, but of what it is built on.
    None,
    /// A new one, to which this is done with the `old` one.
    From(Vec<St>),
    /// Whatever this gives.
    Own(Vec<St>),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub ty: String,
    pub first: Option<X>,
    /// A copy of the whole gets a copy of this, and not the same one.
    pub copied: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Method {
    pub word: String,
    /// Its parameters and what it gives, if it is not one that the rules call.
    pub own: Option<(Vec<(String, String)>, String)>,
    /// It is the class's, and not said of one of its kind.
    pub fixed: bool,
    pub body: Vec<St>,
}

impl Card {
    /// The same card with every expression and type put through something.
    fn through(self, x: &dyn Fn(X) -> R<X>, make: &dyn Fn(X) -> R<X>, all: &dyn Fn(Vec<St>) -> R<Vec<St>>, ty: &dyn Fn(&str) -> R<String>) -> R<Card> {
        let named = |v: Vec<(String, String)>| v.into_iter().map(|(n, t)| Ok((n, ty(&t)?))).collect::<R<Vec<_>>>();
        let parts = self.parts.into_iter().map(|p| {
            Ok(Part {
                make: make(p.make)?,
                params: named(p.params)?,
                also: p.also.iter().map(|t| ty(t)).collect::<R<_>>()?,
                copy: match p.copy {
                    Copy::From(b) => Copy::From(all(b)?),
                    Copy::Own(b) => Copy::Own(all(b)?),
                    c => c,
                },
                begin: all(p.begin)?,
                fields: p.fields.into_iter().map(|f| Ok(Field { ty: ty(&f.ty)?, first: f.first.map(x).transpose()?, ..f })).collect::<R<_>>()?,
                lets: p.lets.into_iter().map(|(n, v)| Ok((n, x(v)?))).collect::<R<_>>()?,
                mods: p.mods.into_iter().map(|m| match m {
                    // A field of the card's own.
                    X::Set(o, l, r) if matches!(*l, X::Var(_)) => Ok(X::Set(o, l, Box::new(x(*r)?))),
                    m => x(m),
                }).collect::<R<_>>()?,
                methods: p.methods.into_iter().map(|m| Ok(Method { body: all(m.body)?, own: m.own.map(|(v, r)| Ok::<_, String>((named(v)?, ty(&r)?))).transpose()?, ..m })).collect::<R<_>>()?,
                ..p
            })
        });
        Ok(Card { parts: parts.collect::<R<_>>()?, shared: self.shared.into_iter().map(|(n, v)| Ok((n, x(v)?))).collect::<R<_>>()?, mended: self.mended })
    }
    pub fn say(self, w: &Words) -> R<Card> {
        self.through(&|x| w.say(x), &|x| w.say_make(x), &|b| w.say_all(b), &|t| w.ty(t))
    }
    pub fn java(self, w: &Words) -> R<Card> {
        self.through(&|x| w.java(x), &|x| w.java(x), &|b| w.java_all(b), &|t| w.java_ty(t))
    }
}

/// Constants by the class that has them, without its package, and by name.
pub type Constants = Vec<(String, String)>;
/// A card out of XMage's Java.
pub struct Converted {
    pub card: Card,
    /// The Java that this stands for.
    pub java: Card,
    /// Where XMage's Java has what is shared here.
    pub constants: Constants,
}
/// A card's definition from its Java. The first thing that has no word is the error.
pub fn convert(lib: &Lib, w: &Words, src: &str) -> R<Converted> {
    let (raw, constants) = raw(lib, w, src).map_err(|e| e.replace(OWN, ""))?;
    let card = raw.clone().say(w)?;
    // Whatever the table says, the way back has to lead to where this came from.
    let long = |c: Card| c.through(&|x| w.long(x), &|x| w.long(x), &|b| each_in(b, &mut |x| w.long(x)), &|t| Ok(t.to_string()));
    let java = card.clone().java(w)?;
    let (raw, back) = (long(raw)?, long(java.clone())?);
    if back != raw {
        return Err(format!("the words mean something else than the Java: {}", differs(&raw, &back)));
    }
    Ok(Converted { card, java, constants })
}
/// Where two cards that should be the same are not.
pub fn differs(a: &Card, b: &Card) -> String {
    let (a, b) = (format!("{a:?}"), format!("{b:?}"));
    let at = a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count();
    let near = |s: &str| s.chars().skip(at.saturating_sub(60)).take(180).collect::<String>();
    format!("{} | {}", near(&a), near(&b))
}

/// Everything a card needs a word for that has none, and whether that is all of it. What stands in the way besides is
/// for `convert` to say.
pub fn lacks(lib: &Lib, w: &Words, src: &str) -> (Vec<X>, bool) {
    let said = raw(lib, w, src).and_then(|c| c.0.say(w));
    (super::words::lacked(), said.is_ok())
}

/// A card's Java with the names taken away and everything put where it is used.
fn raw(lib: &Lib, w: &Words, src: &str) -> R<(Card, Constants)> {
    let f = parse(src)?;
    let names = Arc::new(Names::of(&f));
    // The card itself is the one that is made from its owner and its set.
    let of_card = |k: &Method_| k.name.str() == "<init>" && k.params.len() > 1 && k.params[1].1.name.str() == "CardSetInfo";
    let first = f.classes.iter().find(|c| c.methods.iter().any(of_card)).or(f.classes.first()).ok_or("an empty file")?;
    let (mut classes, mut outer) = (HashMap::new(), HashMap::new());
    fn gather(all: &[Arc<ClassDecl>], within: Option<&str>, classes: &mut HashMap<String, Arc<ClassDecl>>, outer: &mut HashMap<String, String>) -> R<()> {
        for c in all {
            let name = own_name(c.name.str());
            within.map(|w| outer.insert(name.clone(), w.to_string()));
            gather(&c.inners, Some(&name), classes, outer)?;
            if classes.insert(name.clone(), Arc::new(ClassDecl { name: intern(&name), ..(**c).clone() })).is_some() {
                return Err(format!("two classes called {name}"));
            }
        }
        Ok(())
    }
    gather(&f.classes, None, &mut classes, &mut outer)?;
    if f.imports.iter().map(|i| i.1).chain(f.statics.iter().map(|s| s.1)).chain(f.stars.iter().copied()).any(|i| names.here(i.str()).is_some()) {
        return Err("an import of something in the same file".into());
    }
    let mut m = Maker { lib, w, names, classes, outer, methods: vec![], me: String::new(), things: vec![], renamed: Default::default(), consts: Default::default(), kinds: Default::default(), always: None, numbers: vec![], scopes: Default::default(), roots: Default::default(), inner: Default::default(), alone: false, made: Default::default(), around: Default::default(), asked: 0, shared: vec![] };
    // What a class has from what it is built on can be what another one is built on.
    for _ in 0..9 {
        let roots = m.classes.values().map(|c| (c.name.to_string(), m.built_on(c))).collect();
        let inner = m.classes.values().map(|c| (c.name.to_string(), m.inner_of(c, m.roots(c.name.str())))).collect();
        if m.roots == roots && *m.inner == inner {
            break;
        }
        (m.roots, m.inner) = (roots, Arc::new(inner));
        m.scopes.borrow_mut().clear();
    }
    if let Some(c) = m.classes.keys().filter(|c| m.on_own(c)).min() {
        return Err(format!("{c}: {ON_OWN}"));
    }
    m.methods = m.classes.values().flat_map(|c| m.owns(c)).collect();
    if lib.lends(first.name.str()) {
        return Err("another card uses what is in the file of this one".into());
    }
    let mut card = Card::default();
    m.numbers.push(own_name(first.name.str()));
    loop {
        let (i, n) = (card.parts.len(), card.shared.len());
        if let Some(name) = m.numbers.get(i).cloned() {
            let c = m.classes[&name].clone();
            let part = m.class(&c, i == 0).map_err(|e| if i == 0 { e } else { format!("{name}: {e}") })?;
            card.parts.push(m.numbered(part, i)?);
        } else if let Some((c, f)) = m.shared.get(n) {
            let make = m.consts[c].get(f).cloned().ok_or_else(|| no_value(f))?;
            card.shared.push((format!("shared{}", n + 1), m.numbered(Part { make, ..Default::default() }, 0)?.make));
        } else {
            break;
        }
    }
    // XMage's cards without a cost say so with `null` or with an empty text, and it makes the same of both.
    if let X::New(c, a) = &mut card.parts[0].make {
        if c == "CardImpl" && a.get(3) == Some(&X::Null) {
            a[3] = X::Str(String::new());
        }
    }
    let whole = |c: &String| {
        let mut all: Vec<&str> = [c].into_iter().chain(m.outside_of(c)).map(String::as_str).collect();
        all.reverse();
        all.join(".").replace(OWN, "")
    };
    let constants = m.shared.iter().map(|(c, n)| (whole(c), n.clone())).collect();
    Ok((card, constants))
}

const ON_OWN: &str = "built on a class of the card's own";
const CHOICE: &str = "it has to be put together step by step";
fn no_value(constant: &str) -> String {
    format!("{constant} has no value by then")
}

/// A method of the card's own that nothing outside of it knows.
struct Own {
    class: String,
    name: String,
    n: usize,
    fixed: bool,
}
struct Thing {
    made: X,
    /// If it is a part of something, of what.
    of: Option<usize>,
    mods: Vec<(u8, X)>,
    subs: Vec<(X, usize)>,
    /// Something was given it already.
    placed: bool,
}
struct Maker<'a> {
    lib: &'a Lib,
    w: &'a Words,
    names: Arc<Names>,
    classes: HashMap<String, Arc<ClassDecl>>,
    /// Which class a class is written inside of.
    outer: HashMap<String, String>,
    methods: Vec<Own>,
    /// The class that is looked at.
    me: String,
    things: Vec<Thing>,
    /// What the class was given and then did something to, as the thing that this made of it.
    renamed: HashMap<String, usize>,
    /// What the constants of each class are.
    consts: HashMap<String, HashMap<String, X>>,
    /// The kinds of locals, of things by their number, and of constants by class and name.
    kinds: BTreeMap<String, String>,
    /// Those that are the same whatever is being made, until there is another class.
    always: Option<BTreeMap<String, String>>,
    /// Classes of the card's own, in the order they are first spoken of.
    numbers: Vec<String>,
    /// What names mean in each class, before there are any locals.
    scopes: std::cell::RefCell<HashMap<String, Scope<'a>>>,
    /// What each class is built on, and what can be named with it in front.
    roots: HashMap<String, Vec<String>>,
    inner: Arc<HashMap<String, Inner>>,
    /// What is looked at is a statement of its own, and not part of something.
    alone: bool,
    /// Classes that are made in the middle of an expression, and what is around each.
    made: Arc<Mutex<Vec<read::Made>>>,
    around: HashMap<String, HashSet<Sym>>,
    /// How many things there were when one was last asked something. Nothing is done to those from then on, or the
    /// answer would depend on where it is written, and what gave it may have done something to them.
    asked: usize,
    /// Constants for which something is made, by class and name, in the order they are first spoken of. There is one
    /// of each for all copies of the card, and it stays that: the card's own code can do something to it, and the
    /// rules look for it in the card's classes when a word of the card changes (`vm/words.rs`).
    shared: Vec<(String, String)>,
}
impl<'a> Maker<'a> {
    /// A class of the card's own, by what it goes by here.
    fn own(&self, class: &str) -> Option<&Arc<ClassDecl>> {
        self.classes.get(class)
    }
    /// The classes that one is written inside of, from the nearest out.
    fn outside_of(&self, class: &str) -> impl Iterator<Item = &String> {
        let outer = &self.outer;
        std::iter::successors(outer.get(class), move |o| outer.get(*o))
    }
    /// What a class of the card's own is built on.
    fn roots(&self, class: &str) -> &[String] {
        self.roots.get(class).map_or(&[], |r| r)
    }
    /// The same from its Java, where the names are those of what is around it.
    fn built_on(&self, c: &ClassDecl) -> Vec<String> {
        let around = self.outer.get(c.name.str()).map_or_else(|| self.nowhere(), |o| self.scope(&self.classes[o]));
        c.ext.iter().chain(&c.imps).map(|t| around.class(t.name)).collect()
    }
    /// Whether one is built on another one of them. None of XMage's cards has such a class.
    fn on_own(&self, class: &str) -> bool {
        self.roots(class).iter().any(|r| self.own(r).is_some())
    }
    /// The classes that one of the card's own has inside of it, and those that it has from what it is built on.
    fn inner_of(&self, c: &ClassDecl, roots: &[String]) -> Inner {
        let mut all: Inner = c.inners.iter().map(|i| (i.name.to_string(), own_name(i.name.str()))).collect();
        roots.iter().flat_map(|r| self.lib.left(r)).for_each(|(n, c)| _ = all.entry(n).or_insert(c));
        all
    }
    /// Whether nothing outside of the card knows a method.
    fn is_own(&self, c: &ClassDecl, k: &Method_) -> bool {
        let (name, n) = (k.name.str(), k.params.len());
        !["<init>", "copy", "toString", "equals", "hashCode"].contains(&name)
            && !self.roots(c.name.str()).iter().any(|r| self.lib.knows(r, name, n))
            && !k.marks.iter().any(|m| m.0.str() == "Override")
    }
    /// Those that a class has.
    fn owns(&self, c: &ClassDecl) -> Vec<Own> {
        c.methods.iter().filter(|k| self.is_own(c, k)).map(|k| Own { class: c.name.to_string(), name: k.name.to_string(), n: k.params.len(), fixed: k.mods & m::STATIC != 0 }).collect()
    }
    /// Whether a constructor of a class is given another one of it.
    fn copies_its_own(&self, c: &ClassDecl, m: &Method_) -> bool {
        matches!(m.params.as_slice(), [(_, t)] if self.scope(c).class(t.name) == c.name.str())
    }
    /// Reads something with `f`. A class without a name that is in it is one of the card's own from then on.
    fn read<T>(&mut self, sc: &mut Scope, f: impl FnOnce(&mut Scope) -> R<T>) -> R<T> {
        let x = f(sc);
        let made: Vec<(Arc<ClassDecl>, HashSet<Sym>)> = {
            let all = self.made.lock().unwrap();
            all.iter().filter(|m| !self.classes.contains_key(m.decl.name.str())).map(|m| (m.decl.clone(), m.around.clone())).collect()
        };
        for (c, around) in made {
            let n = c.name.to_string();
            self.classes.insert(n.clone(), c.clone());
            self.outer.insert(n.clone(), self.me.clone());
            self.around.insert(n.clone(), around);
            self.roots.insert(n, self.built_on(&c));
            self.methods.extend(self.owns(&c));
            self.always = None;
            let more = self.kinds_of(&c);
            self.kinds.extend(more);
        }
        x
    }
    /// What names mean in the card's file, outside of any class.
    fn nowhere(&self) -> Scope<'a> {
        let mut sc = Scope::new(self.names.clone(), Some(self.lib));
        sc.made = self.made.clone();
        sc.near = self.names.top.iter().map(|c| (c.to_string(), own_name(c.str()))).collect();
        sc.inner = self.inner.clone();
        sc.own = self.classes.values().cloned().collect();
        sc
    }
    fn scope(&self, c: &ClassDecl) -> Scope<'a> {
        self.scopes.borrow_mut().entry(c.name.to_string()).or_insert_with(|| self.new_scope(c)).clone()
    }
    fn new_scope(&self, c: &ClassDecl) -> Scope<'a> {
        let mut sc = self.nowhere();
        sc.around = self.around.get(c.name.str()).cloned().unwrap_or_default();
        // Classes that this one is inside of, and at last itself.
        let around: Vec<_> = self.outside_of(c.name.str()).map(|o| &*self.classes[o]).collect();
        for c in around.into_iter().rev().chain([c]) {
            // What a class has comes before what is around it, and that before what the file brings in.
            sc.statics.retain(|n, _| !self.holds_field(c, *n) && !self.holds_method(c, *n));
            sc.consts.retain(|n, _| !self.holds_field(c, *n));
            sc.consts.extend(self.roots(c.name.str()).iter().flat_map(|r| self.lib.constants(r)));
            let (fixed, its): (Vec<_>, Vec<_>) = c.fields.iter().partition(|f| f.mods & m::STATIC != 0);
            its.iter().for_each(|f| drop(sc.consts.remove(&f.name)));
            sc.consts.extend(fixed.iter().map(|f| f.name).chain(c.consts.iter().map(|e| e.name)).map(|n| (n, c.name.to_string())));
            sc.near.extend(self.inner_of(c, self.roots(c.name.str())));
        }
        sc.fields.extend(own_fields(c));
        sc
    }
    /// Whether something of a class has such a field, its own or from what it is built on, and the same for a method.
    fn holds_field(&self, c: &ClassDecl, field: Sym) -> bool {
        c.fields.iter().any(|f| f.name == field) || self.roots(c.name.str()).iter().any(|r| self.lib.holds(r, field.str()))
    }
    fn holds_method(&self, c: &ClassDecl, method: Sym) -> bool {
        !self.methods_of(c, method, None).is_empty()
    }
    /// Those methods, as `Lib::methods` says it.
    fn methods_of(&self, c: &ClassDecl, method: Sym, n: Option<usize>) -> Vec<(String, bool)> {
        let own = c.methods.iter().filter(|m| m.name == method && n.is_none_or(|n| takes_as_many(m, n))).map(|m| m.mods & m::STATIC != 0);
        let every = ENUMS_METHODS.iter().filter(|m| c.kind == Kind::Enum && m.0 == method.str()).map(|m| m.1);
        let above = self.roots(c.name.str()).iter().flat_map(|r| self.lib.methods(r, method.str(), n));
        own.chain(every).map(|fixed| (c.name.to_string(), fixed)).chain(above).collect()
    }
    /// What is made anywhere in the card's classes, and with how many things, where that is said: not in `Class::new`.
    fn calls(&self) -> R<HashSet<(String, Option<usize>)>> {
        let (mut all, mut left) = (HashSet::new(), vec![]);
        left.extend(self.classes.values().map(|c| (c.clone(), self.scope(c))));
        while let Some((c, sc)) = left.pop() {
            let mut see = |e: &Expr| {
                match &e.k {
                    E::New(_, t, v, None) => drop(all.insert((sc.class(t.name), Some(v.len())))),
                    // One without a name can make something too, and name what it has from what it is built on.
                    E::New(_, t, _, Some(c)) => {
                        let mut sc = sc.clone();
                        sc.near.extend(self.inner_of(c, &[sc.class(t.name)]));
                        left.push((c.clone(), sc));
                    }
                    E::MethodRef(on, n) if n.str() == "new" => {
                        if let Ok(X::Class(c)) = read::expr(on, &mut sc.clone()) {
                            all.insert((c, None));
                        }
                    }
                    _ => {}
                }
                false
            };
            for b in c.methods.iter().filter_map(|m| m.body.as_ref()) {
                walk::stmts(&b.stmts()?, &mut see);
            }
            for i in &c.inits {
                match i {
                    Init::Field { value, .. } => walk::expr(value, &mut see),
                    Init::Block { body, .. } => walk::stmts(body, &mut see),
                }
            }
        }
        Ok(all)
    }
    fn class(&mut self, c: &ClassDecl, is_card: bool) -> R<Part> {
        if c.kind == Kind::Interface {
            return Err("an interface of its own".into());
        }
        let mut p = Part { name: "card".into(), ..Default::default() };
        self.me = c.name.to_string();
        self.forget();
        let me = c.name.str();
        if self.on_own(me) {
            return Err(ON_OWN.into());
        }
        let mut makers: Vec<&Method_> = c.methods.iter().filter(|m| m.name.str() == "<init>" && !self.copies_its_own(c, m)).collect();
        // One that the card never calls is not part of it.
        if makers.len() > 1 {
            let its: Option<Vec<usize>> = self.calls()?.into_iter().filter(|c| c.0 == me).map(|c| c.1).collect();
            let mut its = its.ok_or("nobody says which of its constructors new is")?;
            let mut i = 0;
            while let Some(n) = its.get(i).copied() {
                // One that hands on to another calls that, unless it is for any number of things: that stays as it is.
                let on = makers.iter().filter(|m| !m.varargs && m.params.len() == n).filter_map(|m| Some(handed(m)?.len()));
                let on: Vec<usize> = on.filter(|n| !its.contains(n)).collect();
                its.extend(on);
                i += 1;
            }
            makers.retain(|m| its.iter().any(|n| takes_as_many(m, *n)));
            if makers.is_empty() {
                return Err("no call of any of its constructors was found".into());
            }
        }
        // One that only calls another is not needed: whoever calls it can call that. One for any number of things
        // gives it something else than it was given.
        if makers.len() > 1 {
            makers.retain(|m| m.varargs || handed(m).is_none());
        }
        if makers.len() > 1 {
            return Err("more than one constructor".into());
        }
        if c.kind == Kind::Enum {
            p.single = true;
            if c.consts.len() != 1 || !c.consts[0].args.is_empty() || c.consts[0].body.is_some() || !makers.is_empty() {
                return Err("an enum with more to it than one value".into());
            }
            // The value is always written as `instance`, and Java can ask for what it is called.
            if c.consts[0].name.str() != "instance" {
                return Err("an enum whose value is not called instance".into());
            }
        }
        let mut sc = self.scope(c);
        let mut given = vec![];
        let mut body = vec![];
        if let Some(k) = makers.first() {
            if k.varargs {
                return Err("a constructor for any number of things".into());
            }
            if is_card && k.params.len() != 2 {
                return Err("a card that wants to know more than its owner and its set".into());
            }
            for (i, (n, t)) in k.params.iter().enumerate() {
                if is_card {
                    sc.bind(*n, ["ownerId", "setInfo"][i]);
                } else {
                    let to = sc.local(*n);
                    let ty = sc.ty(t);
                    self.kinds.insert(to.clone(), ty.clone());
                    p.params.push((to, ty));
                }
            }
            let b = k.body.as_ref().ok_or("a constructor without a body")?.stmts()?;
            body = self.read(&mut sc, |sc| read::stmts(&b, sc))?;
            if let Some(St::Do(X::Call(on, n, v))) = body.first() {
                if **on == X::var("this") && n == "super" {
                    given = v.clone();
                    body.remove(0);
                } else if n == "this" {
                    return Err("a constructor that calls another".into());
                }
            }
        }
        let mut on = self.roots(me).iter().cloned();
        let base = on.next().unwrap_or("Object".into());
        p.also = on.collect();
        // Fields begin as something before the constructor says more, and Java has them in this order.
        let mut fresh = self.scope(c);
        for f in c.fields.iter().filter(|f| f.mods & m::STATIC == 0) {
            p.fields.push(Field { name: fresh.fields[&f.name].clone(), ty: fresh.ty(&f.ty), first: None, copied: false });
        }
        // Every constructor begins with these.
        let mut blocks = vec![];
        for i in &c.inits {
            match i {
                Init::Field { idx, value } if c.fields[*idx].mods & m::STATIC == 0 => {
                    // A definition has the blocks after all of the fields.
                    if !blocks.is_empty() {
                        return Err("a field with a value after a block that every constructor begins with".into());
                    }
                    let x = self.read(&mut fresh, |sc| read::expr(value, sc))?;
                    let x = self.settle(x)?;
                    let n = &fresh.fields[&c.fields[*idx].name];
                    p.fields.iter_mut().find(|f| f.name == *n).unwrap().first = Some(x);
                }
                Init::Block { is_static: false, body } => blocks.extend(self.read(&mut fresh, |sc| read::stmts(body, sc))?),
                _ => {}
            }
        }
        let mut its = BTreeMap::new();
        locals(&blocks, &mut its);
        if !its.is_empty() {
            return Err("a block that every constructor begins with, with locals".into());
        }
        body.splice(0..0, blocks.iter().cloned());
        for differs in [false, true] {
            self.things.clear();
            self.renamed.clear();
            self.asked = 0;
            // `this`, whatever is done to it.
            let this = self.thing(X::var("this"));
            let mut env = HashMap::new();
            let given = given.iter().map(|g| self.eval(g.clone(), &mut env)).collect::<R<Vec<_>>>()?;
            let given = self.whole(&base, given, true)?;
            match self.exec(if differs { vec![] } else { body.clone() }, &mut env) {
                Err(e) if e == CHOICE => continue,
                e => e?,
            }
            if differs {
                p.begin = self.settled(std::mem::take(&mut body))?;
            }
            self.finish(this, X::New(base.clone(), given), &mut p)?;
            break;
        }
        self.copies(c, &base, blocks, &mut p)?;
        self.methods(c, &mut p)?;
        Ok(p)
    }

    /// What a class goes by outside of the card: one of the card's own by all that it is built on.
    fn outside(&self, class: String) -> String {
        match self.roots(&class) {
            [] => class,
            all => all.join(ALSO),
        }
    }
    /// What is known of a class of the card's own: what it goes by, and the kinds of its constants.
    fn kinds_of(&self, c: &ClassDecl) -> Vec<(String, String)> {
        let mut out = vec![(format!("@{}", c.name), self.outside(c.name.to_string()))];
        let mut fixed = c.fields.iter().filter(|f| f.mods & m::STATIC != 0).peekable();
        if fixed.peek().is_some() {
            let sc = self.scope(c);
            out.extend(fixed.map(|f| {
                (format!("{}.{}", c.name, f.name), self.outside(sc.ty(&f.ty)))
            }));
        }
        out
    }
    /// What kinds of things there are before anything is made.
    fn forget(&mut self) {
        if self.always.is_none() {
            self.always = Some(self.classes.values().flat_map(|c| self.kinds_of(c)).collect());
        }
        self.kinds = self.always.clone().unwrap();
        let me = self.classes[&self.me].clone();
        let sc = self.scope(&me);
        self.kinds.extend(me.fields.iter().filter_map(|f| Some((sc.fields.get(&f.name)?.clone(), sc.ty(&f.ty)))));
    }
    fn thing(&mut self, made: X) -> usize {
        self.things.push(Thing { made, of: None, mods: vec![], subs: vec![], placed: false });
        self.things.len() - 1
    }
    /// What a name stands for from now on. What is made elsewhere can have something done to it here, or be part
    /// of two things, just as what is made here.
    fn stands(&mut self, x: X, ty: String) -> X {
        fn elsewhere(x: &X) -> bool {
            matches!(x, X::Call(..) | X::Array(..)) || x.parts().into_iter().any(elsewhere)
        }
        if !elsewhere(&x) {
            return x;
        }
        let i = self.thing(x);
        self.kinds.insert(format!("#{i}"), ty);
        X::Obj(i)
    }
    /// Whether this asks an object something: another moment could have another answer to that, and giving it can do
    /// something besides. What a constructor, or a method that is not the card's own, asks of the objects that it is
    /// given is not looked at. The comparison with XMage's card shows that, if it is for something made with the card.
    fn asks(&self, x: &X) -> bool {
        match x {
            X::Var(n) => mine(n),
            X::Obj(i) => !self.part(*i) && (self.asks(&self.things[*i].made) || self.things[*i].mods.iter().any(|m| self.asks(&m.1))),
            X::Call(_, n, _) if n.starts_with("my_") => true,
            X::Call(on, ..) | X::Get(on, _) if self.of_things(on) => true,
            x => x.parts().into_iter().any(|x| self.asks(x)),
        }
    }
    /// Whether there is an object in this that is there already, and not the one that this is done to.
    fn of_things(&self, x: &X) -> bool {
        let mut any = false;
        x.walk(&mut |x| any |= match x {
            X::Obj(_) => true,
            X::Var(n) => n != "$" && n != "itself",
            X::Get(on, _) => matches!(&**on, X::Class(c) if self.own(c).is_some()),
            _ => false,
        });
        any
    }
    /// Nothing is done by this that can be noted with a thing. It may ask for something.
    fn question(&mut self, x: X) -> R<X> {
        if self.asks(&x) {
            self.asked = self.things.len();
        }
        Ok(x)
    }
    /// Carries out a constructor on paper.
    fn exec(&mut self, body: Vec<St>, env: &mut HashMap<String, X>) -> R<()> {
        for s in body {
            self.step(s, env)?;
            // A local with an answer in it would only ask for that where it is used. Constants are made where they are.
            if env.iter().any(|(n, x)| !n.contains('.') && self.asks(x)) || self.renamed.values().any(|i| self.asks(&X::Obj(*i))) {
                return Err(CHOICE.into());
            }
        }
        Ok(())
    }
    fn step(&mut self, s: St, env: &mut HashMap<String, X>) -> R<()> {
        match s {
            St::Let(n, t, Some(x)) => {
                self.fits(&t, &x)?;
                self.kinds.insert(n.clone(), t.clone());
                let x = self.eval(x, env)?;
                let x = self.stands(x, t);
                env.insert(n, x);
            }
            St::Let(n, t, None) => drop(self.kinds.insert(n, t)),
            St::Do(X::Set(o, l, r)) if o == "=" && matches!(&*l, X::Var(_)) => {
                let X::Var(n) = *l else { unreachable!() };
                if !mine(&n) {
                    self.fits(self.kinds.get(&n).map_or("", |k| k), &r)?;
                }
                let r = self.eval(*r, env)?;
                if mine(&n) {
                    let at = if self.waits(&n, &r) { STAYS } else { 0 };
                    self.things[0].mods.push((at, X::Set(o, Box::new(X::Var(n)), Box::new(r))));
                } else {
                    let r = self.stands(r, self.kinds.get(&n).cloned().unwrap_or_default());
                    env.insert(n, r);
                }
            }
            // It makes something and then nothing of it.
            St::Do(X::Call(on, ..)) if *on == X::Class("Predicates".into()) => {}
            // Something with a field of its own that is more than one step.
            St::Do(x) if !matches!(x, X::Set(..)) && {
                let mut own = false;
                x.walk(&mut |x| own |= matches!(x, X::Ref(on, _) if matches!(&**on, X::Var(n) if mine(n))));
                own
            } =>
            {
                return Err(CHOICE.into())
            }
            St::Do(x) => {
                let said = super::java::brief(&x);
                self.alone = true;
                let x = self.eval(x, env);
                self.alone = false;
                if !matches!(x?, X::Obj(_)) {
                    return Err(format!("no word for {said}"));
                }
            }
            _ => return Err(CHOICE.into()),
        }
        Ok(())
    }
    /// What an expression comes to. Whatever is made gets a number, so that what is done to it later finds it.
    fn eval(&mut self, x: X, env: &mut HashMap<String, X>) -> R<X> {
        match x {
            X::Var(n) => Ok(env.get(&n).cloned().or_else(|| self.renamed.get(&n).map(|i| X::Obj(*i))).unwrap_or(X::Var(n))),
            X::Get(on, n) => {
                if let Some(x) = self.constant(&on, &n)? {
                    return Ok(x);
                }
                let alone = std::mem::take(&mut self.alone);
                let n = self.field(&on, n)?;
                let on = self.place(*on, env)?;
                self.alone = alone;
                self.done(X::Get(Box::new(on), n), self.asked)
            }
            X::Call(on, n, v) => {
                let (alone, before) = (std::mem::take(&mut self.alone), self.asked);
                let (on, n) = (self.whose(on.clone(), &n, v.len())?, self.method(&on, n, v.len())?);
                let on = self.place(*on, env)?;
                let v: Vec<X> = v.into_iter().map(|a| self.eval(a, env)).collect::<R<_>>()?;
                self.alone = alone;
                // Something else from then on, whatever is done to either of them.
                if n == "copy" && v.is_empty() && !matches!(on, X::Class(_) | X::Obj(0)) {
                    self.asked = self.things.len();
                    let kind = self.kind(&on);
                    let i = self.thing(X::Call(Box::new(on), n, v));
                    kind.map(|k| self.kinds.insert(format!("#{i}"), k));
                    return Ok(X::Obj(i));
                }
                self.done(X::Call(Box::new(on), n, v), before)
            }
            X::Set(o, l, r) => {
                let X::Get(on, n) = *l else { return Err("something is set that is no field".into()) };
                let (alone, before) = (std::mem::take(&mut self.alone), self.asked);
                let n = self.field(&on, n)?;
                let on = self.place(*on, env)?;
                let r = self.eval(*r, env)?;
                self.alone = alone;
                self.done(X::Set(o, Box::new(X::Get(Box::new(on), n)), Box::new(r)), before)
            }
            X::New(c, v) => {
                let v = v.into_iter().map(|a| self.eval(a, env)).collect::<R<_>>()?;
                let v = self.whole(&c, v, false)?;
                let i = self.thing(X::New(c.clone(), v));
                // One of the card's own is the kind of thing that it is built on.
                self.kinds.insert(format!("#{i}"), self.outside(c));
                Ok(X::Obj(i))
            }
            X::Fn(..) | X::Ref(..) => {
                let mut holds = false;
                x.walk(&mut |x| holds |= matches!(x, X::Var(n) if env.contains_key(n)));
                if holds {
                    return Err("a function that holds something made before it".into());
                }
                self.settle(x)
            }
            X::With(..) | X::Obj(_) => Ok(x),
            // It is another number from then on.
            X::Step(..) => Err(CHOICE.into()),
            x => {
                let n = self.things.len();
                // What a constructor is given becomes a thing once something is done to it.
                let done = |m: &Maker| m.things[..n].iter().map(|t| t.mods.len()).sum::<usize>() + m.renamed.len();
                let (was, either) = (done(self), matches!(&x, X::If(..)) || matches!(&x, X::Bin(o, ..) if o == "&&" || o == "||"));
                let x = x.each(&mut |x| self.eval(x, env))?;
                // What only one of two does to something is not always done.
                if either && done(self) != was { Err(CHOICE.into()) } else { Ok(x) }
            }
        }
    }
    /// What is made once is written wherever it is used.
    fn fits(&self, ty: &str, x: &X) -> R<()> {
        match self.lib.stays(ty, x, &self.kinds, false) {
            true => Ok(()),
            false => Err(format!("what is given as {ty} can be another kind of number")),
        }
    }
    /// What something is done to. The class itself is a thing here, and not when it is given to something.
    fn place(&mut self, on: X, env: &mut HashMap<String, X>) -> R<X> {
        match on {
            X::Var(n) if n == "this" => Ok(X::Obj(0)),
            on => self.eval(on, env),
        }
    }
    /// The name of a method: if it is the card's own, its own name for it.
    fn method(&self, on: &X, name: String, n: usize) -> R<String> {
        if name.starts_with("my_") {
            return Ok(name);
        }
        if self.methods.iter().any(|m| m.name == name && m.n == n) {
            match self.kind(on) {
                Some(c) if self.methods.iter().any(|m| m.class == c && m.name == name && m.n == n) => return Ok(my(&name)),
                None if self.lib.known_anywhere(&name, n) => return Err(format!("whose {name} is meant?")),
                None => return Ok(my(&name)),
                _ => {}
            }
        }
        // One that the rules call is not the card's own, and neither is one that the engine would take for one of theirs.
        // What a class is inside of has methods too, that need no saying whose they are.
        match *on != X::var("this") || JAVAS_METHODS.contains(&name.as_str()) || self.own(&self.me).is_some_and(|c| self.holds_method(c, intern(&name))) {
            true => Ok(name),
            false => Err(format!("whose {name} is meant?")),
        }
    }
    /// What a method is called on. One that a class has for itself is said of that, and not of `this`, which might not
    /// be there yet.
    fn whose(&self, on: Box<X>, method: &str, n: usize) -> R<Box<X>> {
        let c = self.own(&self.me).filter(|_| *on == X::var("this"));
        let all = c.map_or(vec![], |c| self.methods_of(c, intern(method), Some(n)));
        match all.iter().filter(|m| m.1).count() {
            0 => Ok(on),
            fixed if fixed == all.len() => Ok(Box::new(X::Class(all[0].0.clone()))),
            _ => Err(format!("which {method} is meant?")),
        }
    }
    /// The same for a field.
    fn field(&self, on: &X, name: String) -> R<String> {
        // One that has none by that name is inside of one that does.
        if *on == X::var("this") && !mine(&name) && !self.roots(&self.me).iter().any(|r| self.lib.holds(r, &name)) {
            return Err(format!("whose {name} is meant?"));
        }
        if matches!(on, X::Class(_)) || mine(&name) {
            return Ok(name);
        }
        // Java lets one thing of a class stand for the class.
        let fixed = |c: &Arc<ClassDecl>| c.fields.iter().any(|f| f.name.str() == name && f.mods & m::STATIC != 0);
        let kind = self.kind(on);
        if kind.as_ref().map_or(self.classes.values().any(fixed), |c| self.own(c).is_some_and(fixed)) {
            return Err(format!("{name} is of a class, and is asked of one of its things"));
        }
        let of = |c: &Arc<ClassDecl>| own_fields(c).find(|f| f.0.str() == name).map(|f| f.1);
        match kind {
            Some(c) => Ok(self.own(&c).and_then(of).unwrap_or(name)),
            None => {
                let all: HashSet<String> = self.classes.values().filter_map(of).collect();
                match all.len() {
                    0 => Ok(name),
                    1 => Ok(all.into_iter().next().unwrap()),
                    _ => Err(format!("whose {name} is meant?")),
                }
            }
        }
    }
    /// What class something is of, if that can be told.
    fn kind(&self, x: &X) -> Option<String> {
        match x {
            X::Var(n) if n == "this" => Some(self.me.clone()),
            X::Obj(i) if self.things.get(*i).is_some_and(|t| t.made == X::var("this") || matches!(t.made, X::New(..))) => self.kind(&self.things[*i].made),
            X::Class(c) | X::New(c, _) | X::As(c, _) => Some(c.clone()),
            // A constant of the card's own, which is either the only one of its kind or a field.
            X::Get(on, n) if matches!(&**on, X::Class(c) if self.own(c).is_some()) => {
                let X::Class(c) = &**on else { unreachable!() };
                let c = self.own(c)?;
                match c.fields.iter().find(|f| f.name.str() == n) {
                    Some(f) => Some(self.scope(c).ty(&f.ty)),
                    None => c.consts.iter().any(|e| e.name.str() == n).then(|| c.name.to_string()),
                }
            }
            x => self.lib.type_of(x, &self.kinds),
        }
    }
    /// Whether a method gives back what it is called on, and nothing else. That is for the method to say, and not for
    /// the words.
    fn itself(&self, on: &X, method: &str, n: usize) -> bool {
        let kind = self.kind(on);
        let class = kind.as_ref().and_then(|k| self.own(k));
        let known = kind.clone().map(|c| self.outside(c));
        // One of the card's own can have another way to do that, if this can be one of those.
        let can = |c: &&Arc<ClassDecl>| match class {
            Some(class) => class.name == c.name,
            None => known.as_ref().is_none_or(|known| self.lib.is(&self.outside(c.name.to_string()), known) != Some(false)),
        };
        let own: Vec<_> = self.classes.values().filter(can).collect();
        // How many things each takes, and whether another one called so hands on to it.
        let (mut calls, mut i, mut is) = (vec![(n, false)], 0, false);
        while let Some((n, on)) = calls.get(i).copied() {
            let its = own.iter().flat_map(|c| &c.methods).filter(|m| m.name.str() == method && takes_as_many(m, n)).flat_map(Ends::of);
            let all = self.lib.ends(known.as_deref(), method, n, on);
            // What only a card has is none that is done to something while it is made.
            is |= all.contains(&Ends::Itself);
            for end in its.chain(all.iter().cloned()) {
                match end {
                    Ends::Other => return false,
                    Ends::Same(n) if !calls.contains(&(n, true)) => calls.push((n, true)),
                    _ => {}
                }
            }
            i += 1;
        }
        is
    }
    /// Does this as if in that class. Nothing is there yet of what is being made here.
    fn as_in<T>(&mut self, class: &ClassDecl, f: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        let (me, kinds) = (std::mem::replace(&mut self.me, class.name.to_string()), std::mem::take(&mut self.kinds));
        self.forget();
        let x = f(self);
        (self.me, self.kinds) = (me, kinds);
        x
    }
    /// What a class of the card's own is given in the end: the constructor that does more than hand on to another.
    fn handed(&mut self, class: &str, mut v: Vec<X>) -> R<Vec<X>> {
        let Some(c) = self.own(class).cloned() else { return Ok(v) };
        for _ in 0..8 {
            let can = c.methods.iter().filter(|m| m.name.str() == "<init>" && m.params.len() == v.len() && !m.varargs && !self.copies_its_own(&c, m));
            let can: Vec<&Method_> = can.collect();
            let given = match can.as_slice() {
                [m] => handed(m).map(|g| (*m, g)),
                many if many.iter().any(|m| handed(m).is_some()) => return Err(format!("which constructor of {class} is meant?")),
                _ => None,
            };
            let Some((m, given)) = given else { break };
            let mut sc = self.scope(&c);
            m.params.iter().zip(&v).try_for_each(|(p, x)| self.fits(&sc.ty(&p.1), x))?;
            m.params.iter().for_each(|p| sc.bind(p.0, &format!("?{}", p.0)));
            let given = self.as_in(&c, |m| given.iter().map(|g| m.read(&mut sc, |sc| read::expr(g, sc)).and_then(|x| m.settle(x))).collect::<R<Vec<_>>>())?;
            let simple = |x: &X| matches!(x, X::Null | X::Bool(_) | X::Int(_) | X::Str(_) | X::Var(_) | X::Obj(_) | X::Get(..));
            v = handed_on(m, &given, &v, &simple).ok_or("a constructor that does more than hand on what it is given")?;
        }
        Ok(v)
    }
    /// What one of XMage's classes is given in the end, by a card or by what is built on it. What could be there for a
    /// copy to be made of it stays as it is.
    fn library(&self, class: &str, v: Vec<X>, built_on: bool) -> Vec<X> {
        let same = |x: &X| self.kind(x).is_none_or(|k| self.lib.is(&self.outside(k), class) != Some(false));
        match matches!(&v[..], [x] if same(x)) && self.lib.can_copy(class, built_on) {
            true => v,
            false => self.lib.whole(class, v, &self.kinds),
        }
    }
    /// `v` has been looked at already, and a local in it is no longer what it was called then.
    fn whole(&mut self, class: &str, v: Vec<X>, built_on: bool) -> R<Vec<X>> {
        let v = self.handed(class, v)?;
        if self.own(class).is_some() {
            return Ok(v);
        }
        let v = self.library(class, v, built_on);
        // It can bring along things of its own.
        v.into_iter().map(|a| self.eval(a, &mut HashMap::new())).collect()
    }
    /// If this does something to a thing, that is noted with it, and the thing is what comes of it. Otherwise it may
    /// be a question. `before` is what `asked` was when nothing of this had been looked at.
    fn done(&mut self, x: X, before: usize) -> R<X> {
        fn root(x: &X) -> Option<&X> {
            match x {
                X::Get(on, _) | X::Call(on, ..) | X::As(_, on) => match &**on {
                    X::Obj(_) => Some(on),
                    X::Class(_) => None,
                    on => root(on).or(Some(on)),
                },
                X::Set(_, l, _) => root(l),
                _ => None,
            }
        }
        fn put(x: X, at: &X) -> X {
            if x == *at {
                return X::var("$");
            }
            match x {
                X::Get(on, n) => X::Get(Box::new(put(*on, at)), n),
                X::Call(on, n, v) if matches!(*on, X::Class(_)) => X::Call(on, n, v.into_iter().map(|a| if a == *at { X::var("$") } else { a }).collect()),
                X::Call(on, n, v) => X::Call(Box::new(put(*on, at)), n, v),
                X::Set(o, l, r) => X::Set(o, Box::new(put(*l, at)), r),
                X::As(t, on) => X::As(t, Box::new(put(*on, at))),
                x => x,
            }
        }
        let at = match &x {
            // Something that a class does to one of the things that it is given.
            X::Call(c, _, v) if self.alone && matches!(**c, X::Class(_)) => v.iter().find(|a| matches!(a, X::Obj(_)) || **a == X::var("this")),
            x => root(x),
        };
        let Some(at) = at.cloned() else { return self.question(x) };
        if self.alone && matches!(&at, X::Var(n) if mine(n)) {
            self.things[0].mods.push((STAYS, x));
            return Ok(X::Obj(0));
        }
        let said = put(x.clone(), &at);
        // A word can have some of the things in it, if nothing was done to them.
        let row = match self.w.done_to(&said) {
            None => self.w.done_to(&self.plain(said.clone())?),
            row => row,
        };
        // Where what it gives is used, that has to be the thing itself.
        let does = self.alone || matches!(&x, X::Call(on, n, v) if **on == at && self.itself(on, n, v.len()));
        let sort = match row.map(|r| r.sort) {
            Some(Sort::Mod(_)) | None if !does => return self.question(x),
            Some(s) => s,
            // One without a word is found missing when it is said.
            None => Sort::Mod(STAYS),
        };
        if self.alone && !matches!(at, X::Obj(_) | X::Var(_)) {
            return Err(format!("something is done to what nothing holds: {}", super::java::brief(&x)));
        }
        let i = match at {
            X::Obj(i) => i,
            X::Var(n) if n == "this" => 0,
            X::Var(n) if before == 0 => {
                let kind = self.kind(&X::Var(n.clone()));
                let i = self.thing(X::Var(n.clone()));
                kind.map(|k| self.kinds.insert(format!("#{i}"), k));
                self.renamed.insert(n, i);
                i
            }
            // Something was asked by then, or it is a constant or what a method gives, which others can have too.
            _ => return Err(CHOICE.into()),
        };
        match sort {
            Sort::Sub(n) => {
                if let Some((_, k)) = self.things[i].subs.iter().find(|s| s.0 == said) {
                    return Ok(X::Obj(*k));
                }
                let k = self.thing(said.clone());
                self.things[k].of = Some(i);
                self.things[i].subs.push((said, k));
                self.things[i].mods.push((n, X::Obj(k)));
                Ok(X::Obj(k))
            }
            Sort::Mod(n) => {
                let top = self.top(i);
                if top > 0 && top < before {
                    return Err(CHOICE.into());
                }
                let (said, n) = if self.holds(&said, i) { (itself_in(said, i)?, STAYS) } else { (said, n) };
                if self.holds(&said, i) {
                    return Err(CHOICE.into());
                }
                let asks = self.asks(&said);
                // What is done to a thing is done in order, so that it can be asked something for that.
                self.asked = if asks { self.things.len() } else { before };
                // What is given the class itself can do anything to it, or look at what is there by then. So can a
                // method of the card's own that is asked for something.
                let (i, n) = if asks || self.of_this(&said) { (self.fence(i), STAYS) } else { (i, n) };
                self.inside(&said).into_iter().for_each(|k| self.things[k].placed = true);
                // It knows the class, and the class knows it: whatever is done to it can be done to the class too.
                let known = i > 0 && self.things[i].placed && matches!(&self.things[i].made, X::New(_, v) if v.contains(&X::var("this")));
                match known {
                    true => self.things[0].mods.push((STAYS, x)),
                    false => self.things[i].mods.push((n, said)),
                }
                Ok(X::Obj(i))
            }
            _ => Ok(x),
        }
    }
    /// What a thing is a part of, or itself.
    fn top(&self, i: usize) -> usize {
        self.things[i].of.map_or(i, |o| self.top(o))
    }
    /// Whether a thing is the class itself, or a part of it.
    fn part(&self, i: usize) -> bool {
        self.top(i) == 0
    }
    /// Whether this is anywhere in it, or in the things that are in it.
    fn has(&self, x: &X, is: &dyn Fn(&X) -> bool) -> bool {
        let mut found = false;
        x.walk(&mut |x| found |= is(x));
        found || self.inside(x).into_iter().any(|k| self.has(&self.things[k].made, is) || self.things[k].mods.iter().any(|m| self.has(&m.1, is)))
    }
    /// Whether there is anything in it that was given the class itself.
    fn of_this(&self, x: &X) -> bool {
        self.has(x, &|x| matches!(x, X::Obj(0)) || *x == X::var("this"))
    }
    /// Whether it matters when a field of the class's own gets this: it looks at what is there by then, or
    /// something before it has its place, and may look at the field.
    fn waits(&self, field: &str, x: &X) -> bool {
        let its = |x: &X| matches!(x, X::Var(n) if n == field);
        self.things[0].mods.iter().any(|m| m.0 == STAYS) || self.of_this(x) || self.things.iter().any(|t| self.has(&t.made, &its) || t.mods.iter().any(|m| self.has(&m.1, &its)))
    }
    /// The thing to which something is done that nothing changes places with. If it is a part of the class, and
    /// anything was done to another part since this one was begun, it is spoken of once more, and so are the others
    /// after that.
    fn fence(&mut self, i: usize) -> usize {
        let last = |m: &Maker, i: usize| {
            let mut at = i;
            while let Some(o) = m.things[at].of {
                if m.things[o].mods.last().map(|m| &m.1) != Some(&X::Obj(at)) {
                    return false;
                }
                at = o;
            }
            true
        };
        let i = if last(self, i) { i } else { self.again(i) };
        let mut path = vec![i];
        while let Some(o) = self.things[path[path.len() - 1]].of {
            let at = X::Obj(path[path.len() - 1]);
            self.things[o].mods.iter_mut().filter(|m| m.1 == at).for_each(|m| m.0 = STAYS);
            path.push(o);
        }
        for k in (0..self.things.len()).filter(|k| self.part(*k)).collect::<Vec<_>>() {
            self.things[k].subs.retain(|s| path.contains(&s.1));
        }
        i
    }
    fn again(&mut self, i: usize) -> usize {
        let Some(o) = self.things[i].of else { return i };
        let o = self.again(o);
        let said = self.things[i].made.clone();
        let k = self.thing(said.clone());
        self.things[k].of = Some(o);
        self.things[o].subs.retain(|s| s.0 != said);
        self.things[o].subs.push((said, k));
        self.things[o].mods.push((STAYS, X::Obj(k)));
        k
    }
    /// Whether a thing is anywhere in this.
    fn holds(&self, x: &X, i: usize) -> bool {
        // The class itself is always there, and so are its parts.
        i > 0 && self.inside(x).into_iter().any(|k| k == i || self.holds(&self.things[k].made, i) || self.things[k].mods.iter().any(|m| self.holds(&m.1, i)))
    }
    /// The things in something, but for the class itself and its parts, which are only spoken of there.
    fn inside(&self, x: &X) -> Vec<usize> {
        let mut out = vec![];
        x.walk(&mut |x| if let X::Obj(k) = x { out.push(*k) });
        out.retain(|k| *k > 0 && self.things[*k].of != Some(0));
        out
    }
    /// With things to which nothing was done written out.
    fn plain(&self, x: X) -> R<X> {
        match x {
            X::Obj(i) if i > 0 && self.things[i].mods.is_empty() && self.things[i].of.is_none() => self.plain(self.things[i].made.clone()),
            x => x.each(&mut |x| self.plain(x)),
        }
    }
    /// How often each thing is in this, and the things in an order in which each comes after what is in it.
    fn count(&self, x: &X, times: &mut HashMap<usize, usize>, order: &mut Vec<usize>) {
        for i in if let X::Obj(i) = x { vec![*i] } else { self.inside(x) } {
            let n = times.entry(i).or_default();
            *n += 1;
            if *n == 1 {
                self.count(&self.things[i].made, times, order);
                self.sorted(i).iter().for_each(|x| self.count(x, times, order));
                order.push(i);
            }
        }
    }
    /// Writes out what the constructor came to.
    fn finish(&mut self, this: usize, make: X, p: &mut Part) -> R<()> {
        let mut times: HashMap<usize, usize> = HashMap::new();
        let mut order = vec![];
        self.count(&make, &mut times, &mut order);
        self.sorted(this).iter().for_each(|x| self.count(x, &mut times, &mut order));
        if self.things.iter().enumerate().any(|(i, t)| i > 0 && matches!(t.made, X::Var(_)) && !times.contains_key(&i)) {
            return Err("something is done to what it is given, and then nothing with it".into());
        }
        let mut shared: HashMap<usize, String> = HashMap::new();
        for i in order.into_iter().filter(|i| times[i] > 1) {
            let n = letter(p.params.len() + shared.len());
            // These come before everything else that is done to the class.
            if self.asks(&X::Obj(i)) {
                return Err("something for several places that asks for something".into());
            }
            p.lets.push((n.clone(), self.shown(X::Obj(i), &shared, true)?));
            shared.insert(i, n);
        }
        p.make = self.shown(make, &shared, false)?;
        p.mods = self.mods(this, &shared, true)?;
        Ok(())
    }
    /// What is done to a thing, in the order in which it is written: fields first, and then by number, but
    /// nothing changes places with what has to stay where it is.
    fn sorted(&self, i: usize) -> Vec<X> {
        let (first, rest): (Vec<_>, Vec<_>) = self.things[i].mods.iter().partition(|m| m.0 == 0);
        let mut runs: Vec<_> = rest.split_inclusive(|m| m.0 == STAYS).map(|r| r.to_vec()).collect();
        // The one that stays is the last of its run, and has the highest number.
        runs.iter_mut().for_each(|r| r.sort_by_key(|m| m.0));
        first.into_iter().chain(runs.into_iter().flatten()).map(|m| m.1.clone()).collect()
    }
    fn mods(&self, i: usize, shared: &HashMap<usize, String>, there: bool) -> R<Vec<X>> {
        let one = |m| if let X::Obj(k) = m { self.whole_thing(k, shared, there) } else { self.shown(m, shared, there) };
        self.sorted(i).into_iter().map(one).collect()
    }
    fn whole_thing(&self, i: usize, shared: &HashMap<usize, String>, there: bool) -> R<X> {
        let made = self.shown(self.things[i].made.clone(), shared, there)?;
        let mods = self.mods(i, shared, there)?;
        Ok(if mods.is_empty() { made } else { X::With(Box::new(made), mods) })
    }
    /// An expression with the things in it written out; `there` if the class itself is there by then.
    fn shown(&self, x: X, shared: &HashMap<usize, String>, there: bool) -> R<X> {
        match x {
            X::Obj(0) if there => Ok(X::var("this")),
            X::Obj(0) => Err("the class itself, before it is there".into()),
            X::Obj(i) => match (shared.get(&i), self.things[i].of) {
                (Some(n), _) => Ok(X::Var(n.clone())),
                (None, None) => self.whole_thing(i, shared, there),
                (None, Some(0)) if there => {
                    fn of_this(x: X) -> R<X> {
                        if x == X::var("$") { Ok(X::var("this")) } else { x.each(&mut of_this) }
                    }
                    self.shown(of_this(self.things[i].made.clone())?, shared, there)
                }
                _ => Err("a part of something, without the rest of it".into()),
            },
            x => x.each(&mut |x| self.shown(x, shared, there)),
        }
    }
    /// A constant of one of the card's own classes: by its name if something is made for it, or else as what it is.
    fn constant(&mut self, on: &X, n: &str) -> R<Option<X>> {
        let X::Class(c) = on else { return Ok(None) };
        let Some(decl) = self.classes.get(c).cloned() else { return Ok(None) };
        if decl.consts.iter().any(|e| e.name.str() == n) {
            return Ok(Some(X::Class(c.clone())));
        }
        if !self.consts.contains_key(c) {
            // One that needs itself is found missing.
            self.consts.insert(c.clone(), HashMap::new());
            let (things, renamed) = (std::mem::take(&mut self.things), std::mem::take(&mut self.renamed));
            let asked = std::mem::take(&mut self.asked);
            let all = self.as_in(&decl, |m| m.constants(&decl));
            self.asked = asked;
            (self.things, self.renamed) = (things, renamed);
            // Without them it is asked for them again, and says why there are none.
            self.consts.remove(c);
            self.consts.insert(c.clone(), all?);
        }
        let x = self.consts[c].get(n).cloned().ok_or_else(|| no_value(n))?;
        Ok(Some(if is_made(&x) { X::Get(Box::new(on.clone()), n.into()) } else { x }))
    }
    /// What the constants of a class are.
    fn constants(&mut self, c: &ClassDecl) -> R<HashMap<String, X>> {
        self.thing(X::var("this"));
        let mut sc = self.scope(c);
        // While they are made they go by their names, with the class in front, as no local does.
        let long = |n: &str| format!("{}.{n}", c.name);
        for f in c.fields.iter().filter(|f| f.mods & m::STATIC != 0) {
            sc.consts.remove(&f.name);
            sc.bind(f.name, &long(f.name.str()));
        }
        let mut env = HashMap::new();
        for i in &c.inits {
            match i {
                Init::Field { idx, value } if c.fields[*idx].mods & m::STATIC != 0 => {
                    let x = self.read(&mut sc, |sc| read::expr(value, sc))?;
                    let f = &c.fields[*idx];
                    let ty = sc.ty(&f.ty);
                    self.fits(&ty, &x)?;
                    let x = self.eval(x, &mut env)?;
                    let x = self.stands(x, ty);
                    env.insert(long(f.name.str()), x);
                }
                Init::Block { is_static: true, body } => {
                    let b = self.read(&mut sc, |sc| read::stmts(body, sc))?;
                    self.exec(b, &mut env)?;
                }
                _ => {}
            }
        }
        let fixed: Vec<&str> = c.fields.iter().filter(|f| f.mods & m::STATIC != 0).map(|f| f.name.str()).collect();
        // Each goes by its name in the others too.
        let (mut names, mut times, mut order) = (HashMap::new(), HashMap::new(), vec![]);
        for n in fixed.iter().map(|n| long(n)) {
            let Some(x) = env.get(&n) else { continue };
            self.count(x, &mut times, &mut order);
            if let X::Obj(i) = x {
                names.entry(*i).or_insert(n);
            }
        }
        if order.iter().any(|i| times[i] > 1 && !names.contains_key(i)) {
            return Err("something that several constants have, and that is none itself".into());
        }
        fn named(x: X) -> R<X> {
            match x {
                X::Var(n) => Ok(match n.split_once('.') {
                    Some((class, n)) => X::Get(Box::new(X::Class(class.into())), n.into()),
                    None => X::Var(n),
                }),
                X::Set(_, of, _) | X::Step(_, _, of) if matches!(&*of, X::Var(n) if n.contains('.')) => Err(read::SETS.into()),
                x => x.each(&mut named),
            }
        }
        let mut all = HashMap::new();
        for n in fixed {
            let x = match env.remove(&long(n)) {
                Some(X::Obj(i)) if names.get(&i) == Some(&long(n)) => self.whole_thing(i, &names, false)?,
                Some(x) => self.shown(x, &names, false)?,
                None => continue,
            };
            all.insert(n.to_string(), named(x)?);
        }
        Ok(all)
    }
    /// The same for what is not carried out, but only read: a method.
    fn settle(&mut self, x: X) -> R<X> {
        let x = match x {
            X::Get(on, n) => {
                if let Some(x) = self.constant(&on, &n)? {
                    return Ok(x);
                }
                let n = self.field(&on, n)?;
                X::Get(on, n)
            }
            X::Call(on, n, v) => {
                X::Call(self.whose(on.clone(), &n, v.len())?, self.method(&on, n, v.len())?, v)
            }
            X::Ref(on, name) => {
                // One of its own is called, since only a call says how many things it takes.
                let whose = match self.kind(&on) {
                    None if self.methods.iter().any(|m| m.name == name) => return Err(format!("whose {name} is meant?")),
                    whose => self.own(&whose.unwrap_or_default()),
                };
                match whose.and_then(|c| Some((c, self.methods.iter().find(|m| m.class == c.name.str() && m.name == name)?))) {
                    // Java goes by what it is given to, and that is not known here.
                    Some((c, _)) if c.methods.iter().filter(|m| m.name.str() == name).count() > 1 || self.roots(c.name.str()).iter().any(|r| self.lib.has(r, &name)) => {
                        return Err(format!("which {name} is meant?"));
                    }
                    Some((_, m)) => {
                        let class = matches!(&*on, X::Class(_));
                        let all: Vec<String> = (0..m.n + (class && !m.fixed) as usize).map(|i| format!("x{}", i + 1)).collect();
                        let mut args = all.iter().map(|n| X::Var(n.clone()));
                        let on = if class && !m.fixed { Box::new(args.next().unwrap()) } else { on };
                        X::Fn(all.clone(), vec![St::Give(Some(X::Call(on, my(&name), args.collect())))])
                    }
                    None => X::Ref(on, name),
                }
            }
            // What is called the same outside of a function is something else.
            X::Fn(p, b) => {
                let kinds = self.kinds.clone();
                p.iter().for_each(|n| drop(self.kinds.remove(n)));
                locals(&b, &mut self.kinds);
                let x = X::Fn(p, b).each(&mut |x| self.settle(x));
                self.kinds = kinds;
                return x;
            }
            x => x,
        };
        match x.each(&mut |x| self.settle(x))? {
            X::New(c, v) => {
                let v = match self.own(&c).is_some() {
                    true => self.handed(&c, v)?,
                    false => self.library(&c, v, false),
                };
                Ok(X::New(c, v))
            }
            x => Ok(x),
        }
    }

    /// If a copy is what one would think, nothing has to be said about it.
    fn copies(&mut self, c: &ClassDecl, base: &str, blocks: Vec<St>, p: &mut Part) -> R<()> {
        let asked = self.lib.copies(base, &p.also);
        let Some(copy) = c.methods.iter().find(|m| m.name.str() == "copy" && m.params.is_empty()) else {
            if asked {
                p.copy = Copy::None;
            }
            return Ok(());
        };
        // Whoever makes the Java of a class has no other sign that it needs one.
        if !asked {
            return Err("a copy that nothing it is built on asks for".into());
        }
        let copy = self.body(c, copy, Some(&[]))?;
        if p.single {
            // The one that there is gives itself, if it does not say otherwise.
            if ![X::var("this"), X::Class(c.name.to_string())].map(|x| [St::Give(Some(x))]).iter().any(|one| copy == one) {
                p.copy = Copy::Own(copy);
            }
            return Ok(());
        }
        let anew = |v: Vec<X>| [St::Give(Some(X::New(c.name.to_string(), v)))];
        let Some(from) = c.methods.iter().find(|m| m.name.str() == "<init>" && self.copies_its_own(c, m)) else {
            p.copy = Copy::Own(copy);
            return Ok(());
        };
        if copy != anew(vec![X::var("this")]) {
            return Err("a copy made in a way of its own".into());
        }
        let old = || Box::new(X::var("old"));
        let mut body = self.body(c, from, Some(&["old".to_string()]))?;
        if c.ext.is_some() {
            if body.first() != Some(&St::Do(X::Call(Box::new(X::var("this")), "super".into(), vec![X::var("old")]))) {
                return Err("a copy that begins in a way of its own".into());
            }
            body.remove(0);
        }
        // Every field is the same as the old one's, or a copy of it.
        let mut left: Vec<&mut Field> = p.fields.iter_mut().collect();
        for s in &body {
            let St::Do(X::Set(o, l, r)) = s else { break };
            let Some(f) = left.iter().position(|f| **l == X::Var(f.name.clone())).filter(|_| o == "=") else { break };
            let was = X::Get(old(), left[f].name.clone());
            let copied = X::Call(Box::new(was.clone()), "copy".into(), vec![]);
            let is = |x: &X| *x == copied;
            let null = X::Bin("==".into(), Box::new(was.clone()), Box::new(X::Null));
            let some = X::Bin("!=".into(), Box::new(was.clone()), Box::new(X::Null));
            left[f].copied = match &**r {
                r if *r == was => false,
                r if is(r) => true,
                X::If(c, y, n) if (**c == null && **y == X::Null && is(n)) || (**c == some && is(y) && **n == X::Null) => true,
                _ => break,
            };
            left.remove(f);
        }
        if !left.is_empty() || body.len() != p.fields.len() || !blocks.is_empty() {
            p.fields.iter_mut().for_each(|f| f.copied = false);
            // The constructor that copies begins with these like any other.
            let mut all = self.settled(blocks)?;
            all.extend(body);
            p.copy = Copy::From(all);
        }
        Ok(())
    }
    fn methods(&mut self, c: &ClassDecl, p: &mut Part) -> R<()> {
        let mut found: Vec<((usize, String), Method)> = vec![];
        let sc = self.scope(c);
        for k in c.methods.iter().filter(|m| m.name.str() != "<init>") {
            if k.name.str() == "copy" && k.params.is_empty() {
                continue;
            }
            let mut types: Vec<String> = k.params.iter().map(|x| sc.ty(&x.1)).collect();
            if k.varargs {
                let all = types.last_mut().unwrap();
                *all = all.replacen("[]", "...", 1);
            }
            let (ret, fixed) = (sc.ty(&k.ret), k.mods & m::STATIC != 0);
            if self.methods.iter().any(|m| m.class == c.name.str() && m.name == k.name.str() && m.n == k.params.len()) {
                if k.varargs || !k.tparams.is_empty() {
                    return Err(format!("{}, a method that takes anything", k.name));
                }
                let java = java_name(&my(k.name.str()));
                if java != k.name.str() && self.roots(c.name.str()).iter().any(|r| self.lib.knows(r, &java, k.params.len())) {
                    return Err(format!("{}, which would be taken for another method", k.name));
                }
                let names = (0..k.params.len()).map(letter);
                let own = Some((names.zip(types.iter().cloned()).collect(), ret));
                let word = my(k.name.str());
                found.push(((usize::MAX, format!("{word}({})", types.join(", "))), Method { word, own, fixed, body: self.body(c, k, None)? }));
                continue;
            }
            if fixed {
                return Err(format!("{}, which hides one of what it is built on", k.name));
            }
            if types.iter().chain([&ret]).any(|t| self.own(t.trim_end_matches("[]")).is_some()) {
                return Err(format!("{}, which the rules call with a class of the card's own", k.name));
            }
            match self.w.ons.iter().position(|o| o.java == k.name.str() && o.types == types && o.ret == ret) {
                Some(i) => {
                    let names = self.w.ons[i].params.clone();
                    let word = self.w.ons[i].word.clone();
                    found.push(((i, String::new()), Method { word, own: None, fixed, body: self.body(c, k, Some(&names))? }));
                }
                None => {
                    let said = format!("{}({})", k.name, types.join(", "));
                    if !self.w.lacks {
                        return Err(format!("no word for the method {said}"));
                    }
                    super::words::lacks(X::Is(Box::new(X::Null), format!("{ret} {said}")));
                    let names: Vec<String> = k.params.iter().map(|p| super::propose::snake(p.0.str())).collect();
                    let body = self.body(c, k, Some(&names))?;
                    found.push(((usize::MAX, String::new()), Method { word: k.name.to_string(), own: None, fixed, body }));
                }
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        p.methods = found.into_iter().map(|f| f.1).collect();
        Ok(())
    }
    /// What a method does, with these names for what it is given, or a, b, c and so on.
    fn body(&mut self, c: &ClassDecl, k: &Method_, names: Option<&[String]>) -> R<Vec<St>> {
        let mut sc = self.scope(c);
        self.forget();
        for (i, (n, t)) in k.params.iter().enumerate() {
            let to = match names {
                Some(names) => names[i].clone(),
                None => sc.local(*n),
            };
            sc.bind(*n, &to);
            self.kinds.insert(to, sc.ty(t));
        }
        let b = k.body.as_ref().ok_or("a method without a body")?.stmts()?;
        let b = self.read(&mut sc, |sc| read::stmts(&b, sc))?;
        self.settled(b)
    }
    fn settled(&mut self, b: Vec<St>) -> R<Vec<St>> {
        locals(&b, &mut self.kinds);
        each_in(b, &mut |x| self.settle(x))
    }

    /// `part1`, `part2`... for classes of the card's own.
    fn numbered(&mut self, mut p: Part, i: usize) -> R<Part> {
        if i > 0 {
            p.name = format!("part{i}");
        }
        let me = std::cell::RefCell::new(self);
        let number = |n: &str| -> Option<String> {
            let mut me = me.borrow_mut();
            let base = n.trim_end_matches("[]");
            let name = me.own(base)?.name.to_string();
            let i = me.numbers.iter().position(|x| *x == name).unwrap_or_else(|| {
                me.numbers.push(name);
                me.numbers.len() - 1
            });
            Some(n.replacen(base, &format!("part{i}"), 1))
        };
        let share = |c: &str, n: &str| -> Option<String> {
            let mut me = me.borrow_mut();
            me.classes.get(c)?.fields.iter().find(|f| f.name.str() == n && f.mods & m::STATIC != 0)?;
            let i = me.shared.iter().position(|s| s.0 == c && s.1 == n).unwrap_or_else(|| {
                me.shared.push((c.into(), n.into()));
                me.shared.len() - 1
            });
            Some(format!("shared{}", i + 1))
        };
        type Share<'a> = &'a dyn Fn(&str, &str) -> Option<String>;
        fn x_(x: X, number: &dyn Fn(&str) -> Option<String>, share: Share) -> R<X> {
            let to = |t: String| number(&t).unwrap_or(t);
            if let X::Get(on, n) = &x {
                if let Some(n) = if let X::Class(c) = &**on { share(c, n) } else { None } {
                    return Ok(X::Var(n));
                }
            }
            let x = match x {
                X::Fn(p, b) => return Ok(X::Fn(p, all_(b, number, share)?)),
                X::New(c, v) => X::New(to(c), v),
                X::Class(c) => match number(&c) {
                    Some(n) => X::Var(n),
                    None => X::Class(c),
                },
                X::Array(c, v) => X::Array(to(c), v),
                X::As(t, a) => X::As(to(t), a),
                X::Is(a, t) => X::Is(a, to(t)),
                X::Of(t) => X::Of(to(t)),
                x => x,
            };
            x.each(&mut |x| x_(x, number, share))
        }
        fn all_(b: Vec<St>, number: &dyn Fn(&str) -> Option<String>, share: Share) -> R<Vec<St>> {
            typed(each_in(b, &mut |x| x_(x, number, share))?, &|t| Ok(number(t).unwrap_or(t.into())))
        }
        let c = Card { parts: vec![p], ..Default::default() }.through(&|x| x_(x, &number, &share), &|x| x_(x, &number, &share), &|b| all_(b, &number, &share), &|t| Ok(number(t).unwrap_or(t.into())))?;
        Ok(c.parts.into_iter().next().unwrap())
    }
}
use crate::java::ast::Method as Method_;
/// The locals in these statements, with what kind of thing each is. Those in a function are for that to say.
fn locals(b: &[St], kinds: &mut BTreeMap<String, String>) {
    for s in b {
        match s {
            St::Let(n, t, _) => drop(kinds.insert(n.clone(), t.clone())),
            St::Each(n, t, _, b) => {
                kinds.insert(n.clone(), t.clone());
                locals(b, kinds);
            }
            St::If(_, y, n) => {
                locals(y, kinds);
                locals(n, kinds);
            }
            St::While(_, b) | St::Until(b, _) => locals(b, kinds),
            St::For(i, _, _, b) => {
                locals(i, kinds);
                locals(b, kinds);
            }
            St::Switch(_, arms) => arms.iter().for_each(|a| locals(&a.1, kinds)),
            _ => {}
        }
    }
}
/// What is done to a thing can speak of that thing.
fn itself_in(x: X, i: usize) -> R<X> {
    if x == X::Obj(i) { Ok(X::var("itself")) } else { x.each(&mut |x| itself_in(x, i)) }
}
/// Whether anything is made for this, so that there can be one or several of it.
fn is_made(x: &X) -> bool {
    let mut made = false;
    x.walk(&mut |x| made |= matches!(x, X::New(..) | X::With(..) | X::Call(..) | X::Array(..)));
    made
}
/// Our names for the fields of a class: `my1`, `my2` and so on.
fn own_fields(c: &ClassDecl) -> impl Iterator<Item = (Sym, String)> + '_ {
    c.fields.iter().filter(|f| f.mods & m::STATIC == 0).enumerate().map(|(i, f)| (f.name, format!("my{}", i + 1)))
}
/// The card's own name for a method of its own.
fn my(name: &str) -> String {
    format!("my_{}", super::propose::snake(name))
}
/// Methods that everything in Java has.
const JAVAS_METHODS: &[&str] = &["super", "this", "getClass", "equals", "hashCode", "toString"];
/// Those that every enum has besides, and whether the class is enough to call one.
pub const ENUMS_METHODS: &[(&str, bool)] = &[("values", true), ("valueOf", true), ("name", false), ("ordinal", false)];
