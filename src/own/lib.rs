//! XMage's classes, looked at from outside: what a constructor hands on to, and what kind of thing it takes.
use super::propose::snake;
use super::read::Inner;
use super::tree::*;
use crate::disk;
use crate::java::ast::*;
use crate::java::parse::parse;
use crate::java::sym::{intern, Sym};
use crate::vm::program::Program;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Does this with each of them, several at a time.
pub fn on_threads<T: Sync>(all: &[T], to: &(dyn Fn(&T) + Sync)) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..4 {
            let work = || while let Some(x) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                to(x);
            };
            std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(s, work).unwrap();
        }
    });
}
/// Which names a file knows from elsewhere.
#[derive(Default, Debug)]
pub struct Names {
    /// Where the file is.
    pub package: String,
    pub imports: HashMap<Sym, String>,
    /// A name brought in from a class, and that class.
    pub statics: HashMap<Sym, String>,
    /// The classes in it, and those that are in no other one.
    pub own: HashSet<Sym>,
    pub top: HashSet<Sym>,
}
impl Names {
    pub fn of(f: &File) -> Names {
        let imports = f.imports.iter().map(|(n, full)| (*n, short(full.str()))).collect();
        let mut own = HashSet::new();
        fn all(v: &[Arc<ClassDecl>], out: &mut HashSet<Sym>) {
            v.iter().for_each(|c| {
                out.insert(c.name);
                all(&c.inners, out);
            });
        }
        all(&f.classes, &mut own);
        Names { package: f.package.to_string(), imports, statics: f.statics.iter().map(|(n, c)| (*n, short(c.str()))).collect(), own, top: f.classes.iter().map(|c| c.name).collect() }
    }
    /// A whole name that is of something in this file: the class of it that is in no other one, and the rest.
    pub fn here(&self, whole: &str) -> Option<(String, String)> {
        let n = whole.strip_prefix(&self.package)?.strip_prefix('.')?;
        let (class, rest) = n.split_once('.').unwrap_or((n, ""));
        self.top.contains(&intern(class)).then(|| (class.to_string(), rest.to_string()))
    }
    pub fn class(&self, n: &str) -> String {
        if n.contains('.') && n.starts_with(|c: char| c.is_ascii_lowercase()) {
            return short(n);
        }
        let (head, rest) = n.split_once('.').map_or((n, None), |(a, b)| (a, Some(b)));
        let head = self.imports.get(&crate::java::sym::intern(head)).map_or(head, |s| s);
        rest.map_or(head.to_string(), |r| format!("{head}.{r}"))
    }
}
/// `Outer.Inner` of `a.b.Outer.Inner`.
pub fn short(full: &str) -> String {
    let at = full.split('.').position(|p| p.starts_with(|c: char| c.is_ascii_uppercase())).unwrap_or(0);
    full.split('.').skip(at).collect::<Vec<_>>().join(".")
}

/// Which classes a file has, and which it speaks of.
struct Speaks {
    own: HashSet<Sym>,
    /// By the letter that another card is under, if the file says so, and the name. True for one that is only
    /// made, by `new`.
    used: HashMap<(Option<Sym>, Sym), bool>,
}
impl Speaks {
    fn of(src: &str) -> Option<Speaks> {
        use crate::java::lex::{lex, T};
        let t: Vec<T> = lex(src).ok()?.into_iter().map(|t| t.t).collect();
        let id = |i: usize| if let Some(T::Id(n)) = t.get(i) { Some(*n) } else { None };
        let says = |i: Option<usize>, w: &str| i.and_then(id).is_some_and(|n| n.str() == w);
        let is = |i: usize, p: &str| matches!(t.get(i), Some(T::P(q)) if *q == p);
        let mut s = Speaks { own: HashSet::new(), used: HashMap::new() };
        let mut import = false;
        // Those of other cards that are imported, and their letters.
        let mut far = HashMap::new();
        for i in 0..t.len() {
            let Some(n) = id(i) else {
                import &= !is(i, ";");
                continue;
            };
            import |= n.str() == "import";
            if ["class", "enum", "interface"].contains(&n.str()) {
                s.own.extend(id(i + 1));
            }
            // `mage.cards.b.Bear`
            let whole = (i > 5 && says(Some(i - 6), "mage") && says(Some(i - 4), "cards") && is(i - 1, ".")).then(|| id(i - 2)).flatten();
            let inner = whole.is_none() && i > 0 && is(i - 1, ".");
            if inner || !n.str().starts_with(|c: char| c.is_ascii_uppercase()) {
                continue;
            }
            if import {
                far.extend(whole.map(|l| (n, l)));
            } else if !(is(i + 1, ".") && says(Some(i + 2), "class")) {
                // `Bear.class` only says which card is meant.
                let before = if whole.is_some() { i.checked_sub(7) } else { i.checked_sub(1) };
                let made = says(before, "new") && is(i + 1, "(");
                *s.used.entry((whole.or(far.get(&n).copied()), n)).or_insert(true) &= made;
            }
        }
        s.used.retain(|c, _| !s.own.contains(&c.1));
        Some(s)
    }
}

/// What a method calls the things that it is given, and whether the last of them is a list of all that are left.
#[derive(Clone, PartialEq)]
pub struct Params {
    pub names: Vec<String>,
    pub rest: bool,
}
impl Params {
    fn of(m: &Method) -> Params {
        Params { names: m.params.iter().map(|p| p.0.to_string()).collect(), rest: m.varargs }
    }
}
pub type Known = Arc<(Arc<ClassDecl>, Arc<Names>)>;
/// What a constructor hands on, and where the one that takes that is in its file, if that can be told.
type Hands = (Vec<X>, Option<u32>);
/// Whether what a card builds on a class has this of it too: not what is private there, or for its package.
fn leaves(k: &ClassDecl, mods: u16) -> bool {
    k.kind == Kind::Interface || mods & (m::PUBLIC | m::PROTECTED) != 0
}
/// A class that has some method.
struct Has {
    class: Known,
    /// The name that it goes by, or what it is built on if only its own file can name it. None if that cannot be told.
    name: Option<String>,
}
pub struct Lib {
    /// Short names, with every class called that.
    files: HashMap<String, Vec<(String, PathBuf)>>,
    /// Cards, by their whole names, and where they are.
    cards: BTreeMap<String, (String, PathBuf)>,
    /// Cards that have something in their file that another card uses.
    lent: OnceLock<HashSet<String>>,
    seen: Mutex<HashMap<String, Option<Known>>>,
    /// The classes that have a method, by its name.
    methods: OnceLock<HashMap<String, Vec<Has>>>,
    /// What each class can name that is inside of another one.
    inside: Mutex<HashMap<String, Arc<Inner>>>,
    /// Classes that only the file they are in can name, since another one is called like the file.
    beside: Mutex<Vec<Known>>,
    /// What the methods called so give: of what, if that is known, their name, how much they take, and whether those
    /// count that are private.
    ends: Mutex<HashMap<(Option<String>, String, usize, bool), Arc<Vec<Ends>>>>,
    /// What a constructor hands on to another one of its class, by that and where it is in its file.
    hands: Mutex<HashMap<(String, u32), Option<Arc<Hands>>>>,
    /// The values of each enum, whatever that is called.
    enums: OnceLock<Vec<HashSet<Sym>>>,
}
/// The values of this class, if it is an enum, and of those inside of it.
fn values(c: &ClassDecl) -> Vec<HashSet<Sym>> {
    let its = (c.kind == Kind::Enum).then(|| c.consts.iter().map(|v| v.name).collect());
    its.into_iter().chain(c.inners.iter().flat_map(|c| values(c))).collect()
}
/// Between those that a class of the card's own is built on, where that is the kind of something.
pub const ALSO: &str = " & ";
/// Where a method that is called on something unknown is looked for first.
const PLACES: &[&str] = &["Player", "Game", "Ability", "Card", "Permanent", "MageObject", "GameEvent", "Effect", "Target", "Filter", "FilterPermanent", "FilterCard", "Cards", "Library", "Mana", "Spell", "GameState", "Combat", "TargetPointer", "Mode", "Modes", "Counters", "Cost", "Costs", "Watcher", "Token", "DynamicValue", "StackObject"];
/// The kind of number that Java works out of these.
fn greater(kinds: &[String]) -> Option<String> {
    const ALL: [&[&str]; 3] = [&["int", "char", "Integer", "Character"], &["long", "Long"], &["double", "Double"]];
    let at = kinds.iter().map(|k| ALL.iter().position(|all| all.contains(&k.as_str()))).collect::<Option<Vec<_>>>()?;
    Some(ALL[at.into_iter().max()?][0].into())
}
/// Whether a method or constructor can be given that many things.
pub fn takes_as_many(m: &Method, n: usize) -> bool {
    m.params.len() == n || m.varargs && m.params.len() <= n + 1
}
/// The file of a class with this whole name, as the engine reads it.
fn file(full: &str, path: &Path) -> Option<File> {
    let src = crate::vm::ours::java(full).map(String::from).unwrap_or_else(|| disk::there(path));
    parse(&src).ok()
}
/// What a constructor hands on to another one of its class, if that is all it does.
pub fn handed(m: &Method) -> Option<Vec<Expr>> {
    match m.body.as_ref()?.stmts().ok()?.as_slice() {
        [Stmt::Expr(Expr { k: E::Call(None, n, v), .. })] if n.str() == "this" => Some(v.clone()),
        _ => None,
    }
}
/// What a method gives: what it is called on, something else, or what another one called the same gives that takes so
/// many things.
#[derive(Clone, PartialEq)]
pub enum Ends {
    Itself,
    Other,
    Same(usize),
}
impl Ends {
    /// All that it gives, wherever it does. That is nothing if it gives nothing, or if only others say how it goes.
    pub fn of(m: &Method) -> Vec<Ends> {
        fn within(s: &Stmt, name: Sym, out: &mut Vec<Ends>) {
            let mut all = |v: &[Stmt]| v.iter().for_each(|s| within(s, name, out));
            match s {
                Stmt::Return(Some(x)) => out.push(match &x.k {
                    E::This => Ends::Itself,
                    E::Call(on, n, v) if *n == name && on.as_ref().is_none_or(|on| matches!(on.k, E::This | E::Super)) => Ends::Same(v.len()),
                    _ => Ends::Other,
                }),
                Stmt::If(_, a, b) => [Some(a), b.as_ref()].into_iter().flatten().for_each(|s| within(s, name, out)),
                Stmt::For(_, _, _, s) | Stmt::Each(_, _, _, s) | Stmt::While(_, s) | Stmt::Do(s, _) | Stmt::Label(_, s) => within(s, name, out),
                Stmt::Block(v) => all(v),
                Stmt::Switch(_, arms) => arms.iter().for_each(|a| all(&a.1)),
                Stmt::Try { body, catches, fin, .. } => [body].into_iter().chain(catches.iter().map(|c| &c.2)).chain(fin).for_each(|v| all(v)),
                _ => {}
            }
        }
        let mut out = vec![];
        match m.body.as_ref().map(|b| b.stmts()) {
            Some(Ok(all)) => all.iter().for_each(|s| within(s, m.name, &mut out)),
            Some(Err(_)) => out.push(Ends::Other),
            None => {}
        }
        out
    }
}
/// What that comes to when the constructor is given `args`, which go by `?` and their names in `given`. None if
/// something that is not `simple` would be made more than once by that, or not at all, or if a function has it: that
/// has names of its own.
pub fn handed_on(m: &Method, given: &[X], args: &[X], simple: &dyn Fn(&X) -> bool) -> Option<Vec<X>> {
    fn put(x: X, m: &Method, args: &[X], times: &mut [usize]) -> R<X> {
        let at = |x: &X| if let X::Var(n) = x { n.strip_prefix('?').and_then(|n| m.params.iter().position(|p| p.0.str() == n)) } else { None };
        if let Some(i) = at(&x) {
            times[i] += 1;
            return Ok(args[i].clone());
        }
        if matches!(x, X::Fn(..)) {
            let mut has = false;
            x.walk(&mut |x| has |= at(x).is_some());
            return if has { Err("a function has it".into()) } else { Ok(x) };
        }
        x.each(&mut |x| put(x, m, args, times))
    }
    let mut times = vec![0; args.len()];
    let all = given.iter().map(|g| put(g.clone(), m, args, &mut times)).collect::<R<_>>().ok()?;
    args.iter().zip(times).all(|(a, n)| n == 1 || simple(a)).then_some(all)
}
/// Whether a constructor makes a copy of another one of its class.
fn copies(class: &ClassDecl, m: &Method) -> bool {
    matches!(&m.params[..], [(_, t)] if t.name == class.name)
}
impl Lib {
    /// The cards are kept apart from the other classes, and nothing finds them among those: most of them are known
    /// to no one else, and one that is not stays with XMage's Java (`lends`).
    pub fn new(p: &Program) -> Lib {
        let mut files: HashMap<String, Vec<(String, PathBuf)>> = HashMap::new();
        let mut cards = BTreeMap::new();
        for (full, path) in p.source_files() {
            let full = full.to_string();
            // `mage.cards.b.Bear`
            match full.strip_prefix("mage.cards.").is_some_and(|c| c.find('.') == Some(1)) {
                true => drop(cards.insert(short(&full), (full, path.clone()))),
                false => files.entry(short(&full)).or_default().push((full, path.clone())),
            }
        }
        for v in files.values_mut() {
            v.sort();
            // The rules come before what XMage's server has besides.
            let rules = |f: &(String, PathBuf)| f.1.to_string_lossy().contains("/Mage/src/main/java/");
            if v.len() > 1 && v.iter().any(rules) {
                v.retain(rules);
            }
        }
        Lib { files, cards, lent: OnceLock::new(), seen: Default::default(), methods: OnceLock::new(), beside: Default::default(), inside: Default::default(), ends: Default::default(), hands: Default::default(), enums: OnceLock::new() }
    }
    /// The whole name of a class, if only one is called so.
    pub fn full(&self, name: &str) -> Option<String> {
        let (outer, inner) = name.split_once('.').map_or((name, None), |(a, b)| (a, Some(b)));
        match self.files.get(outer)?.as_slice() {
            [(full, _)] => Some(inner.map_or(full.clone(), |i| format!("{full}.{i}"))),
            _ => None,
        }
    }
    /// All cards by their whole names, and where they are.
    pub fn cards(&self) -> impl Iterator<Item = &(String, PathBuf)> {
        self.cards.values()
    }
    pub fn card(&self, name: &str) -> Option<&String> {
        self.cards.get(name).map(|c| &c.0)
    }
    /// Whether another card uses what is in the file of this one: a class, or something that only the card's
    /// own class has. It would not find that in a definition. All cards are read for this, once.
    pub fn lends(&self, card: &str) -> bool {
        self.lent.get_or_init(|| {
            let cards: Vec<(&String, &PathBuf)> = self.cards.iter().map(|(n, c)| (n, &c.1)).collect();
            let seen = Mutex::new(vec![]);
            on_threads(&cards, &|(name, path)| {
                let one = Speaks::of(&disk::there(path));
                seen.lock().unwrap().extend(one.map(|s| (*name, path.parent(), s)));
            });
            let seen = seen.into_inner().unwrap();
            let letter = |p: &Option<&std::path::Path>| p.and_then(|p| p.file_name()).and_then(|n| n.to_str()).map(intern).unwrap_or(intern(""));
            let mut whose: HashMap<_, Vec<&String>> = HashMap::new();
            for (name, dir, s) in &seen {
                s.own.iter().for_each(|c| whose.entry((letter(dir), *c)).or_default().push(name));
            }
            let mut out = HashSet::new();
            for (name, dir, s) in &seen {
                for ((far, class), made) in &s.used {
                    let near = far.is_none() && !self.files.contains_key(class.str());
                    let Some(at) = far.or(near.then(|| letter(dir))) else { continue };
                    // A card that is only made is one from a definition too.
                    out.extend(whose.get(&(at, *class)).into_iter().flatten().filter(|o| *o != name && !(*made && o.as_str() == class.str())).map(|o| o.to_string()));
                }
            }
            out
        }).contains(card)
    }
    pub fn class(&self, name: &str) -> Option<Known> {
        if let Some(k) = self.seen.lock().unwrap().get(name) {
            return k.clone();
        }
        let found = match name.rsplit_once('.') {
            Some((outer, inner)) => self.class(outer).and_then(|k| {
                let c = k.0.inners.iter().find(|c| c.name.str() == inner)?.clone();
                Some(Arc::new((c, k.1.clone())))
            }),
            None => self.files.get(name).and_then(|v| match v.as_slice() {
                [(full, path)] => {
                    let f = file(full, path)?;
                    let names = Arc::new(Names::of(&f));
                    let (its, beside): (Vec<_>, Vec<_>) = f.classes.iter().map(|c| Arc::new((c.clone(), names.clone()))).partition(|k| k.0.name.str() == name);
                    self.beside.lock().unwrap().extend(beside);
                    its.into_iter().next()
                }
                _ => None,
            }),
        };
        // Another thread may have been faster, and then there is still only one of it.
        self.seen.lock().unwrap().entry(name.into()).or_insert(found).clone()
    }
    /// What a class extends and implements itself. What those do in turn is for whoever asks to go on to.
    fn supers(&self, name: &str) -> Vec<String> {
        let Some(k) = self.class(name) else { return vec![] };
        k.0.ext.iter().chain(&k.0.imps).map(|t| self.above(name, &k, t)).collect()
    }
    /// One of those, which is said where the class itself is: one inside of another can name what that one can.
    fn above(&self, name: &str, k: &Known, ty: &Ty) -> String {
        name.rsplit_once('.').map_or_else(|| k.1.class(ty.name.str()), |(outer, _)| self.within(outer, k, ty.name))
    }
    /// Whether one class is a kind of another, if that can be told.
    pub fn is(&self, name: &str, of: &str) -> Option<bool> {
        if name == of || of == "Object" {
            return Some(true);
        }
        // What is built on several is whatever one of them is.
        let any = |near: Vec<Option<bool>>| match near.contains(&Some(true)) {
            false if near.contains(&None) => None,
            any => Some(any),
        };
        if name.contains(ALSO) {
            return any(name.split(ALSO).map(|n| self.is(n, of)).collect());
        }
        // A class of the card's own, as a definition has it, and nobody says here what that is.
        if super::words::own(name) {
            return None;
        }
        // Nothing of Java's own is a kind of something of XMage's.
        if !self.files.contains_key(name) && !name.contains('.') && self.files.contains_key(of.split('.').next().unwrap()) {
            return Some(false);
        }
        let k = self.class(name)?;
        let near: Vec<Option<bool>> = k.0.ext.iter().chain(&k.0.imps).map(|t| self.is(&self.told(&k, t, self.above(name, &k, t))?, of)).collect();
        match k.0.kind {
            Kind::Enum => Some(near.contains(&Some(true))),
            _ => any(near),
        }
    }
    /// Whether what is built on a class has a method called so from it.
    pub fn has(&self, class: &str, method: &str) -> bool {
        !self.methods(class, method, None).is_empty()
    }
    /// Those methods, and only the ones that take that many things if that is said. For each, what class it is of and
    /// whether that is enough to call it. The nearest comes first.
    pub fn methods(&self, class: &str, method: &str, n: Option<usize>) -> Vec<(String, bool)> {
        let Some(k) = self.class(class) else { return vec![] };
        // What an interface has for itself stays there.
        let stays = |m: &Method| k.0.kind == Kind::Interface && m.mods & m::STATIC != 0;
        let here = k.0.methods.iter().filter(|m| m.name.str() == method && leaves(&k.0, m.mods) && !stays(m) && n.is_none_or(|n| takes_as_many(m, n)));
        let here = here.map(|m| (class.to_string(), m.mods & m::STATIC != 0));
        here.chain(self.supers(class).iter().flat_map(|s| self.methods(s, method, n))).collect()
    }
    /// The constants that what is built on a class has from it, each with the class that it is of.
    pub fn constants(&self, class: &str) -> HashMap<Sym, String> {
        let mut all: HashMap<_, _> = self.supers(class).iter().flat_map(|s| self.constants(s)).collect();
        for (k, f) in self.class(class).iter().flat_map(|k| k.0.fields.iter().map(move |f| (k, f))) {
            all.remove(&f.name);
            if leaves(&k.0, f.mods) && f.mods & m::STATIC != 0 {
                all.insert(f.name, class.to_string());
            }
        }
        all
    }
    /// Whether a class has a constructor that makes a copy: one for any card, or one for what is built on the class.
    pub fn can_copy(&self, class: &str, built_on: bool) -> bool {
        let may = |m: &Method| if built_on { m.mods & m::PRIVATE == 0 } else { m.mods & m::PUBLIC != 0 };
        self.class(class).is_some_and(|k| k.0.methods.iter().any(|m| m.name.str() == "<init>" && copies(&k.0, m) && may(m)))
    }
    /// Whether what is built on these has to say how it is copied.
    pub fn copies(&self, base: &str, also: &[String]) -> bool {
        std::iter::once(base).chain(also.iter().map(|a| a.as_str())).any(|c| self.has(c, "copy"))
    }
    /// Whether a class has a method called so that takes that many things, from wherever.
    pub fn knows(&self, class: &str, method: &str, n: usize) -> bool {
        let here = |k: Known| k.0.methods.iter().any(|m| m.name.str() == method && m.params.len() == n);
        self.class(class).is_some_and(here) || self.supers(class).iter().any(|s| self.knows(s, method, n))
    }
    /// Whether what is built on a class has such a field from it. What Java has besides XMage has none that anybody uses.
    pub fn holds(&self, class: &str, field: &str) -> bool {
        self.class(class).is_some_and(|k| match k.0.fields.iter().find(|f| f.name.str() == field) {
            Some(f) => leaves(&k.0, f.mods),
            None => self.supers(class).iter().any(|s| self.holds(s, field)),
        })
    }
    /// The classes that a class can name by themselves, or others with its name in front: those inside of it, and those
    /// that it has from what it is built on.
    pub fn inside(&self, class: &str) -> Arc<Inner> {
        if let Some(all) = self.inside.lock().unwrap().get(class) {
            return all.clone();
        }
        let mut all = Inner::new();
        if let Some(k) = self.class(class) {
            // One that is not for others hides what it has that name from, all the same.
            let near = |its: &Known| its.0.mods & m::PRIVATE == 0 && its.1.package == k.1.package;
            let seen = |c: &String| self.leaves(c) || self.class(c).is_some_and(|its| near(&its));
            for s in self.supers(class) {
                all.extend(self.inside(&s).iter().filter(|i| seen(i.1)).map(|(n, c)| (n.clone(), c.clone())));
            }
            all.extend(k.0.inners.iter().map(|i| (i.name.to_string(), format!("{class}.{}", i.name))));
        }
        let all = Arc::new(all);
        self.inside.lock().unwrap().insert(class.into(), all.clone());
        all
    }
    /// Those of them that what a card builds on the class has too.
    pub fn left(&self, class: &str) -> Inner {
        self.inside(class).iter().filter(|i| self.leaves(i.1)).map(|(n, c)| (n.clone(), c.clone())).collect()
    }
    /// All that the engine finds by such a name there. It does not ask what is private, however far up.
    pub fn found(&self, class: &str) -> Inner {
        let mut all: Inner = self.supers(class).iter().flat_map(|s| self.found(s)).collect();
        all.extend(self.inside(class).iter().map(|(n, c)| (n.clone(), c.clone())));
        all
    }
    /// Whether that is so for a class inside of another one.
    fn leaves(&self, class: &str) -> bool {
        class.rsplit_once('.').and_then(|(outer, _)| Some(leaves(&self.class(outer)?.0, self.class(class)?.0.mods))) == Some(true)
    }
    /// What something in a class means by the name of another one, which may be one inside of it.
    fn within(&self, class: &str, k: &Known, name: Sym) -> String {
        let n = k.1.class(name.str());
        if n.contains('.') || !n.starts_with(|c: char| c.is_ascii_uppercase()) {
            return n;
        }
        let mut of = Some(class);
        while let Some(c) = of {
            if let Some(c) = self.inside(c).get(&n) {
                return c.clone();
            }
            of = c.rsplit_once('.').map(|c| c.0);
        }
        n
    }
    /// The same for a type, whatever is known of it.
    fn named(&self, class: &str, k: &Known, ty: &Ty) -> String {
        self.within(class, k, ty.name) + &"[]".repeat(ty.dims as usize)
    }
    /// And if something is known of it, which is not so for a class that only the file it is in knows.
    fn typed(&self, class: &str, k: &Known, ty: &Ty) -> Option<String> {
        Some(self.told(k, ty, self.within(class, k, ty.name))? + &"[]".repeat(ty.dims as usize))
    }
    fn told(&self, k: &Known, ty: &Ty, class: String) -> Option<String> {
        (self.files.contains_key(&class) || class.contains('.') || !k.1.own.contains(&ty.name)).then_some(class)
    }
    /// What a method or constructor of a class calls these things when it is given them.
    pub fn params(&self, class: &str, method: &str, args: &[X]) -> Option<Params> {
        let k = self.class(class)?;
        let own = self.params_in(class, &k, method, args);
        own.or_else(|| if method == "<init>" { None } else { self.supers(class).iter().find_map(|s| self.params(s, method, args)) })
    }
    fn params_in(&self, class: &str, k: &Known, method: &str, args: &[X]) -> Option<Params> {
        let fits = |m: &Method, i: usize, a: &X| {
            let (ty, kind) = (&m.params[i.min(m.params.len() - 1)].1, self.type_of(a, &BTreeMap::new()));
            // Each of any number of things, or the array that they come in.
            let one = Ty { dims: ty.dims.saturating_sub(1), ..ty.clone() };
            m.tparams.contains(&ty.name) || self.fits(&kind, ty, class, k).0 || m.varargs && i + 1 >= m.params.len() && self.fits(&kind, &one, class, k).0
        };
        let takes = |m: &&Method| m.name.str() == method && takes_as_many(m, args.len()) && args.iter().enumerate().all(|(i, a)| fits(m, i, a));
        // Java takes one for any number of things last. Of several of those the shortest has room for all that the
        // others are given, so that there is one word, and nobody has to tell which of them is meant.
        let found = k.0.methods.iter().filter(takes).min_by_key(|m| m.varargs)?;
        let short = k.0.methods.iter().filter(|m| m.varargs && m.name == found.name).min_by_key(|m| m.params.len());
        Some(Params::of(short.filter(|_| found.varargs).unwrap_or(found)))
    }
    /// The same for a method of who knows what: of a class that cards have to do with. Any other says it only if
    /// nothing else calls them something else.
    pub fn params_anywhere(&self, method: &str, args: &[X]) -> Option<Params> {
        let of_file = |h: &&Has| h.name.as_ref().is_some_and(|n| *n == h.class.0.name.str());
        let all: Vec<(&Known, Params)> = self.anywhere(method).iter().filter(of_file).filter_map(|h| Some((&h.class, self.params_in(h.class.0.name.str(), &h.class, method, args)?))).collect();
        let central = |k: &Known| PLACES.iter().any(|p| self.class(p).is_some_and(|p| Arc::ptr_eq(&p, k)));
        let one = all.iter().find(|a| central(a.0)).or_else(|| all.first().filter(|f| all.iter().all(|a| a.1 == f.1)));
        one.map(|a| a.1.clone())
    }
    /// Whether anything has a method called so that takes that many things.
    pub fn known_anywhere(&self, method: &str, n: usize) -> bool {
        self.anywhere(method).iter().any(|h| h.class.0.methods.iter().any(|m| m.name.str() == method && takes_as_many(m, n)))
    }
    /// Whether there is an enum that has all of these values. That reads every class, once.
    pub fn are_values(&self, names: &[Sym]) -> bool {
        let all = self.enums.get_or_init(|| {
            let files: Vec<_> = self.files.values().flatten().collect();
            let all = Mutex::new(vec![]);
            on_threads(&files, &|(full, path)| {
                let its = file(full, path).map_or(vec![], |f| f.classes.iter().flat_map(|c| values(c)).collect());
                all.lock().unwrap().extend(its);
            });
            all.into_inner().unwrap()
        });
        all.iter().any(|e| names.iter().all(|n| e.contains(n)))
    }
    /// Reads every class, several at a time, for what has to look at them all.
    fn read_all(&self) {
        on_threads(&self.files.keys().collect::<Vec<_>>(), &|n| drop(self.class(n)));
    }
    /// All classes that have a method called so, but for those without a name.
    fn anywhere(&self, method: &str) -> &[Has] {
        let all = self.methods.get_or_init(|| {
            self.read_all();
            let mut names: Vec<&String> = self.files.keys().collect();
            names.sort_by_key(|n| (PLACES.iter().position(|p| p == n).unwrap_or(PLACES.len()), *n));
            let mut classes: Vec<(Option<String>, Known)> = names.into_iter().filter_map(|n| Some((Some(n.clone()), self.class(n)?))).collect();
            classes.extend(self.beside.lock().unwrap().iter().map(|k| (None, k.clone())));
            let mut all: HashMap<String, Vec<Has>> = HashMap::new();
            let mut i = 0;
            while let Some((path, k)) = classes.get(i).cloned() {
                let inner = |c: &Arc<ClassDecl>| (path.as_ref().map(|p| format!("{p}.{}", c.name)), Arc::new((c.clone(), k.1.clone())));
                classes.extend(k.0.inners.iter().map(inner));
                let on = || k.0.ext.iter().chain(&k.0.imps).map(|t| self.told(&k, t, self.above("", &k, t))).collect::<Option<Vec<_>>>();
                let name = path.or_else(|| Some(on()?.join(ALSO)));
                let its: HashSet<Sym> = k.0.methods.iter().map(|m| m.name).filter(|n| n.str() != "<init>").collect();
                its.into_iter().for_each(|n| all.entry(n.to_string()).or_default().push(Has { class: k.clone(), name: name.clone() }));
                i += 1;
            }
            all
        });
        all.get(method).map_or(&[], |v| v)
    }
    /// What the methods called so give that take so many things. If it is known what that is asked of, only those of
    /// the classes that it can be of. Nobody but another one of the class calls a private one.
    pub fn ends(&self, kind: Option<&str>, method: &str, n: usize, private: bool) -> Arc<Vec<Ends>> {
        let key = (kind.map(String::from), method.to_string(), n, private);
        if let Some(all) = self.ends.lock().unwrap().get(&key) {
            return all.clone();
        }
        let can = |h: &&Has| {
            let (Some(kind), Some(its)) = (kind, &h.name) else { return true };
            // Java's own classes have none that cards use, and nor has one of the card's that is built on nothing.
            let none = |kind: &str| !self.files.contains_key(kind.split('.').next().unwrap());
            kind.split(ALSO).any(|kind| !none(kind) && (self.is(kind, its) != Some(false) || self.is(its, kind) != Some(false)))
        };
        let mut all = vec![];
        for m in self.anywhere(method).iter().filter(can).flat_map(|h| &h.class.0.methods).filter(|m| m.name.str() == method && takes_as_many(m, n) && (private || m.mods & m::PRIVATE == 0)) {
            Ends::of(m).into_iter().for_each(|end| if !all.contains(&end) { all.push(end) });
        }
        let all = Arc::new(all);
        self.ends.lock().unwrap().insert(key, all.clone());
        all
    }
    /// What a method of a class gives, if all that could be meant give the same.
    fn gives(&self, class: &str, method: &str, args: &[X], own: &BTreeMap<String, String>) -> Option<String> {
        let mut all = vec![];
        let kinds = self.kinds(args, own);
        self.each_called(class, method, &(args, kinds), &mut all);
        let first = all.first()?.1.clone()?;
        all.iter().all(|m| m.1.as_ref() == Some(&first)).then_some(first)
    }
    /// What each method called so that can take these takes and gives, but for those that another one takes the
    /// place of.
    fn each_called(&self, class: &str, method: &str, args: &(&[X], Vec<Option<String>>), out: &mut Vec<(Vec<Ty>, Option<String>)>) {
        let Some(k) = self.class(class) else { return };
        // Java makes a thing of a number, if there is no other way.
        let any = |t: &Ty| t.dims == 0 && ["Object", "Number"].contains(&t.name.str());
        let fits = |m: &Method| m.varargs || m.params.iter().zip(&args.1).all(|((_, t), kind)| m.tparams.contains(&t.name) || any(t) || self.fits(kind, t, class, &k).0);
        for m in k.0.methods.iter().filter(|m| m.name.str() == method && takes_as_many(m, args.0.len()) && fits(m)) {
            let takes: Vec<Ty> = m.params.iter().map(|p| p.1).collect();
            if !out.iter().any(|o| o.0 == takes) {
                out.push((takes, self.given(class, &k, m, args.0)));
            }
        }
        // What only its own file knows could have another one.
        if k.0.ext.iter().chain(&k.0.imps).any(|t| self.told(&k, t, self.above(class, &k, t)).is_none()) {
            out.push((vec![], None));
        }
        self.supers(class).iter().for_each(|s| self.each_called(s, method, args, out));
    }
    /// What one method gives when it is given these.
    fn given(&self, class: &str, k: &Known, m: &Method, args: &[X]) -> Option<String> {
        let ret = m.ret.name;
        if !m.tparams.contains(&ret) {
            return if k.0.tparams.contains(&ret) { None } else { self.typed(class, k, &m.ret) };
        }
        // `T` is whatever it is given, and only `<T> T get(Class<T> type)` says what.
        if m.ret.dims > 0 || m.tparams.len() > 1 || m.params.iter().any(|p| p.1.name == ret) {
            return None;
        }
        m.params.iter().zip(args).find_map(|((_, t), a)| match a {
            X::Of(c) if t.name.str() == "Class" => Some(c.clone()),
            _ => None,
        })
    }
    /// What a constructor that calls these things so is given where a shorter one of the class does not ask.
    pub fn usual(&self, class: &str, called: &[String]) -> Vec<Option<X>> {
        let (Some(k), n) = (self.class(class), called.len()) else { return vec![] };
        let makers = || k.0.methods.iter().filter(|m| m.name.str() == "<init>" && !m.varargs);
        let whose: Vec<&Method> = makers().filter(|m| m.params.iter().map(|p| snake(p.0.str())).eq(called.iter().cloned())).collect();
        let mut found: Vec<Vec<X>> = vec![vec![]; n];
        for m in makers().filter(|m| m.params.len() < n) {
            let own = m.params.iter().map(|(n, t)| (n.to_string(), self.named(class, &k, t))).collect();
            let args = m.params.iter().map(|p| X::Var(p.0.to_string())).collect();
            let Some(v) = Some(self.whole(class, args, &own)).filter(|v| v.len() == n) else { continue };
            // Another one that takes as many has nothing to say about this one.
            let fits = |m: &&Method| m.params.iter().zip(&v).all(|(p, x)| self.fits(&self.type_of(x, &own), &p.1, class, &k).0);
            if !whose.iter().any(fits) {
                continue;
            }
            for (i, x) in v.into_iter().enumerate() {
                let mut fixed = true;
                x.walk(&mut |x| fixed &= !matches!(x, X::Var(_) | X::Fn(..)));
                if fixed {
                    found[i].push(x);
                }
            }
        }
        let most = |v: Vec<X>| {
            let times = |x: &X| v.iter().filter(|y| *y == x).count();
            let most = v.iter().map(times).max()?;
            v.iter().find(|x| times(x) == most).cloned()
        };
        found.into_iter().map(most).collect()
    }
    /// What kind of thing an expression is, if it is one that can be told from outside.
    pub fn type_of(&self, x: &X, own: &BTreeMap<String, String>) -> Option<String> {
        Some(match x {
            X::Bool(_) => "boolean".into(),
            X::Int(_) => "int".into(),
            X::Long(_) => "long".into(),
            X::Dbl(_) => "double".into(),
            X::Char(_) => "char".into(),
            X::Str(_) => "String".into(),
            X::Null => "null".into(),
            X::Of(_) => "Class".into(),
            X::New(c, _) | X::As(c, _) => c.clone(),
            X::With(a, _) => return self.type_of(a, own),
            X::Bin(o, ..) if ["==", "!=", "<", ">", "<=", ">=", "&&", "||"].contains(&o.as_str()) => "boolean".into(),
            X::Bin(o, a, b) if ["+", "-", "*", "/", "%"].contains(&o.as_str()) => {
                let both = [self.type_of(a, own), self.type_of(b, own)];
                if o == "+" && both.iter().flatten().any(|t| t == "String") {
                    return Some("String".into());
                }
                let [a, b] = both;
                greater(&[a?, b?])?
            }
            X::If(_, a, b) => return self.type_of(a, own).filter(|t| self.type_of(b, own).as_ref() == Some(t)),
            X::Un(o, a) => match o.as_str() {
                "!" => "boolean".into(),
                _ => greater(&[self.type_of(a, own)?])?,
            },
            X::Var(n) => own.get(n)?.clone(),
            X::Hole(n) => own.get(&format!("${n}"))?.clone(),
            X::Obj(i) => own.get(&format!("#{i}"))?.clone(),
            // The one value of an enum of the card's own.
            X::Class(c) => own.get(&format!("@{c}"))?.clone(),
            X::Get(c, n) => {
                let X::Class(c) = &**c else { return None };
                if let Some(ty) = own.get(&format!("{c}.{n}")) {
                    return Some(ty.clone());
                }
                let k = self.class(c)?;
                match k.0.consts.iter().any(|e| e.name.str() == n) {
                    true => c.clone(),
                    false => self.typed(c, &k, &k.0.fields.iter().find(|f| f.name.str() == n)?.ty)?,
                }
            }
            X::Call(c, n, v) => {
                let of = if let X::Class(c) = &**c { c.clone() } else { self.type_of(c, own)? };
                return self.gives(&of, n, v, own);
            }
            _ => return None,
        })
    }
    /// What kinds of things a method is given. What a class of the card's own is built on can be told from others, and
    /// the class itself cannot.
    fn kinds(&self, args: &[X], own: &BTreeMap<String, String>) -> Vec<Option<String>> {
        let known = |t: String| match own.get(&format!("@{}", t.trim_end_matches("[]"))) {
            Some(on) => on.clone() + &"[]".repeat(t.matches("[]").count()),
            None => t,
        };
        args.iter().map(|a| self.type_of(a, own).map(known)).collect()
    }
    /// Whether a parameter of this type takes that kind of thing. What cannot be told is taken for yes, and not sure.
    fn fits(&self, kind: &Option<String>, ty: &Ty, class: &str, k: &Known) -> (bool, bool) {
        let (want, own) = (self.within(class, k, ty.name), &k.0.tparams);
        let small = ["int", "boolean", "long", "double", "char"].contains(&want.as_str()) && ty.dims == 0;
        let Some(kind) = kind else { return (true, false) };
        let (kind, dims) = (kind.trim_end_matches("[]"), kind.matches("[]").count());
        match kind {
            _ if own.contains(&ty.name) => (!small, true),
            "null" => (!small, true),
            _ if dims != ty.dims as usize => (dims > ty.dims as usize && want == "Object", true),
            _ if dims > 0 => self.is(kind, &want).map_or((true, false), |b| (b, true)),
            "int" => (["int", "Integer", "long", "double"].contains(&want.as_str()), true),
            "boolean" => (["boolean", "Boolean"].contains(&want.as_str()), true),
            "Class" => (["Class", "Object"].contains(&want.as_str()), true),
            // Java makes a number of `Integer`, or a greater one, by itself.
            "long" | "double" | "char" | "Integer" | "Boolean" if small => (true, *kind == want),
            _ if small => (false, true),
            _ => self.is(kind, &want).map_or((true, false), |b| (b, true)),
        }
    }
    /// Whether something can be written where one of this type is used: there nothing says any more what kind of number
    /// it was made. Where nobody knows what it is, `open` is the answer for an `int` and for what Java can make of a
    /// number. Anything else can be written there then, but for the other kinds of numbers.
    pub fn stays(&self, ty: &str, x: &X, own: &BTreeMap<String, String>, open: bool) -> bool {
        const NUMBERS: [&str; 7] = ["int", "long", "double", "char", "float", "short", "byte"];
        // What Java can make of one of those.
        const BOXES: [&str; 11] = ["Object", "Number", "Comparable", "Serializable", "Integer", "Long", "Double", "Character", "Float", "Short", "Byte"];
        // With each of the two that it can be.
        fn each(x: &X, is: &dyn Fn(&X) -> bool) -> bool {
            is(x) && if let X::If(_, a, b) = x { each(a, is) && each(b, is) } else { true }
        }
        let kind = |x: &X| self.type_of(x, own);
        match ty {
            // That is what comes out of anything that is reckoned, if it can be given as one.
            "int" => each(x, &|x| kind(x).map_or(open || matches!(x, X::Bin(..) | X::Un(..)), |k| k == "int")),
            "long" | "double" | "char" => kind(x).is_some_and(|k| k == ty),
            "float" | "short" | "byte" => false,
            // Anything but a number that Java would make a thing of.
            _ => each(x, &|x| kind(x).map_or(open || !BOXES.contains(&ty), |k| !NUMBERS.contains(&k.as_str()))),
        }
    }
    /// The constructor that `new class(args)` calls, if there is no doubt about it.
    fn constructor<'a>(&self, class: &str, k: &'a Known, args: &[X], own: &BTreeMap<String, String>) -> Option<&'a Method> {
        let kinds = self.kinds(args, own);
        let mut can: Vec<(&Method, bool)> = vec![];
        // Most that make a copy are not for a card to call, and what a word is given is never what one of the others
        // makes a copy of.
        let copies = |m: &Method| copies(&k.0, m) && (m.mods & m::PUBLIC == 0 || matches!(args, [X::Hole(_)]));
        for m in k.0.methods.iter().filter(|m| m.name.str() == "<init>" && !m.varargs && m.params.len() == args.len() && !copies(m)) {
            let fits: Vec<(bool, bool)> = m.params.iter().zip(&kinds).map(|((_, t), kind)| self.fits(kind, t, class, k)).collect();
            if fits.iter().all(|f| f.0) {
                can.push((m, fits.iter().all(|f| f.1)));
            }
        }
        // One that takes any number of things is meant if no other one can be.
        let any = k.0.methods.iter().any(|m| m.name.str() == "<init>" && m.varargs && takes_as_many(m, args.len()));
        match can.as_slice() {
            [(m, sure)] if *sure || !any => Some(m),
            // The one whose parameters all fit those of the others.
            many if many.iter().all(|c| c.1) => {
                let nearer = |a: &Method, b: &Method| {
                    a.params.iter().zip(&b.params).all(|((_, s), (_, t))| s == t || self.is(&self.within(class, k, s.name), &self.within(class, k, t.name)) == Some(true))
                };
                many.iter().find(|(m, _)| many.iter().all(|(o, _)| nearer(m, o))).map(|c| c.0)
            }
            _ => None,
        }
    }
    /// `new class(args)`, written out: if its constructor only calls another one of the class, what that is given.
    pub fn whole(&self, class: &str, mut args: Vec<X>, own: &BTreeMap<String, String>) -> Vec<X> {
        let Some(k) = self.class(class) else { return args };
        let simple = |x: &X| matches!(x, X::Null | X::Bool(_) | X::Int(_) | X::Str(_) | X::Get(..));
        let mut next = self.constructor(class, &k, &args, own);
        for _ in 0..12 {
            let stay = |m: &&Method| {
                m.params.iter().zip(&args).all(|((_, t), a)| {
                    let ty = self.named(class, &k, t);
                    // Nothing is worked out on the way, where it would matter that an `Integer` is a thing.
                    self.stays(&ty, a, own, true) || ty == "int" && self.type_of(a, own).is_some_and(|k| k == "Integer")
                })
            };
            let Some(m) = next.filter(stay) else { break };
            let Some(on) = self.hands(class, &k, m) else { break };
            let Some(all) = handed_on(m, &on.0, &args, &simple) else { break };
            // Java chooses the next one by what this one says that it is given, and not by what that is here. Where nobody
            // knows what it is, this goes on: or a word would stand for less once its class has one constructor more.
            next = self.constructor(class, &k, &all, own);
            if on.1.zip(next).is_some_and(|(on, next)| on != next.at.0) {
                break;
            }
            args = all;
        }
        args
    }
    /// What kinds of things a constructor says that it is given.
    fn says(&self, class: &str, k: &Known, m: &Method) -> BTreeMap<String, String> {
        m.params.iter().map(|(n, t)| (format!("?{n}"), self.named(class, k, t))).collect()
    }
    /// What a constructor hands on to another one of its class, if that is all it does and nothing is asked for that.
    /// What it is given itself goes by `?` and its name there.
    fn hands(&self, class: &str, k: &Known, m: &Method) -> Option<Arc<Hands>> {
        let key = (class.to_string(), m.at.0);
        if let Some(all) = self.hands.lock().unwrap().get(&key) {
            return all.clone();
        }
        let read = || {
            let given = handed(m)?;
            let mut names = super::read::Scope::new(k.1.clone(), Some(self));
            // What is nearer comes first.
            let mut of = Some(class);
            while let Some(c) = of {
                self.inside(c).iter().for_each(|(n, c)| _ = names.near.entry(n.clone()).or_insert(c.clone()));
                of = c.rsplit_once('.').map(|c| c.0);
            }
            names.consts = k.0.fields.iter().filter(|f| f.mods & m::STATIC != 0).map(|f| (f.name, class.to_string())).collect();
            m.params.iter().for_each(|(n, _)| names.bind(*n, &format!("?{n}")));
            let given = given.iter().map(|g| super::read::expr(g, &mut names)).collect::<R<Vec<X>>>().ok()?;
            let mut plain = true;
            given.iter().for_each(|g| {
                g.walk(&mut |x| plain &= match x {
                    X::Call(c, n, _) => **c == X::Class("StaticValue".into()) && n == "get",
                    X::Var(n) => n.starts_with('?'),
                    x => matches!(x, X::Null | X::Bool(_) | X::Int(_) | X::Str(_) | X::Class(_) | X::Get(..) | X::New(..)),
                })
            });
            // What comes along is written out as well.
            fn long(lib: &Lib, x: X, says: &BTreeMap<String, String>) -> R<X> {
                Ok(match x.each(&mut |x| long(lib, x, says))? {
                    X::New(c, v) => X::New(c.clone(), lib.whole(&c, v, says)),
                    x => x,
                })
            }
            let says = self.says(class, k, m);
            if !plain {
                return None;
            }
            let given = given.into_iter().map(|g| long(self, g, &says)).collect::<R<Vec<X>>>().ok()?;
            let to = self.constructor(class, k, &given, &says).map(|m| m.at.0);
            Some(Arc::new((given, to)))
        };
        let all = read();
        self.hands.lock().unwrap().insert(key, all.clone());
        all
    }
}
