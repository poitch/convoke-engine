//! Words for what has none yet. The tool writes these itself, named after XMage's own, so that a new class or
//! method does not keep a card from being converted. A better word that somebody writes takes their place.
use super::java::text as java;
use super::lib::{Lib, Params};
use super::text;
use super::tree::*;
use super::words::{camel, Words};
use crate::java::ast::Kind;
use std::collections::{BTreeMap, BTreeSet};

/// `drawCard`, `DrawCard` and `DRAW_CARD` as `draw_card`.
pub fn snake(n: &str) -> String {
    let c: Vec<char> = n.chars().collect();
    let mut out = String::new();
    for (i, x) in c.iter().enumerate() {
        let starts = x.is_ascii_uppercase() && i > 0 && (c[i - 1].is_ascii_lowercase() || c[i - 1].is_ascii_digit() || c[i - 1].is_ascii_uppercase() && c.get(i + 1).is_some_and(|c| c.is_ascii_lowercase()));
        if starts && !out.ends_with('_') {
            out.push('_');
        }
        out.push(if x.is_ascii_alphanumeric() { x.to_ascii_lowercase() } else { '_' });
    }
    out
}

/// What was seen in one place of something: it decides what belongs there.
#[derive(Default)]
struct Seen {
    enums: BTreeSet<String>,
    /// A number made into a value, and a bare one.
    value: bool,
    int: bool,
    other: bool,
}
impl Seen {
    fn with(mut self, o: &Seen) -> Seen {
        self.enums.extend(o.enums.iter().cloned());
        (self.value, self.int, self.other) = (self.value || o.value, self.int || o.int, self.other || o.other);
        self
    }
    /// What a word that is given this says that it takes.
    fn kind(&self, kinds: &BTreeMap<String, String>) -> String {
        match self.enums.iter().next().and_then(|e| kinds.get(e)) {
            Some(e) if self.enums.len() == 1 && !self.other && !self.value => e.clone(),
            _ if self.value && !self.int => "value".into(),
            _ => String::new(),
        }
    }
    fn see(&mut self, x: &X) {
        match x {
            X::Get(c, _) if matches!(**c, X::Class(_)) => {
                let X::Class(c) = &**c else { unreachable!() };
                self.enums.insert(c.clone());
            }
            x if x.number().is_some() => self.value = true,
            X::Int(_) => (self.int, self.other) = (true, true),
            X::New(..) | X::Str(_) | X::Bool(_) => self.other = true,
            _ => {}
        }
    }
}
struct Need {
    /// `word`, `dot` and so on, and its Java with a hole for everything that can differ.
    sort: &'static str,
    java: X,
    /// What it could be called, the best first.
    names: Vec<String>,
    /// What its parameters are called, since Java can have several methods for it: how often, and what they were
    /// given then.
    params: BTreeMap<Vec<String>, (usize, Vec<Seen>)>,
    /// Which of them are a list of all that are left.
    lists: Vec<usize>,
}
impl Need {
    /// Of several names for what it is given, those that were seen most.
    fn called(&self) -> (&Vec<String>, &Vec<Seen>) {
        let (names, (_, seen)) = self.params.iter().max_by_key(|(names, (n, _))| (*n, std::cmp::Reverse(*names))).unwrap();
        (names, seen)
    }
}
#[derive(Default)]
pub struct Needs {
    rows: BTreeMap<(usize, String), Need>,
    enums: BTreeSet<String>,
    types: BTreeSet<String>,
    ons: BTreeSet<String>,
    /// What there is no way to name.
    pub not: BTreeSet<String>,
}
const HOLES: &str = "$$";

impl Needs {
    /// Takes in something that had no word.
    pub fn add(&mut self, lib: &Lib, x: &X) {
        let (sort, x) = match x {
            X::With(x, _) => ("make", &**x),
            X::Of(t) => {
                self.types.insert(t.clone());
                return;
            }
            X::Is(_, m) => {
                self.ons.insert(m.clone());
                return;
            }
            x => ("word", x),
        };
        let mut to = Given::default();
        let (sort, java, names) = match x {
            X::New(c, v) => (sort, X::New(c.clone(), to.holes(lib.params(c, "<init>", v), v)), vec![snake(c)]),
            X::Array(c, v) => ("word", X::Array(c.clone(), to.holes(Some(Params { names: vec!["of".into()], rest: true }), v)), vec![snake(c) + "_array"]),
            X::Get(c, n) if matches!(**c, X::Class(_)) => {
                let X::Class(c) = &**c else { unreachable!() };
                let of = lib.class(c);
                // The only one is a thing like any other, unless it is called like a class.
                if of.as_ref().is_some_and(|k| k.0.kind == Kind::Enum && k.0.consts.iter().any(|e| e.name.str() == n) && (k.0.consts.len() > 1 || camel(n))) {
                    self.enums.insert(c.clone());
                    return;
                }
                let names = match n.as_str() {
                    "instance" => vec![snake(c)],
                    n if c == "StaticFilters" => vec![snake(n)],
                    n => vec![format!("{}_{}", snake(c), snake(n))],
                };
                ("word", x.clone(), names)
            }
            X::Call(c, n, v) if matches!(**c, X::Class(_)) && !v.contains(&X::var("$")) => {
                let X::Class(k) = &**c else { unreachable!() };
                let name = if n == "getInstance" { snake(k) } else { format!("{}_{}", snake(k), snake(n)) };
                ("word", X::Call(c.clone(), n.clone(), to.holes(lib.params(k, n, v), v)), vec![name])
            }
            X::Ref(c, n) if matches!(**c, X::Class(_)) => {
                let X::Class(k) = &**c else { unreachable!() };
                ("word", x.clone(), vec![format!("its_{}", bare(n)), format!("its_{}_{}", snake(k), bare(n))])
            }
            X::Ref(_, n) => ("dot", X::Ref(Box::new(X::var("$")), n.clone()), vec![format!("to_{}", snake(n))]),
            X::Call(..) | X::Get(..) | X::Set(..) if super::words::said_of(x) == Some(&X::var("$")) => {
                // Something done to what is being made, by the whole way there.
                let mut way = vec![];
                let java = along(lib, x, &mut to, &mut way);
                for i in 0..to.params.len() {
                    while to.params[..i].contains(&to.params[i]) {
                        to.params[i] = format!("{}_{}", to.params[i], i + 1);
                    }
                }
                ("mod -", java, vec![way.join("_")])
            }
            X::Call(_, n, v) => ("dot", X::Call(Box::new(X::var("$")), n.clone(), to.holes(lib.params_anywhere(n, v), v)), vec![bare(n), snake(n)]),
            X::Get(_, n) => ("dot", X::Get(Box::new(X::var("$")), n.clone()), vec![snake(n), format!("its_{}", snake(n))]),
            x => {
                self.not.insert(super::java::brief(x));
                return;
            }
        };
        let key = (to.params.len(), format!("{sort} {}", self::java(&java)));
        let need = self.rows.entry(key).or_insert_with(|| Need { sort, java, names, params: Default::default(), lists: to.lists });
        let (n, (times, seen)) = (to.params.len(), need.params.entry(to.params).or_default());
        *times += 1;
        seen.resize_with(n, Seen::default);
        to.args.iter().for_each(|(i, a)| seen[*i].see(a));
    }

    /// Takes in what others need.
    pub fn join(&mut self, o: Needs) {
        for (key, need) in o.rows {
            let params = match self.rows.get_mut(&key) {
                Some(there) => &mut there.params,
                None => {
                    self.rows.insert(key, need);
                    continue;
                }
            };
            for (names, (times, seen)) in need.params {
                let there = params.entry(names).or_default();
                there.0 += times;
                there.1.resize_with(seen.len(), Seen::default);
                there.1.iter_mut().zip(&seen).for_each(|(a, b)| *a = std::mem::take(a).with(b));
            }
        }
        self.enums.extend(o.enums);
        self.types.extend(o.types);
        self.ons.extend(o.ons);
        self.not.extend(o.not);
    }

    /// The rows, each with a name that nothing else has.
    pub fn rows(self, lib: &Lib, w: &Words) -> Vec<String> {
        let mut names = Taken { w, new: Default::default() };
        let mut out = vec![];
        let mut kinds: BTreeMap<String, String> = w.enums.iter().map(|e| (e.java.clone(), e.word.clone())).collect();
        for c in self.enums {
            let Some(k) = lib.class(&c) else { continue };
            // One that has a row gets another one, with what has come since.
            let old = w.enums.iter().find(|e| e.java == c);
            let word = old.map_or_else(|| names.take(2, &[snake(c.rsplit('.').next().unwrap()), snake(&c)]), |e| e.word.clone());
            let has = |is: &dyn Fn(&(String, String)) -> bool| old.is_some_and(|e| e.values.iter().any(is));
            let there = |v: &str| has(&|o| o.0 == snake(v));
            // One can have had a word of its own, from when it was the only one.
            let word_for = |v: &str| w.has(&X::Get(Box::new(X::Class(c.clone())), v.into()));
            let all: Vec<&str> = k.0.consts.iter().map(|e| e.name.str()).filter(|v| !has(&|o| o.1 == *v) && !word_for(v)).collect();
            let shapes: BTreeSet<String> = all.iter().map(|v| snake(v)).collect();
            let value = |v: &str| match (shapes.len() == all.len() && !there(v) && !NOT.contains(&snake(v).as_str()), snake(v)) {
                (false, _) => format!("{v}={v}"),
                (_, s) if s.to_uppercase() == *v => s,
                (_, s) => format!("{s}={v}"),
            };
            out.push(format!("enum {word} = {c}: {}", all.iter().map(|v| value(v)).collect::<Vec<_>>().join(" ")));
            kinds.insert(c, word);
        }
        for t in self.types {
            // An enum's word is good for its type too.
            if !kinds.contains_key(&t) {
                out.push(format!("type {} = {t}", names.take(2, &[snake(&t)])));
            }
        }
        for m in self.ons {
            let (_, call) = m.split_once(' ').unwrap_or(("", &m));
            let (name, types) = call.trim_end_matches(')').split_once('(').unwrap_or((call, ""));
            let types: Vec<&str> = types.split(", ").filter(|t| !t.is_empty()).collect();
            let mut params: Vec<String> = vec![];
            for t in &types {
                let t = &t.trim_end_matches("...");
                let mut n = match *t {
                    "Ability" => "source".into(),
                    "GameEvent" => "event".into(),
                    "UUID" => "id".into(),
                    "int" | "boolean" | "String" => format!("the_{}", snake(t)),
                    t => snake(t),
                };
                if names.has(0, &n) || kinds.values().any(|k| *k == n) {
                    n = format!("the_{n}");
                }
                let same = params.iter().filter(|p| p.trim_end_matches(|c: char| c.is_ascii_digit()) == n).count();
                params.push(if same == 0 { n } else { format!("{n}{}", same + 1) });
            }
            let long = types.iter().map(|t| snake(t.trim_end_matches("..."))).collect::<Vec<_>>().join("_");
            let word = names.take(3, &[bare(name), snake(name), format!("{}_{long}", snake(name))]);
            names.new[0].extend(params.iter().cloned());
            out.push(format!("on {word}({}) = {m}", params.join(", ")));
        }
        let mut rows: Vec<(usize, Need)> = self.rows.into_iter().map(|((n, _), r)| (n, r)).collect();
        // What is used by itself has its name before what a card's own classes are built on.
        let order = |(n, r): &(usize, Need)| (r.names.clone(), r.lists.len(), *n, r.sort == "make");
        rows.sort_by_cached_key(order);
        let mut done: Vec<(String, Need, Vec<String>)> = vec![];
        for (n, r) in rows {
            let space = match r.sort {
                "dot" => 1,
                "mod -" => 4,
                _ => 0,
            };
            let first = r.names[0].clone();
            let all = (!r.lists.is_empty()).then(|| format!("{first}_all"));
            let word = names.take(space, &[r.names.clone(), all.into_iter().collect(), vec![format!("{first}_{n}")]].concat());
            // It has to go for all that it is given, and to be true of those that it has its names from.
            let types = r.called().1.iter().enumerate().map(|(i, seen)| {
                let all = r.params.values().fold(Seen::default(), |all, p| all.with(&p.1[i])).kind(&kinds);
                if seen.enums.is_empty() && !seen.value { String::new() } else { all }
            });
            let types = types.collect();
            done.push((word, r, types));
        }
        // What is usual is said in words too, and those may be among the new ones.
        let row = |(word, r, kinds): &(String, Need, Vec<String>), all: Option<&Words>| {
            let called = r.called().0;
            // What is usual for each, if XMage has a shorter way to say it.
            let usual = match &r.java {
                X::New(c, _) if r.lists.is_empty() && all.is_some() => lib.usual(c, called),
                _ => vec![],
            };
            let params: Vec<String> = (0..called.len())
                .map(|i| {
                    let list = r.lists.contains(&i);
                    let kind = match kinds[i].as_str() {
                        // In a list a number does not stand for a value by itself.
                        "value" if list => String::new(),
                        k if list && !k.is_empty() => format!("[{k}]"),
                        k => k.into(),
                    };
                    let usual = all.zip(usual.get(i).cloned().flatten()).and_then(|(w, x)| match x.number() {
                        Some(n) if kind == "value" => Some(text::say(w, n, "", 0)),
                        _ => Some(text::say(w, &w.say(x).ok()?, &kind, 0)),
                    });
                    let kind = if kind.is_empty() { kind } else { format!(": {kind}") };
                    format!("{}{kind}{}", called[i], usual.map_or(String::new(), |u| format!(" = {u}")))
                })
                .collect();
            let left = if params.is_empty() { word.clone() } else { format!("{word}({})", params.join(", ")) };
            let named = named(r.java.clone(), called);
            format!("{} {left} = {}", r.sort, java(&named))
        };
        let plain: Vec<String> = out.iter().cloned().chain(done.iter().map(|d| row(d, None))).collect();
        let whole = w.with(&plain.join("\n"));
        if let Err(e) = &whole {
            eprintln!("the new words do not go together: {e}");
        }
        out.extend(done.iter().map(|d| row(d, whole.as_ref().ok())));
        out
    }
}
/// What a word is given: its parameters, and what was seen for each.
#[derive(Default)]
struct Given {
    params: Vec<String>,
    args: Vec<(usize, X)>,
    lists: Vec<usize>,
}
impl Given {
    /// Holes for what a method is given, but for `$`. All that it takes in a list is one hole.
    fn holes(&mut self, its: Option<Params>, v: &[X]) -> Vec<X> {
        let plain = || Params { names: (0..v.len()).map(|i| if v.len() == 1 { "x".into() } else { format!("x{}", i + 1) }).collect(), rest: false };
        // What something is done to cannot be somewhere in a list.
        let its = its.filter(|p| !p.rest || !v[p.names.len() - 1..].contains(&X::var("$"))).unwrap_or_else(plain);
        let last = its.names.len().wrapping_sub(1);
        let mut out = vec![];
        for (i, name) in its.names.iter().enumerate() {
            let (rest, at) = (its.rest && i == last, self.params.len());
            if !rest && v[i] == X::var("$") {
                out.push(X::var("$"));
                continue;
            }
            self.params.push(snake(name));
            self.args.extend(if rest { &v[i..] } else { &v[i..=i] }.iter().map(|x| (at, x.clone())));
            if rest {
                self.lists.push(at);
            }
            out.push(if rest { X::Rest(at.to_string()) } else { X::Hole(at.to_string()) });
        }
        out
    }
}
/// `getName` as `name`.
fn bare(n: &str) -> String {
    match n.strip_prefix("get").filter(|r| r.starts_with(|c: char| c.is_ascii_uppercase())) {
        Some(rest) => snake(rest),
        None => snake(n),
    }
}
/// The way from what is being made to what is done to it, with holes for all that is given on the way.
fn along(lib: &Lib, x: &X, to: &mut Given, way: &mut Vec<String>) -> X {
    match x {
        X::Get(on, n) => {
            let on = along(lib, on, to, way);
            way.push(snake(n));
            X::Get(Box::new(on), n.clone())
        }
        X::Call(c, n, v) if matches!(**c, X::Class(_)) => {
            let X::Class(k) = &**c else { unreachable!() };
            way.extend([snake(k), snake(n)]);
            X::Call(c.clone(), n.clone(), to.holes(lib.params(k, n, v), v))
        }
        X::Call(on, n, v) => {
            let on = along(lib, on, to, way);
            way.push(bare(n));
            X::Call(Box::new(on), n.clone(), to.holes(lib.params_anywhere(n, v), v))
        }
        X::As(t, on) => X::As(t.clone(), Box::new(along(lib, on, to, way))),
        X::Set(o, l, r) => {
            let l = along(lib, l, to, way);
            let r = to.holes(Some(Params { names: vec!["to".into()], rest: false }), std::slice::from_ref(r));
            X::Set(o.clone(), Box::new(l), Box::new(r.into_iter().next().unwrap()))
        }
        x => x.clone(),
    }
}
/// The numbered holes under their names.
fn named(x: X, params: &[String]) -> X {
    let at = |i: &str| params[i.parse::<usize>().unwrap()].clone();
    match x {
        X::Hole(i) => X::Var(format!("${}", at(&i))),
        X::Rest(i) => X::Var(format!("{HOLES}{}", at(&i))),
        x => x.each(&mut |x| Ok(named(x, params))).unwrap(),
    }
}

/// Words that mean something by themselves in a definition.
pub const NOT: &[&str] = &["a", "again", "also", "and", "as", "break", "card", "case", "copied", "copying", "else", "for", "from", "give", "if", "in", "is", "itself", "let", "making", "next", "no", "no_copy", "not", "nothing", "old", "on", "or", "otherwise", "own_copy", "single", "super", "switch", "then", "this", "throw", "type", "while", "with", "yes"];
/// Whether a word could be taken for something else.
pub fn unfit(n: &str) -> bool {
    let letter = n.len() == 1 || n[1..].bytes().all(|b| b.is_ascii_digit());
    letter || super::words::mine(n) || super::words::own(n) || super::words::shared(n) || NOT.contains(&n) || n.starts_with(|c: char| c.is_ascii_digit())
}
struct Taken<'a> {
    w: &'a Words,
    /// Free words, those said of something, enums and types, what the rules call, and what is done to something
    /// that is being made.
    new: [BTreeSet<String>; 5],
}
impl Taken<'_> {
    fn has(&self, space: usize, n: &str) -> bool {
        let w = self.w;
        let there = match space {
            // A free word must not be called like something a method is given, nor like an enum.
            0 => w.free(n).is_some() || w.kind(n).is_some() || w.ons.iter().any(|o| o.params.iter().any(|p| p == n)) || self.new[2].contains(n),
            1 => w.said(n).is_some(),
            2 => w.kind(n).is_some() || w.types.iter().any(|t| t.0 == n) || w.free(n).is_some() || w.ons.iter().any(|o| o.params.iter().any(|p| p == n)),
            3 => w.ons.iter().any(|o| o.word == n),
            _ => w.done(n).is_some(),
        };
        there || self.new[space].contains(n)
    }
    fn take(&mut self, space: usize, names: &[String]) -> String {
        // Whatever is wrong with a name by itself, it is good with something before it.
        let last = names.last().unwrap();
        let more = (2..).map(|i| format!("the_{last}_{i}"));
        let n = names.iter().cloned().chain([format!("the_{last}")]).chain(more).find(|n| !unfit(n) && !self.has(space, n)).unwrap();
        self.new[space].insert(n.clone());
        n
    }
}

/// The rows of a file, enums first, since the others speak of them. New ones come after those of their sort that
/// were there, which keeps the old ones in use (`Words::near`).
pub fn sorted(mut rows: Vec<String>) -> String {
    const ORDER: &[(&str, &str)] = &[("enum", "Values"), ("type", "Types"), ("on", "What the rules ask of a card's own parts"), ("make", "What a card's own parts are built on"), ("mod", "What is done to something while it is made"), ("word", "Things"), ("dot", "What can be asked and done in a game")];
    let at = |r: &str| ORDER.iter().position(|o| r.starts_with(o.0)).unwrap_or(ORDER.len());
    rows.sort_by_key(|r| at(r));
    let mut out = String::from("# Words that the tool made up, after what XMage calls these things. `convert --add` puts in what is missing,\n# and never changes what is here. Where two that begin with the same word (`word`, `dot` and so on) stand for the\n# same, the first is used: keep their order.\n# Write a better one in words.txt and take the one here out.\n");
    let mut last = usize::MAX;
    for r in rows {
        if at(&r) != last {
            last = at(&r);
            out += &format!("\n= {}\n\n", ORDER[last].1);
        }
        out += &r;
        out.push('\n');
    }
    out
}
