//! A whole card: its class and the ones it brings along, out of Java and as our definition.
use super::lib::{Lib, Names, ALIKE};
use super::read::{self, letter, Scope};
use super::tree::*;
use super::words::{camel, java_name, mine, typed, Sort, Words, STAYS};
use crate::java::ast::*;
use crate::java::parse::parse;
use crate::java::sym::Sym;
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

/// A card's definition from its Java. The first thing that has no word is the error.
pub fn convert(lib: &Lib, w: &Words, src: &str) -> R<Card> {
    let raw = raw(lib, w, src)?;
    let card = raw.clone().say(w)?;
    // Whatever the table says, the way back has to lead to where this came from.
    let long = |c: Card| c.through(&|x| w.long(x), &|x| w.long(x), &|b| each_in(b, &mut |x| w.long(x)), &|t| Ok(t.to_string()));
    let (raw, back) = (long(raw)?, long(card.clone().java(w)?)?);
    if back != raw {
        return Err(format!("the words mean something else than the Java: {}", differs(&raw, &back)));
    }
    Ok(card)
}
/// Where two cards that should be the same are not.
pub fn differs(a: &Card, b: &Card) -> String {
    let (a, b) = (format!("{a:?}"), format!("{b:?}"));
    let at = a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count();
    let near = |s: &str| s.chars().skip(at.saturating_sub(60)).take(180).collect::<String>();
    format!("{} | {}", near(&a), near(&b))
}

/// Everything a card needs a word for that has none, with what stands in the way besides.
pub fn lacks(lib: &Lib, w: &Words, src: &str) -> (Vec<X>, Option<String>) {
    let e = raw(lib, w, src).and_then(|c| c.say(w)).err();
    (w.lacks.as_ref().map(|l| std::mem::take(&mut *l.lock().unwrap())).unwrap_or_default(), e)
}

/// A card's Java with the names taken away and everything put where it is used.
pub fn raw(lib: &Lib, w: &Words, src: &str) -> R<Card> {
    let mut held = HashSet::new();
    loop {
        let n = held.len();
        let card = once(lib, w, src, &mut held);
        // One more turned out to be there only once. It may have been written out by then, so all is read again.
        if held.len() == n {
            return card;
        }
    }
}
fn once(lib: &Lib, w: &Words, src: &str, held: &mut HashSet<(String, String)>) -> R<Card> {
    let f = parse(src)?;
    let names = Arc::new(Names::of(&f));
    // The card itself is the one that is made from its owner and its set.
    let of_card = |k: &Method_| k.name.str() == "<init>" && k.params.len() > 1 && k.params[1].1.name.str() == "CardSetInfo";
    let first = f.classes.iter().find(|c| c.methods.iter().any(of_card)).or(f.classes.first()).ok_or("an empty file")?;
    let (mut classes, mut outer) = (HashMap::new(), HashMap::new());
    fn gather(all: &[Arc<ClassDecl>], within: Option<&str>, classes: &mut HashMap<String, Arc<ClassDecl>>, outer: &mut HashMap<String, String>) -> R<()> {
        for c in all {
            if classes.insert(c.name.to_string(), c.clone()).is_some() {
                return Err(format!("two classes called {}", c.name));
            }
            within.map(|w| outer.insert(c.name.to_string(), w.to_string()));
            gather(&c.inners, Some(c.name.str()), classes, outer)?;
        }
        Ok(())
    }
    gather(&f.classes, None, &mut classes, &mut outer)?;
    let (calls, set) = calls(src)?;
    let mut m = Maker { lib, w, names, classes, outer, methods: vec![], me: String::new(), things: vec![], renamed: Default::default(), consts: Default::default(), kinds: Default::default(), numbers: vec![], calls, set, alone: false, made: Default::default(), around: Default::default(), shared: vec![], held };
    m.methods = m.classes.values().flat_map(|c| c.methods.iter().filter(|k| m.is_own(c, k)).map(|k| Own { class: c.name.to_string(), name: k.name.to_string(), n: k.params.len(), fixed: k.mods & m::STATIC != 0 })).collect();
    if lib.lends(first.name.str()) {
        return Err("another card uses what is in the file of this one".into());
    }
    let mut card = Card::default();
    m.numbers.push(first.name.to_string());
    loop {
        let (i, n) = (card.parts.len(), card.shared.len());
        if let Some(name) = m.numbers.get(i).cloned() {
            let c = m.classes[&name].clone();
            let part = m.class(&c, i == 0).map_err(|e| if i == 0 { e } else { format!("{name}: {e}") })?;
            card.parts.push(m.numbered(part, i)?);
        } else if let Some((c, f)) = m.shared.get(n) {
            let make = m.consts[c][f].clone();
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
    Ok(card)
}

/// What is made anywhere in a file, and what is set more than once. Its words are enough for that, wherever they are.
#[allow(clippy::type_complexity)]
fn calls(src: &str) -> R<(HashSet<(String, usize)>, HashSet<String>)> {
    use crate::java::lex::{lex, T};
    let t: Vec<T> = lex(src)?.into_iter().map(|t| t.t).collect();
    let mut out = HashSet::new();
    let mut set: HashMap<String, usize> = HashMap::new();
    for i in 0..t.len() {
        if let (T::Id(n), Some(T::P(o))) = (&t[i], t.get(i + 1)) {
            if ["=", "+=", "-=", "*=", "/=", "++", "--"].contains(o) {
                *set.entry(n.to_string()).or_default() += 1;
            }
        }
        let (T::Id(new), Some(T::Id(class)), Some(T::P("("))) = (&t[i], t.get(i + 1), t.get(i + 2)) else { continue };
        if new.str() != "new" {
            continue;
        }
        let (mut open, mut n, mut any) = (0, 0, false);
        for t in &t[i + 2..] {
            match t {
                T::P("(" | "{" | "[") => open += 1,
                T::P(")" | "}" | "]") => open -= 1,
                T::P(",") if open == 1 => n += 1,
                _ => any = true,
            }
            if open == 0 {
                break;
            }
        }
        out.insert((class.to_string(), n + any as usize));
    }
    Ok((out, set.into_iter().filter(|s| s.1 > 1).map(|s| s.0).collect()))
}
const CHOICE: &str = "a choice or a loop while it is put together";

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
    /// There is a copy of it as it was.
    copied: bool,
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
    /// Classes of the card's own, in the order they are first spoken of.
    numbers: Vec<String>,
    /// Every `new Class(...)` in the file, with how much it is given.
    calls: HashSet<(String, usize)>,
    /// What is set in more than one place.
    set: HashSet<String>,
    /// What is looked at is a statement of its own, and not part of something.
    alone: bool,
    /// Classes that are made in the middle of an expression, and what is around each.
    made: Arc<Mutex<Vec<read::Made>>>,
    around: HashMap<String, HashSet<Sym>>,
    /// Constants that are one thing for all copies of the card, by class and name, in the order they are first spoken of.
    shared: Vec<(String, String)>,
    /// Those that the card's own code gets hold of, and its locals by `Class()` and name. It can do something to them, and the rules look for them in
    /// the card's classes when a word of the card changes (`vm/words.rs`). XMage's code does nothing to what it is given.
    held: &'a mut HashSet<(String, String)>,
}
impl Maker<'_> {
    /// A class of the card's own by its name, with or without what it is written inside of.
    fn own(&self, class: &str) -> Option<&Arc<ClassDecl>> {
        self.classes.get(class.rsplit('.').next()?)
    }
    /// What a class of the card's own is built on.
    fn roots(&self, class: &str) -> Vec<String> {
        self.own(class).iter().flat_map(|c| c.ext.iter().chain(&c.imps)).map(|t| self.names.class(t.name.str())).collect()
    }
    /// Whether nothing outside of the card knows a method.
    fn is_own(&self, c: &ClassDecl, k: &Method_) -> bool {
        let (name, n) = (k.name.str(), k.params.len());
        !["<init>", "copy", "toString", "equals", "hashCode"].contains(&name)
            && !self.roots(c.name.str()).iter().any(|r| self.lib.knows(r, name, n))
            && !k.marks.iter().any(|m| m.0.str() == "Override")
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
            let own: Vec<Own> = c.methods.iter().filter(|k| self.is_own(&c, k)).map(|k| Own { class: n.clone(), name: k.name.to_string(), n: k.params.len(), fixed: k.mods & m::STATIC != 0 }).collect();
            self.methods.extend(own);
        }
        x
    }
    fn scope(&self, c: &ClassDecl) -> Scope {
        let mut sc = Scope::new(self.names.clone());
        sc.made = self.made.clone();
        sc.around = self.around.get(c.name.str()).cloned().unwrap_or_default();
        // Classes that this one is inside of, and at last itself.
        let mut around = vec![];
        let mut next = self.outer.get(c.name.str());
        while let Some(o) = next {
            around.push(self.classes[o].clone());
            next = self.outer.get(o);
        }
        for c in around.iter().rev().map(|c| &**c).chain([c]) {
            let fixed = c.fields.iter().filter(|f| f.mods & m::STATIC != 0).map(|f| f.name);
            sc.consts.extend(fixed.chain(c.consts.iter().map(|e| e.name)).map(|n| (n, c.name.to_string())));
        }
        let of_each = c.fields.iter().filter(|f| f.mods & m::STATIC == 0);
        of_each.enumerate().for_each(|(i, f)| drop(sc.fields.insert(f.name, format!("my{}", i + 1))));
        self.roots(c.name.str()).iter().for_each(|r| self.lib.inside(r, &mut sc.near));
        sc.near.retain(|n, _| !self.classes.contains_key(n));
        sc
    }
    fn class(&mut self, c: &ClassDecl, is_card: bool) -> R<Part> {
        if c.kind == Kind::Interface {
            return Err("an interface of its own".into());
        }
        let mut p = Part { name: "card".into(), ..Default::default() };
        self.me = c.name.to_string();
        self.forget();
        let me = c.name.str();
        if self.roots(me).iter().any(|r| r != me && self.own(r).is_some()) {
            return Err("built on another class of the card's own".into());
        }
        let of_me = |m: &&Method_| m.params.len() == 1 && self.names.class(m.params[0].1.name.str()) == me;
        let makers: Vec<&Method_> = c.methods.iter().filter(|m| m.name.str() == "<init>" && !of_me(m)).collect();
        // One that the card never calls is not part of it.
        let makers: Vec<&Method_> = match makers.len() {
            0 | 1 => makers,
            _ => makers.into_iter().filter(|m| self.calls.contains(&(me.to_string(), m.params.len()))).collect(),
        };
        if makers.is_empty() && c.methods.iter().any(|m| m.name.str() == "<init>" && !of_me(&m)) {
            return Err("none of its constructors is called".into());
        }
        // One that only calls another is not needed: whoever calls it can call that.
        let makers: Vec<&Method_> = match makers.len() {
            0 | 1 => makers,
            _ => makers.into_iter().filter(|m| handed(m).is_none()).collect(),
        };
        if makers.len() > 1 {
            return Err("more than one constructor".into());
        }
        if c.kind == Kind::Enum {
            p.single = true;
            if c.consts.len() != 1 || !c.consts[0].args.is_empty() || c.consts[0].body.is_some() || !makers.is_empty() {
                return Err("an enum with more to it than one value".into());
            }
        }
        let mut sc = self.scope(c);
        let mut given = vec![];
        let mut body = vec![];
        if let Some(k) = makers.first() {
            if is_card && k.params.len() != 2 {
                return Err("a card that wants to know more than its owner and its set".into());
            }
            for (i, (n, t)) in k.params.iter().enumerate() {
                if is_card {
                    sc.bind(*n, ["ownerId", "setInfo"][i]);
                } else {
                    let to = sc.local(*n);
                    let mut ty = sc.ty(t);
                    if k.varargs && k.params.last().map(|p| p.0) == Some(*n) {
                        ty += "[]";
                    }
                    self.kinds.insert(to.clone(), ty.clone());
                    p.params.push((to, ty));
                }
            }
            let b = k.body.as_ref().ok_or("a constructor without a body")?.stmts()?;
            body = self.read(&mut sc, |sc| read::stmts(&b, sc))?;
            self.hands_in(&body, None);
            if let Some(St::Do(X::Call(on, n, v))) = body.first() {
                if **on == X::var("this") && n == "super" {
                    given = v.clone();
                    body.remove(0);
                } else if n == "this" {
                    return Err("a constructor that calls another".into());
                }
            }
        }
        let mut kinds = c.ext.iter().chain(&c.imps).map(|t| sc.ty(t));
        let base = kinds.next().unwrap_or("Object".into());
        p.also = kinds.collect();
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
                    let x = self.read(&mut fresh, |sc| read::expr(value, sc))?;
                    let x = self.settle(x)?;
                    let n = &fresh.fields[&c.fields[*idx].name];
                    p.fields.iter_mut().find(|f| f.name == *n).unwrap().first = Some(x);
                }
                Init::Block { is_static: false, body } => blocks.extend(self.read(&mut fresh, |sc| read::stmts(body, sc))?),
                _ => {}
            }
        }
        if blocks.iter().any(|s| matches!(s, St::Let(..))) {
            return Err("a block that every constructor begins with, with locals".into());
        }
        self.hands_in(&blocks, None);
        body.splice(0..0, blocks.iter().cloned());
        for differs in [false, true] {
            self.things.clear();
            self.renamed.clear();
            // `this`, whatever is done to it.
            let this = self.thing(X::var("this"));
            let mut env = HashMap::new();
            let given = given.iter().map(|g| self.eval(g.clone(), &mut env)).collect::<R<Vec<_>>>()?;
            let given = self.whole(&base, given, &mut env)?;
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

    /// What kinds of things there are before anything is made.
    fn forget(&mut self) {
        let single = self.classes.values().filter(|c| c.kind == Kind::Enum);
        self.kinds = single.filter_map(|c| Some((format!("@{}", c.name), self.names.class(c.imps.first()?.name.str())))).collect();
        let me = self.classes[&self.me].clone();
        let sc = self.scope(&me);
        self.kinds.extend(me.fields.iter().filter_map(|f| Some((sc.fields.get(&f.name)?.clone(), sc.ty(&f.ty)))));
        for c in self.classes.values() {
            let sc = self.scope(c);
            for f in c.fields.iter().filter(|f| f.mods & m::STATIC != 0) {
                let ty = sc.ty(&f.ty);
                self.kinds.insert(format!("{}.{}", c.name, f.name), self.roots(&ty).into_iter().next().unwrap_or(ty));
            }
        }
    }
    fn thing(&mut self, made: X) -> usize {
        self.things.push(Thing { made, of: None, mods: vec![], subs: vec![], placed: false, copied: false });
        self.things.len() - 1
    }
    /// What a name stands for from now on. What is made elsewhere can have something done to it here, or be part
    /// of two things, just as what is made here.
    fn stands(&mut self, x: X, ty: String) -> X {
        fn elsewhere(x: &X) -> bool {
            match x {
                X::Call(..) | X::Array(..) => true,
                X::As(_, x) => elsewhere(x),
                X::If(_, a, b) => elsewhere(a) || elsewhere(b),
                _ => false,
            }
        }
        if !elsewhere(&x) {
            return x;
        }
        let i = self.thing(x);
        self.kinds.insert(format!("#{i}"), ty);
        X::Obj(i)
    }
    /// Carries out a constructor on paper.
    fn exec(&mut self, body: Vec<St>, env: &mut HashMap<String, X>) -> R<()> {
        for s in body {
            match s {
                St::Let(n, t, Some(x)) => {
                    fits(&t, &x)?;
                    self.kinds.insert(n.clone(), t.clone());
                    let x = self.eval(x, env)?;
                    let x = self.stands(x, t);
                    env.insert(n, x);
                }
                St::Let(n, t, None) => drop(self.kinds.insert(n, t)),
                St::Do(X::Set(o, l, r)) if o == "=" && matches!(&*l, X::Var(_)) => {
                    let X::Var(n) = *l else { unreachable!() };
                    if !mine(&n) {
                        fits(self.kinds.get(&n).map_or("", |k| k), &r)?;
                    }
                    let r = self.eval(*r, env)?;
                    if mine(&n) {
                        let its = |x: &X| matches!(x, X::Var(v) if *v == n);
                        if env.values().any(|x| self.has(x, &its)) {
                            return Err(format!("something holds what {n} was before"));
                        }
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
        }
        Ok(())
    }
    /// What an expression comes to. Whatever is made gets a number, so that what is done to it later finds it.
    fn eval(&mut self, x: X, env: &mut HashMap<String, X>) -> R<X> {
        match x {
            X::Var(n) => Ok(env.get(&n).cloned().or_else(|| self.renamed.get(&n).map(|i| X::Obj(*i))).unwrap_or(X::Var(n))),
            X::Get(on, n) => {
                if let Some(x) = self.constant(&on, &n, false)? {
                    return Ok(x);
                }
                let alone = std::mem::take(&mut self.alone);
                let n = self.field(&on, n)?;
                let on = self.place(*on, env)?;
                self.alone = alone;
                match self.inner(on, n) {
                    X::Get(on, n) => self.done(X::Get(on, n)),
                    x => Ok(x),
                }
            }
            X::Call(on, n, v) => {
                let alone = std::mem::take(&mut self.alone);
                let n = self.method(&on, n, v.len())?;
                let on = self.whose(on, &n, v.len());
                let on = self.place(*on, env)?;
                let v: Vec<X> = v.into_iter().map(|a| self.eval(a, env)).collect::<R<_>>()?;
                self.alone = alone;
                // Something else from then on, whatever is done to either of them.
                if n == "copy" && v.is_empty() && !matches!(on, X::Class(_) | X::Obj(0)) {
                    if let X::Obj(i) = on {
                        self.things[i].copied = true;
                    }
                    let kind = self.kind(&on);
                    let i = self.thing(X::Call(Box::new(on), n, v));
                    kind.map(|k| self.kinds.insert(format!("#{i}"), k));
                    return Ok(X::Obj(i));
                }
                self.done(X::Call(Box::new(on), n, v))
            }
            X::Set(o, l, r) => {
                let X::Get(on, n) = *l else { return Err("something is set that is no field".into()) };
                let alone = std::mem::take(&mut self.alone);
                let n = self.field(&on, n)?;
                let on = self.place(*on, env)?;
                let r = self.eval(*r, env)?;
                self.alone = alone;
                self.done(X::Set(o, Box::new(X::Get(Box::new(on), n)), Box::new(r)))
            }
            X::New(c, v) => {
                let v = v.into_iter().map(|a| self.eval(a, env)).collect::<R<_>>()?;
                let v = self.whole(&c, v, env)?;
                let i = self.thing(X::New(c.clone(), v));
                // One of the card's own is the kind of thing that it is built on.
                let kind = self.roots(&c).into_iter().next().unwrap_or(c);
                self.kinds.insert(format!("#{i}"), kind);
                Ok(X::Obj(i))
            }
            X::Fn(..) | X::Ref(..) => {
                let mut held = None;
                x.walk(&mut |x| if let X::Var(n) = x { held = held.take().or(env.contains_key(n).then(|| n.clone())) });
                match held {
                    Some(_) => Err("a function that holds something made before it".into()),
                    None => self.settle(x),
                }
            }
            X::With(..) | X::Obj(_) => Ok(x),
            x => x.each(&mut |x| self.eval(x, env)),
        }
    }
    /// What something is done to. The class itself is a thing here, and not when it is given to something.
    fn place(&mut self, on: X, env: &mut HashMap<String, X>) -> R<X> {
        match on {
            X::Var(n) if n == "this" => Ok(X::Obj(0)),
            on => self.eval(on, env),
        }
    }
    /// `Outer.Inner` is a class, if there is one, and no value of `Outer`.
    fn inner(&self, on: X, n: String) -> X {
        match &on {
            X::Class(c) if camel(&n) && self.classes.contains_key(&n) && self.own(c).is_some() => X::Class(n),
            // Of Java's own classes there is only the name to go by.
            X::Class(c) if camel(&n) && (self.lib.class(c).is_none() || self.lib.class(&format!("{c}.{n}")).is_some()) => X::Class(format!("{c}.{n}")),
            _ => X::Get(Box::new(on), n),
        }
    }
    /// The name of a method: if it is the card's own, its own name for it.
    fn method(&self, on: &X, name: String, n: usize) -> R<String> {
        if name.starts_with("my_") {
            return Ok(name);
        }
        if !self.methods.iter().any(|m| m.name == name && m.n == n) {
            let there = *on != X::var("this") || JAVAS_METHODS.contains(&name.as_str()) || self.roots(&self.me).iter().any(|r| self.lib.class(r).is_none_or(|k| self.lib.has(&k, &name)));
            return if there { Ok(name) } else { Err(format!("whose {name} is meant?")) };
        }
        let class = match on {
            X::Obj(0) => Some(self.me.clone()),
            on => self.kind(on),
        };
        let its = |class: &str| self.own(class).is_some_and(|c| self.methods.iter().any(|m| m.class == c.name.str() && m.name == name && m.n == n));
        // What it is inside of has methods too, that need no saying whose they are.
        let around = |class: &str| self.outer.get(class).is_some_and(|o| its(o));
        match class {
            Some(c) if its(&c) => Ok(my(&name)),
            Some(c) if *on == X::var("this") && around(&c) => Err(format!("{name} is of the class around it")),
            None if self.lib.params_anywhere(&name, n).is_some() => Err(format!("whose {name} is meant?")),
            None => Ok(my(&name)),
            _ => Ok(name),
        }
    }
    /// A method of the class itself is said of that, and not of `this`, which might not be there yet.
    fn whose(&self, on: Box<X>, method: &str, n: usize) -> Box<X> {
        if *on != X::var("this") {
            return on;
        }
        let fixed = |c: &Arc<ClassDecl>| self.methods.iter().any(|m| m.fixed && m.class == c.name.str() && my(&m.name) == method && m.n == n);
        match self.own(&self.me).filter(|c| fixed(c)) {
            Some(c) => Box::new(X::Class(c.name.to_string())),
            None => on,
        }
    }
    /// The same for a field.
    fn field(&self, on: &X, name: String) -> R<String> {
        let its = |c: &Arc<ClassDecl>| c.fields.iter().any(|f| f.name.str() == name && f.mods & m::STATIC == 0);
        // One that has none by that name is inside of one that does.
        if *on == X::var("this") && !mine(&name) && !self.roots(&self.me).iter().any(|r| self.lib.holds(r, &name)) {
            return Err(format!("whose {name} is meant?"));
        }
        if matches!(on, X::Class(_)) || mine(&name) || !self.classes.values().any(its) {
            return Ok(name);
        }
        let of = |c: &Arc<ClassDecl>| self.scope(c).fields.iter().find(|f| f.0.str() == name).map(|f| f.1.clone());
        match self.kind(on) {
            Some(c) => Ok(self.own(&c).and_then(of).unwrap_or(name)),
            None => {
                let all: HashSet<String> = self.classes.values().filter_map(of).collect();
                if all.len() == 1 { Ok(all.into_iter().next().unwrap()) } else { Err(format!("whose {name} is meant?")) }
            }
        }
    }
    /// What class something is of, if that can be told.
    fn kind(&self, x: &X) -> Option<String> {
        match x {
            X::Var(n) if n == "this" => Some(self.me.clone()),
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
            X::Call(_, n, v) if n == "getWatcher" => match v.first() {
                Some(X::Of(c)) => Some(c.clone()),
                _ => None,
            },
            x => self.lib.type_of(x, &self.kinds),
        }
    }
    /// The same for a class of the card's own: what the constructor is given that does more than call another.
    fn handed(&mut self, class: &str, mut v: Vec<X>) -> R<Vec<X>> {
        let Some(c) = self.own(class).cloned() else { return Ok(v) };
        for _ in 0..8 {
            let of_n = |m: &&Method_| m.name.str() == "<init>" && m.params.len() == v.len() && !m.varargs;
            let can: Vec<&Method_> = c.methods.iter().filter(of_n).filter(|m| !(m.params.len() == 1 && self.names.class(m.params[0].1.name.str()) == c.name.str())).collect();
            let given = match can.as_slice() {
                [m] => handed(m).map(|g| (*m, g)),
                many if many.iter().any(|m| handed(m).is_some()) => return Err(format!("which constructor of {class} is meant?")),
                _ => None,
            };
            let Some((m, given)) = given else { break };
            let mut sc = self.scope(&c);
            m.params.iter().for_each(|p| sc.bind(p.0, &format!("?{}", p.0)));
            let given = given.iter().map(|g| self.read(&mut sc, |sc| read::expr(g, sc)).and_then(|x| self.settle(x))).collect::<R<Vec<_>>>()?;
            let mut times = HashMap::new();
            given.iter().for_each(|x| x.walk(&mut |x| if let X::Var(n) = x { *times.entry(n.clone()).or_insert(0) += 1 }));
            for (p, x) in m.params.iter().zip(&v) {
                let simple = matches!(x, X::Null | X::Bool(_) | X::Int(_) | X::Str(_) | X::Var(_) | X::Obj(_) | X::Get(..));
                if !simple && times.get(&format!("?{}", p.0)) != Some(&1) {
                    return Err("a constructor that calls another with something twice".into());
                }
            }
            fn put(x: X, m: &Method_, v: &[X]) -> R<X> {
                match &x {
                    X::Var(n) => Ok(n.strip_prefix('?').and_then(|n| m.params.iter().position(|p| p.0.str() == n)).map_or(x.clone(), |i| v[i].clone())),
                    _ => x.each(&mut |x| put(x, m, v)),
                }
            }
            v = given.into_iter().map(|x| put(x, m, &v)).collect::<R<_>>()?;
        }
        Ok(v)
    }
    fn whole(&mut self, class: &str, v: Vec<X>, env: &mut HashMap<String, X>) -> R<Vec<X>> {
        let v = self.handed(class, v)?;
        if self.own(class).is_some() {
            return Ok(v);
        }
        let v = self.lib.whole(class, v, &self.kinds)?;
        // It can bring along things of its own.
        v.into_iter().map(|a| self.eval(a, env)).collect()
    }
    /// If this does something to a thing, that is noted with it, and the thing is what comes of it.
    fn done(&mut self, x: X) -> R<X> {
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
        let Some(at) = at.cloned() else { return Ok(x) };
        if self.alone && matches!(&at, X::Var(n) if mine(n)) {
            self.things[0].mods.push((STAYS, x));
            return Ok(X::Obj(0));
        }
        let said = put(x.clone(), &at);
        // What nothing is done to can be looked into.
        let said = match self.w.done_to(&said) {
            Some(_) => said,
            None => self.plain(said, None)?,
        };
        let sort = match self.w.done_to(&said).map(|r| r.sort) {
            Some(s) => s,
            // One without a word is found missing when it is said.
            None if self.alone || matches!(&said, X::Call(on, n, v) if **on == X::var("$") && self.lib.fluent(n, v.len())) => Sort::Mod(STAYS),
            None => return Ok(x),
        };
        if self.alone && !matches!(at, X::Obj(_) | X::Var(_)) {
            return Err(format!("something is done to what nothing holds: {}", super::java::brief(&x)));
        }
        let i = match at {
            X::Obj(i) => i,
            X::Var(n) if n == "this" => 0,
            at => {
                let i = self.thing(at.clone());
                if let X::Var(n) = at {
                    self.renamed.insert(n, i);
                }
                i
            }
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
                let (said, n) = match self.holds(&said, i) {
                    true => (self.plain(said, Some(i))?, STAYS),
                    false => (said, n),
                };
                if self.holds(&said, i) {
                    return Err("something that is made of itself".into());
                }
                if self.things[i].copied {
                    return Err("something is done to a thing after it was copied".into());
                }
                // What is given the class itself can do anything to it, or look at what is there by then.
                let (i, n) = if self.part(i) && self.of_this(&said) { (self.fence(i), STAYS) } else { (i, n) };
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
    /// Whether a thing is the class itself, or a part of it.
    fn part(&self, i: usize) -> bool {
        i == 0 || self.things[i].of.is_some_and(|o| self.part(o))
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
    /// The part of the class to which something is done that nothing changes places with. If anything was done
    /// to another part since this one was begun, it is spoken of once more, and so are the others after that.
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
    /// With things to which nothing was done written out. `own` is the one that this is done to, and what
    /// is done to a thing can speak of that thing.
    fn plain(&self, x: X, own: Option<usize>) -> R<X> {
        match x {
            X::Obj(i) if Some(i) == own => Ok(X::var("itself")),
            X::Obj(i) if i > 0 && self.things[i].mods.is_empty() && self.things[i].of.is_none() => self.plain(self.things[i].made.clone(), own),
            x => x.each(&mut |x| self.plain(x, own)),
        }
    }
    /// Writes out what the constructor came to.
    fn finish(&mut self, this: usize, make: X, p: &mut Part) -> R<()> {
        let mut times: HashMap<usize, usize> = HashMap::new();
        let mut order = vec![];
        fn count(m: &Maker, x: &X, times: &mut HashMap<usize, usize>, order: &mut Vec<usize>) {
            for i in if let X::Obj(i) = x { vec![*i] } else { m.inside(x) } {
                let n = times.entry(i).or_default();
                *n += 1;
                if *n == 1 {
                    count(m, &m.things[i].made, times, order);
                    m.sorted(i).iter().for_each(|x| count(m, x, times, order));
                    order.push(i);
                }
            }
        }
        count(self, &make, &mut times, &mut order);
        self.sorted(this).iter().for_each(|x| count(self, x, &mut times, &mut order));
        if self.things.iter().enumerate().any(|(i, t)| i > 0 && matches!(t.made, X::Var(_)) && !times.contains_key(&i)) {
            return Err("something is done to what it is given, and then nothing with it".into());
        }
        let mut shared: HashMap<usize, String> = HashMap::new();
        for i in order.into_iter().filter(|i| times[i] > 1) {
            let n = letter(p.params.len() + shared.len());
            // These come before everything else that is done to the class, so nothing of that is there yet.
            let itself = |x: &X| matches!(x, X::Obj(0)) || *x == X::var("this");
            if self.has(&X::Obj(i), &|x| matches!(x, X::Get(on, _) | X::Call(on, ..) if itself(on)) || matches!(x, X::Var(n) if mine(n))) {
                return Err("something for several places that looks at the class itself".into());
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
    /// A constant of one of the card's own classes: as what it is, or by its name if it has to be one thing.
    /// `held` if it is the card's own code that speaks of it.
    fn constant(&mut self, on: &X, n: &str, held: bool) -> R<Option<X>> {
        let X::Class(c) = on else { return Ok(None) };
        let Some(decl) = self.classes.get(c).cloned() else { return Ok(None) };
        if decl.consts.iter().any(|e| e.name.str() == n) {
            return Ok(Some(X::Class(c.clone())));
        }
        if !self.consts.contains_key(c) {
            // One that needs itself is found missing.
            self.consts.insert(c.clone(), HashMap::new());
            let (things, kinds) = (std::mem::take(&mut self.things), self.kinds.clone());
            let all = self.constants(&decl);
            self.things = things;
            self.kinds = kinds;
            self.consts.insert(c.clone(), all?);
        }
        let x = self.consts[c].get(n).cloned().ok_or(format!("{n} is not always the same"))?;
        if !is_made(&x) {
            return Ok(Some(x));
        }
        if held {
            self.held.insert((c.clone(), n.into()));
        }
        Ok(Some(if self.is_one(c, n) { X::Get(Box::new(on.clone()), n.into()) } else { x }))
    }
    /// Whether it matters that a constant is one and the same thing wherever it is used: the card's own code
    /// has it, or the game knows it by an id. Any other can be written out in each place.
    fn is_one(&self, c: &str, n: &str) -> bool {
        if self.held.contains(&(c.into(), n.into())) {
            return true;
        }
        let Some(f) = self.classes.get(c).and_then(|c| c.fields.iter().find(|f| f.name.str() == n)) else { return false };
        let ty = self.names.class(f.ty.name.str());
        let kinds = if self.own(&ty).is_some() { self.roots(&ty) } else { vec![ty] };
        let alike = |k: &String| match self.lib.class(k).filter(|_| f.ty.dims == 0) {
            Some(c) => c.0.kind == Kind::Enum || ALIKE.iter().any(|a| self.lib.is(k, a) == Some(true)),
            None => false,
        };
        !kinds.iter().any(alike)
    }
    /// Notes the constants that the card's own code gets hold of in this: one of its classes or methods is given
    /// them, or something with them in it, or one of its fields is, or a local or a constant that goes to the
    /// card's own code itself. Those of `class` go by their names alone. What a function or a method says is
    /// looked at in `settle`.
    fn hand(&mut self, x: &X, class: Option<&ClassDecl>) {
        let given = match x {
            X::New(c, v) if self.own(c).is_some() => &v[..],
            X::Call(_, n, v) if self.methods.iter().any(|m| m.name == *n && m.n == v.len()) => &v[..],
            X::Set(_, on, x) => {
                let own = match &**on {
                    X::Get(_, n) => self.classes.values().any(|c| c.fields.iter().any(|f| f.name.str() == n)),
                    X::Var(n) => mine(n) || self.held.contains(&self.called(n, class)),
                    _ => false,
                };
                if own { std::slice::from_ref(&**x) } else { &[] }
            }
            _ => &[],
        };
        given.iter().for_each(|x| x.walk(&mut |x| self.take(x, class)));
        x.parts().into_iter().for_each(|x| self.hand(x, class));
    }
    /// If this is a constant of the card's own, it is there only once. Of a local it is noted in the same way.
    fn take(&mut self, x: &X, class: Option<&ClassDecl>) {
        let one = match x {
            X::Get(on, n) => match &**on {
                X::Class(c) if self.own(c).is_some() => Some((c.clone(), n.clone())),
                _ => None,
            },
            X::Var(n) if n != "this" && !mine(n) => Some(self.called(n, class)),
            _ => None,
        };
        self.held.extend(one);
    }
    /// What `held` knows a name as: a constant of this class, or else a local of what is being read.
    fn called(&self, n: &str, class: Option<&ClassDecl>) -> (String, String) {
        match class.filter(|c| c.fields.iter().any(|f| f.name.str() == n && f.mods & m::STATIC != 0)) {
            Some(c) => (c.name.to_string(), n.into()),
            None => (format!("{}()", self.me), n.into()),
        }
    }
    /// The same for what a constructor does. With more than these in it, it is read like a method.
    fn hands_in(&mut self, body: &[St], class: Option<&ClassDecl>) {
        for s in body {
            match s {
                St::Let(n, _, Some(x)) => self.hand(&is(n, x.clone()), class),
                St::Do(x) => self.hand(x, class),
                _ => {}
            }
        }
    }
    fn constants(&mut self, c: &ClassDecl) -> R<HashMap<String, X>> {
        self.thing(X::var("this"));
        let renamed = std::mem::take(&mut self.renamed);
        let me = std::mem::replace(&mut self.me, c.name.to_string());
        let mut sc = self.scope(c);
        // While they are made they go by their names.
        for f in c.fields.iter().filter(|f| f.mods & m::STATIC != 0) {
            sc.consts.remove(&f.name);
            sc.bind(f.name, f.name.str());
            self.kinds.insert(f.name.to_string(), sc.ty(&f.ty));
        }
        let mut env = HashMap::new();
        for i in &c.inits {
            match i {
                Init::Field { idx, value } if c.fields[*idx].mods & m::STATIC != 0 => {
                    let x = self.read(&mut sc, |sc| read::expr(value, sc))?;
                    let (n, ty) = (c.fields[*idx].name.str(), sc.ty(&c.fields[*idx].ty));
                    fits(&ty, &x)?;
                    self.hand(&is(n, x.clone()), Some(c));
                    let x = self.eval(x, &mut env)?;
                    let x = self.stands(x, ty);
                    env.insert(n.into(), x);
                }
                Init::Block { is_static: true, body } => {
                    let b = self.read(&mut sc, |sc| read::stmts(body, sc))?;
                    self.hands_in(&b, Some(c));
                    self.exec(b, &mut env)?;
                }
                _ => {}
            }
        }
        self.renamed = renamed;
        self.me = me;
        let fixed = c.fields.iter().filter(|f| f.mods & m::STATIC != 0 && (f.mods & m::FINAL != 0 || !self.set.contains(f.name.str())));
        let fixed: Vec<&str> = fixed.map(|f| f.name.str()).collect();
        // Those that there is one of go by their names in the others too.
        let mut names = HashMap::new();
        for n in &fixed {
            if let Some(X::Obj(i)) = env.get(*n).filter(|_| self.is_one(c.name.str(), n)) {
                names.entry(*i).or_insert(format!("@{n}"));
            }
        }
        fn named(x: X, class: &str) -> R<X> {
            match &x {
                X::Var(n) if n.starts_with('@') => Ok(X::Get(Box::new(X::Class(class.into())), n[1..].into())),
                _ => x.each(&mut |x| named(x, class)),
            }
        }
        let mut all = HashMap::new();
        for n in fixed {
            let x = match env.remove(n) {
                Some(X::Obj(i)) if names.get(&i).is_some_and(|name| name[1..] == *n) => self.whole_thing(i, &names, false)?,
                Some(x) => self.shown(x, &names, false)?,
                None => continue,
            };
            all.insert(n.to_string(), named(x, c.name.str())?);
        }
        Ok(all)
    }
    /// The same for what is not carried out, but only read: a method.
    fn settle(&mut self, x: X) -> R<X> {
        let x = match x {
            X::Get(on, n) => {
                if let Some(x) = self.constant(&on, &n, true)? {
                    return Ok(x);
                }
                let n = self.field(&on, n)?;
                X::Get(on, n)
            }
            X::Call(on, n, v) => {
                let n = self.method(&on, n, v.len())?;
                X::Call(self.whose(on, &n, v.len()), n, v)
            }
            X::Ref(on, name) => {
                // One of its own is called, since only a call says how many things it takes.
                let whose = self.kind(&on).unwrap_or_default();
                match self.own(&whose).and_then(|c| self.methods.iter().find(|m| m.class == c.name.str() && m.name == name)) {
                    Some(m) => {
                        let class = matches!(&*on, X::Class(_));
                        let all: Vec<String> = (0..m.n + (class && !m.fixed) as usize).map(|i| format!("x{}", i + 1)).collect();
                        let mut args = all.iter().map(|n| X::Var(n.clone()));
                        let on = if class && !m.fixed { Box::new(args.next().unwrap()) } else { on };
                        X::Fn(all.clone(), vec![St::Give(Some(X::Call(on, my(&name), args.collect())))])
                    }
                    None => X::Ref(on, name),
                }
            }
            x => x,
        };
        match x.each(&mut |x| self.settle(x))? {
            X::Get(on, n) => Ok(self.inner(*on, n)),
            X::New(c, v) => {
                let v = match self.own(&c).is_some() {
                    true => self.handed(&c, v)?,
                    // One of XMage's can be called the same.
                    false => self.lib.whole(&c, v, &self.kinds)?,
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
        if p.single {
            return Ok(());
        }
        // One of which there is only one is its own copy.
        let one = |s: &Stmt| matches!(s, Stmt::Return(Some(Expr { k: E::Name(n), .. })) if c.fields.iter().any(|f| f.name == *n && f.mods & m::STATIC != 0 && f.ty.name == c.name));
        if matches!(copy.body.as_ref().ok_or("a copy without a body")?.stmts()?.as_slice(), [s] if one(s)) {
            p.copy = Copy::Own(vec![St::Give(Some(X::var("this")))]);
            return Ok(());
        }
        let copy = self.body(c, copy, Some(&[]))?;
        let anew = |v: Vec<X>| [St::Give(Some(X::New(c.name.to_string(), v)))];
        let Some(from) = c.methods.iter().find(|m| m.name.str() == "<init>" && m.params.len() == 1 && self.names.class(m.params[0].1.name.str()) == c.name.str()) else {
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
        for k in c.methods.iter().filter(|m| m.name.str() != "<init>") {
            if k.name.str() == "copy" && k.params.is_empty() {
                continue;
            }
            let sc = self.scope(c);
            let mut types: Vec<String> = k.params.iter().map(|x| sc.ty(&x.1)).collect();
            if k.varargs {
                types.last_mut().unwrap().push_str("...");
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
            match self.w.ons.iter().position(|o| o.java == k.name.str() && o.types == types && o.ret == ret) {
                Some(i) => {
                    let names = self.w.ons[i].params.clone();
                    let word = self.w.ons[i].word.clone();
                    found.push(((i, String::new()), Method { word, own: None, fixed, body: self.body(c, k, Some(&names))? }));
                }
                None => {
                    let Some(l) = &self.w.lacks else { return Err(format!("no word for the method {}({})", k.name, types.join(", "))) };
                    l.lock().unwrap().push(X::Is(Box::new(X::Null), format!("{ret} {}({})", k.name, types.join(", "))));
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
            self.kinds.insert(to, sc.ty(t) + if k.varargs && i + 1 == k.params.len() { "[]" } else { "" });
        }
        let b = k.body.as_ref().ok_or("a method without a body")?.stmts()?;
        let b = self.read(&mut sc, |sc| read::stmts(&b, sc))?;
        self.settled(b)
    }
    fn settled(&mut self, b: Vec<St>) -> R<Vec<St>> {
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
            let short = base.rsplit('.').next().unwrap();
            if !me.classes.contains_key(short) {
                return None;
            }
            let i = me.numbers.iter().position(|x| x == short).unwrap_or_else(|| {
                me.numbers.push(short.into());
                me.numbers.len() - 1
            });
            Some(n.replacen(base, &format!("part{i}"), 1))
        };
        let share = |c: &str, n: &str| -> Option<String> {
            let mut me = me.borrow_mut();
            let is = me.classes.get(c)?.fields.iter().any(|f| f.name.str() == n && f.mods & m::STATIC != 0);
            let i = me.shared.iter().position(|s| s.0 == c && s.1 == n).unwrap_or_else(|| {
                me.shared.extend(is.then(|| (c.into(), n.into())));
                me.shared.len().saturating_sub(1)
            });
            is.then(|| format!("shared{}", i + 1))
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
/// `name = x`.
fn is(name: &str, x: X) -> X {
    X::Set("=".into(), Box::new(X::var(name)), Box::new(x))
}
/// Whether anything is made for this, so that there can be one or several of it.
fn is_made(x: &X) -> bool {
    let mut made = false;
    x.walk(&mut |x| made |= matches!(x, X::New(..) | X::With(..) | X::Call(..) | X::Array(..)));
    made
}
/// What a constructor hands on to another one of its class, if that is all it does.
fn handed(m: &Method_) -> Option<Vec<Expr>> {
    match m.body.as_ref()?.stmts().ok()?.as_slice() {
        [Stmt::Expr(Expr { k: E::Call(None, n, v), .. })] if n.str() == "this" => Some(v.clone()),
        _ => None,
    }
}
/// What is made once is written wherever it is used, and there nothing says any more what kind of number it is.
fn fits(ty: &str, x: &X) -> R<()> {
    let fits = match ty {
        "long" => matches!(x, X::Long(_) | X::Call(..)),
        "double" => matches!(x, X::Dbl(_) | X::Call(..)),
        "char" => matches!(x, X::Char(_) | X::Call(..)),
        "int" => !matches!(x, X::Char(_)),
        "float" | "short" | "byte" => false,
        // One of these is a thing, and a number is not.
        "Integer" | "Long" | "Double" | "Character" => !matches!(x, X::Int(_) | X::Long(_) | X::Dbl(_) | X::Char(_)),
        _ => true,
    };
    if fits { Ok(()) } else { Err(format!("what is given as {ty} is another kind of number")) }
}
/// The card's own name for a method of its own.
fn my(name: &str) -> String {
    format!("my_{}", super::propose::snake(name))
}
/// Methods that everything in Java has.
const JAVAS_METHODS: &[&str] = &["super", "this", "getClass", "equals", "hashCode", "toString", "name", "ordinal", "values", "valueOf"];
