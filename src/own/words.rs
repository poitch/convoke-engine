//! The table of our words, and going from Java to them and back.
use super::lib::{Lib, Names};
use super::read;
use super::tree::*;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sort {
    /// What a class of a card's own is built on.
    Make,
    Word,
    /// Said of something: `a.word(...)`.
    Dot,
    /// Done to something while it is made. Those of a lower number are written first, but for `STAYS`.
    Mod(u8),
    /// A part of something that is there with it.
    Sub(u8),
}
/// Written `-` in the table: nobody has said that it can change places with what is done before and after it.
pub const STAYS: u8 = u8::MAX;
#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    /// One of our enums, `value`, `mana`, or nothing. In brackets for a list.
    pub kind: String,
    pub usual: Option<X>,
}
#[derive(Clone, Debug)]
pub struct Row {
    pub sort: Sort,
    pub word: String,
    pub params: Vec<Param>,
    pub java: X,
    /// The same with a constructor that has more to say, if `java` has one that calls it.
    pub long: Option<X>,
    /// The same with constructors that have less to say, and what those leave out.
    pub short: Vec<(X, BTreeMap<String, X>)>,
}
#[derive(Clone, Debug)]
pub struct Enum {
    pub word: String,
    pub java: String,
    /// Our name for each, and Java's.
    pub values: Vec<(String, String)>,
}
/// A method that the rules call.
#[derive(Clone, Debug)]
pub struct On {
    pub word: String,
    pub params: Vec<String>,
    pub java: String,
    pub types: Vec<String>,
    pub ret: String,
}
#[derive(Default)]
pub struct Words {
    pub rows: Vec<Row>,
    /// The words by themselves, those that are said of something, and those for what is done to what is being made.
    by_word: [HashMap<String, usize>; 3],
    by_head: HashMap<String, Vec<usize>>,
    pub enums: Vec<Enum>,
    by_enum: HashMap<String, usize>,
    pub types: Vec<(String, String)>,
    pub ons: Vec<On>,
    lib: Option<Arc<Lib>>,
    /// If anything is to go on without its word: what had none.
    pub lacks: Option<Mutex<Vec<X>>>,
    text: String,
}

static TABLE: OnceLock<Words> = OnceLock::new();
/// Makes these the table, if nothing has asked for it so far.
pub fn keep(w: Words) -> &'static Words {
    let _ = TABLE.set(w);
    table()
}
pub fn table() -> &'static Words {
    TABLE.get_or_init(|| Words::read(concat!(include_str!("../../cards/words.txt"), "\n", include_str!("../../cards/more-words.txt"))).unwrap_or_else(|e| panic!("the words in cards: {e}")))
}

/// What this is about, at the bottom of it.
pub fn said_of(x: &X) -> Option<&X> {
    match x {
        // Something that a class does to it.
        X::Call(c, _, v) if matches!(**c, X::Class(_)) => v.iter().find(|x| **x == X::var("$")),
        X::Get(on, _) | X::Call(on, ..) => said_of(on).or(Some(on)),
        X::Set(_, l, _) => said_of(l),
        X::As(_, on) => said_of(on),
        _ => None,
    }
}
/// What a row's Java can be found by.
fn head(x: &X) -> String {
    match x {
        X::New(c, _) => format!("new {c}"),
        X::Call(_, n, _) => format!("call {n}"),
        X::Get(_, n) => format!("get {n}"),
        X::Ref(_, n) => format!("ref {n}"),
        X::Set(_, l, _) => format!("set {}", head(l)),
        X::Array(c, _) => format!("array {c}"),
        X::Class(c) => format!("class {c}"),
        X::Of(c) => format!("of {c}"),
        X::Var(n) => format!("var {n}"),
        _ => "other".into(),
    }
}

impl Words {
    pub fn read(text: &str) -> R<Words> {
        let mut w = Words { text: text.into(), ..Default::default() };
        let mut later = vec![];
        for (n, line) in text.lines().enumerate() {
            let wrong = |e: &str| format!("line {}: {e}: {line}", n + 1);
            if line.trim().is_empty() || line.starts_with(['#', '=']) {
                continue;
            }
            let (sort, rest) = line.split_once(' ').ok_or(wrong("one word is no row"))?;
            let (sort, rest) = match sort {
                "mod" | "sub" => {
                    let (n, rest) = rest.split_once(' ').ok_or(wrong("no number"))?;
                    let n = if n == "-" { STAYS } else { n.parse().map_err(|_| wrong("no number"))? };
                    (if sort == "mod" { "mod" } else { "sub" }, (n, rest))
                }
                s => (s, (0, rest)),
            };
            let (left, right) = halves(rest.1).ok_or(wrong("nothing it stands for"))?;
            match sort {
                "enum" => {
                    let (java, all) = right.split_once(':').ok_or(wrong("no values"))?;
                    let values = all.split_whitespace().map(|v| v.split_once('=').map_or((v.to_lowercase(), v.to_uppercase()), |(a, b)| (a.into(), b.into())));
                    // Another row for the same one has the values that came later.
                    let at = w.enums.iter().position(|e| e.java == java).unwrap_or(w.enums.len());
                    if at == w.enums.len() {
                        w.enums.push(Enum { word: left.into(), java: java.into(), values: vec![] });
                        w.by_enum.entry(left.into()).or_insert(at);
                    }
                    let e = &mut w.enums[at];
                    for (word, java) in values {
                        if e.word != left || e.values.iter().any(|v| v.0 == word || v.1 == java) {
                            return Err(wrong(&format!("{java} is there already, or {} has another word", e.java)));
                        }
                        e.values.push((word, java));
                    }
                }
                "type" => w.types.push((left.into(), right.into())),
                "on" => {
                    let (word, params) = signature(left).map_err(|e| wrong(&e))?;
                    let (ret, call) = right.split_once(' ').ok_or(wrong("no result"))?;
                    let (java, types) = call.trim_end_matches(')').split_once('(').ok_or(wrong("no method"))?;
                    let types: Vec<String> = types.split(", ").filter(|t| !t.is_empty()).map(String::from).collect();
                    if types.len() != params.len() {
                        return Err(wrong("not a name for each type"));
                    }
                    w.ons.push(On { word, params: params.into_iter().map(|p| p.0).collect(), java: java.into(), types, ret: ret.into() });
                }
                _ => {
                    let sort = match sort {
                        "make" => Sort::Make,
                        "word" => Sort::Word,
                        "dot" => Sort::Dot,
                        "mod" => Sort::Mod(rest.0),
                        "sub" => Sort::Sub(rest.0),
                        _ => return Err(wrong("no such kind of row")),
                    };
                    let (word, params) = signature(left).map_err(|e| wrong(&e))?;
                    let java = read::expr(&crate::java::parse::single(right).map_err(|e| wrong(&e))?, &mut read::Scope::new(Arc::new(Names::default()))).map_err(|e| wrong(&e))?;
                    let java = w.holes(java).map_err(|e| wrong(&e))?;
                    let i = w.rows.len();
                    let space = match sort {
                        Sort::Make | Sort::Word => 0,
                        Sort::Dot => 1,
                        Sort::Mod(_) | Sort::Sub(_) => 2,
                    };
                    if w.by_word[space].insert(word.clone(), i).is_some() {
                        return Err(wrong(&format!("{word} is there already")));
                    }
                    w.by_head.entry(head(&java)).or_default().push(i);
                    let ps = params.iter().map(|(name, kind, _)| Param { name: name.clone(), kind: kind.clone(), usual: None }).collect();
                    w.rows.push(Row { sort, word, params: ps, java, long: None, short: vec![] });
                    later.extend(params.into_iter().enumerate().filter_map(|(p, (_, _, usual))| usual.map(|u| (i, p, u, n + 1))));
                }
            }
        }
        // What is usual can be said with words that come further down.
        for (row, p, usual, line) in later {
            let kind = w.rows[row].params[p].kind.clone();
            let x = super::text::value(&w, &usual, &kind).map_err(|e| format!("line {line}: {usual}: {e}"))?;
            w.rows[row].params[p].usual = Some(x);
        }
        Ok(w)
    }
    /// The same words over this library, to find them for its cards. When XMage gives a constructor more to
    /// say and lets the old one call it, the words for the old one still stand for the same.
    pub fn over(mut self, lib: &Arc<Lib>) -> Words {
        for i in 0..self.rows.len() {
            let X::New(c, v) = &self.rows[i].java else { continue };
            let kind = |p: &Param| match p.kind.as_str() {
                "" => None,
                "mana" => Some("String".into()),
                "value" => Some("DynamicValue".into()),
                k => self.java_ty(k).ok(),
            };
            let kinds = self.rows[i].params.iter().filter_map(|p| Some((format!("${}", p.name), kind(p)?))).collect();
            let long = lib.whole(c, v.clone(), &kinds).ok().filter(|all| all != v).map(|all| X::New(c.clone(), all));
            let most = if let Some(X::New(_, all)) = &long { all.len() } else { v.len() };
            let c = c.clone();
            self.rows[i].long = long;
            self.rows[i].short = lib.shorter(&c, most).into_iter().filter_map(|(n, all)| self.shortened(&self.rows[i], &c, n, all)).collect();
        }
        self.lib = Some(lib.clone());
        self
    }
    /// These words and more of them.
    pub fn with(&self, more: &str) -> R<Words> {
        Words::read(&format!("{}\n{more}", self.text))
    }
    /// `$name` and `$$name` in a row's Java, and classes inside others. Enums have to be there by then.
    fn holes(&self, x: X) -> R<X> {
        match x {
            X::Get(o, n) if *o == X::var("this") && n.starts_with('$') => Ok(match n.strip_prefix("$$") {
                Some("") | None if n == "$" => X::var("$"),
                Some(n) => X::Rest(n.into()),
                None => X::Hole(n[1..].into()),
            }),
            // What every card's constructor is given.
            X::Get(o, n) if *o == X::var("this") && ["ownerId", "setInfo"].contains(&n.as_str()) => Ok(X::Var(n)),
            x => match x.each(&mut |x| self.holes(x))? {
                X::Get(o, n) => Ok(match &*o {
                    X::Class(c) if camel(&n) && !self.enums.iter().any(|e| e.java == *c) => X::Class(format!("{c}.{n}")),
                    _ => X::Get(o, n),
                }),
                x => Ok(x),
            },
        }
    }
    /// Notes that there is no word for this, if it goes on without one.
    fn missing(&self, x: &X) -> R<()> {
        let Some(all) = &self.lacks else { return Err(format!("no word for {}", super::java::brief(x))) };
        all.lock().unwrap().push(x.clone());
        Ok(())
    }
    fn lack(&self, x: X) -> R<X> {
        self.missing(&x)?;
        if matches!(x, X::Get(ref o, _) if matches!(**o, X::Class(_))) || matches!(x, X::Class(_)) {
            return Ok(x);
        }
        // What is done to something being made is one word, however long the way there is.
        fn given(w: &Words, x: X) -> R<X> {
            match x {
                X::Call(on, n, v) => Ok(X::Call(Box::new(given(w, *on)?), n, w.all(v)?)),
                X::Set(o, l, r) => Ok(X::Set(o, Box::new(given(w, *l)?), Box::new(w.say(*r)?))),
                X::As(t, on) => Ok(X::As(t, Box::new(given(w, *on)?))),
                x => Ok(x),
            }
        }
        if said_of(&x) == Some(&X::var("$")) {
            return given(self, x);
        }
        x.each(&mut |x| if matches!(x, X::Class(_)) { Ok(x) } else { self.say(x) })
    }
    /// A word that stands by itself.
    pub fn free(&self, word: &str) -> Option<&Row> {
        self.by_word[0].get(word).map(|i| &self.rows[*i])
    }
    /// A word that is said of something.
    pub fn said(&self, word: &str) -> Option<&Row> {
        self.by_word[1].get(word).map(|i| &self.rows[*i])
    }
    /// A word for what is done to something while it is made.
    pub fn done(&self, word: &str) -> Option<&Row> {
        self.by_word[2].get(word).map(|i| &self.rows[*i])
    }
    pub fn kind(&self, word: &str) -> Option<&Enum> {
        self.by_enum.get(word).map(|i| &self.enums[*i])
    }
    /// Rows that could stand for this. Those for what is done to something being made are for nothing else, and nor
    /// is any other for that. Of several that fit, the one that was there first is used, so that none that comes
    /// later changes what was said before.
    fn near(&self, x: &X) -> impl Iterator<Item = &Row> {
        self.by_head.get(&head(x)).into_iter().flatten().map(|i| &self.rows[*i])
    }
    /// The row for something that is done to `$`, or a part of it.
    pub fn done_to(&self, x: &X) -> Option<&Row> {
        self.near(x).filter(|r| matches!(r.sort, Sort::Mod(_) | Sort::Sub(_))).find(|r| self.stands(r, x).is_some())
    }
    /// Whether there is a word for this that stands by itself.
    pub fn has(&self, x: &X) -> bool {
        self.near(x).any(|r| r.sort == Sort::Word && self.stands(r, x).is_some())
    }
    /// What a row says with a constructor that takes `n` things and gives `all` to the longest.
    fn shortened(&self, row: &Row, class: &str, n: usize, all: Vec<X>) -> Option<(X, BTreeMap<String, X>)> {
        let mut got = self.stands(row, &X::New(class.into(), all))?;
        let mut args = vec![];
        for i in 0..n {
            let of = got.iter().find(|g| *g.1 == X::Hole(format!("#{i}")))?.0.clone();
            got.remove(&of);
            args.push(X::Hole(of));
        }
        let mut rest = true;
        got.values().for_each(|x| x.walk(&mut |x| rest &= !matches!(x, X::Hole(_))));
        rest.then(|| (X::New(class.into(), args), got))
    }
    /// What a row's word is given if it stands for this.
    fn stands(&self, row: &Row, x: &X) -> Option<BTreeMap<String, X>> {
        [Some(&row.java), row.long.as_ref()].into_iter().flatten().find_map(|java| {
            let mut got = BTreeMap::new();
            (self.fit(row, java, x, &mut got) && self.means(row, &got)).then_some(got)
        }).or_else(|| {
            row.short.iter().find_map(|(java, rest)| {
                let mut got = BTreeMap::new();
                self.fit(row, java, x, &mut got).then(|| got.into_iter().chain(rest.clone()).collect())
            })
        })
    }
    /// Whether a row's constructor hands on to the longest one with this: that can be given more than the other takes,
    /// or what another one of as many things is for.
    fn means(&self, row: &Row, got: &BTreeMap<String, X>) -> bool {
        let (Some(lib), Some(long)) = (&self.lib, &row.long) else { return true };
        match (fill(row.java.clone(), got), fill(long.clone(), got)) {
            // If nobody can say which one is meant, it is one that can take this.
            (Ok(X::New(c, v)), Ok(X::New(_, all))) => lib.whole(&c, v.clone(), &BTreeMap::new()).is_ok_and(|on| on == all || on == v && lib.takes(&c, &v)),
            _ => false,
        }
    }
    /// The same Java, with every constructor that has a word written out as long as it gets. What is the same
    /// but for that is equal after this.
    pub fn long(&self, x: X) -> R<X> {
        let x = x.each(&mut |x| self.long(x))?;
        let row = self.near(&x).filter(|_| matches!(x, X::New(..))).filter(|r| r.long.is_some() || !r.short.is_empty()).find_map(|r| Some((r.long.as_ref().unwrap_or(&r.java), self.stands(r, &x)?)));
        row.map_or(Ok(x.clone()), |(long, got)| fill(long.clone(), &got))
    }

    fn fit(&self, row: &Row, java: &X, x: &X, got: &mut BTreeMap<String, X>) -> bool {
        let both = |a: &[X], b: &[X], got: &mut BTreeMap<String, X>| {
            for (i, a) in a.iter().enumerate() {
                match (a, b.get(i)) {
                    (X::Rest(n), _) => {
                        let rest = b.get(i..).unwrap_or_default().to_vec();
                        return self.takes(row, n, &rest.iter().collect::<Vec<_>>()) && got.insert(n.clone(), X::List(rest)).is_none();
                    }
                    (a, Some(b)) if self.fit(row, a, b, got) => {}
                    _ => return false,
                }
            }
            a.len() == b.len()
        };
        match (java, x) {
            (X::Hole(n), x) => match got.get(n) {
                Some(before) => before == x,
                None => self.takes(row, n, &[x]) && got.insert(n.clone(), x.clone()).is_none(),
            },
            // Nothing is said of a class.
            (X::Var(d), X::Class(_)) if d == "$" => false,
            // What is done to a part of what is being made is another word than the same done to all of it.
            (X::Var(d), x) if d == "$" && said_of(x) == Some(&X::var("$")) => false,
            (X::Var(d), x) if d == "$" => got.insert("$".into(), x.clone()).is_none_or(|b| b == *x),
            (X::Get(a, n), X::Get(b, m)) | (X::Ref(a, n), X::Ref(b, m)) => n == m && self.fit(row, a, b, got),
            (X::Call(a, n, v), X::Call(b, m, u)) => n == m && self.fit(row, a, b, got) && both(v, u, got),
            (X::New(n, v), X::New(m, u)) | (X::Array(n, v), X::Array(m, u)) => n == m && both(v, u, got),
            (X::Set(o, a, v), X::Set(p, b, u)) => o == p && self.fit(row, a, b, got) && self.fit(row, v, u, got),
            (X::As(o, a), X::As(p, b)) => o == p && self.fit(row, a, b, got),
            (X::Bin(o, a, v), X::Bin(p, b, u)) => o == p && self.fit(row, a, b, got) && self.fit(row, v, u, got),
            (a, b) => a == b,
        }
    }
    /// Whether a parameter can be that: a value of one enum is none of another.
    fn takes(&self, row: &Row, param: &str, xs: &[&X]) -> bool {
        let Some(p) = row.params.iter().find(|p| p.name == param) else { return false };
        let kind = p.kind.trim_matches(['[', ']']);
        let Some(e) = self.kind(kind) else { return true };
        xs.iter().all(|x| match x {
            X::Get(c, _) => !matches!(&**c, X::Class(c) if *c != e.java),
            X::New(..) | X::Str(_) | X::Int(_) | X::Bool(_) => false,
            _ => true,
        })
    }

    fn all(&self, v: Vec<X>) -> R<Vec<X>> {
        v.into_iter().map(|x| self.say(x)).collect()
    }
    /// Our words for a piece of Java. Whatever has none is an error, never a guess.
    pub fn say(&self, x: X) -> R<X> {
        // What is the card's own goes by its name.
        let x = match x {
            X::New(n, v) if own(&n) => return Ok(X::Word(n, self.all(v)?)),
            X::Call(on, n, v) if mine(&n) => return Ok(X::Dot(Box::new(self.of(*on)?), n, self.all(v)?)),
            X::Get(on, n) if mine(&n) => return Ok(X::Dot(Box::new(self.of(*on)?), n, vec![])),
            x => x,
        };
        if let X::Get(c, n) = &x {
            if let X::Class(c) = &**c {
                if let Some(e) = self.enums.iter().find(|e| e.java == *c) {
                    // Anything else it has is no value of it.
                    if let Some(v) = e.values.iter().find(|v| v.1 == *n) {
                        return Ok(X::One(e.word.clone(), v.0.clone()));
                    }
                }
            }
        }
        // Something being made has other words than something that is there.
        let made = said_of(&x) == Some(&X::var("$"));
        let sort = |r: &&Row| if made { matches!(r.sort, Sort::Mod(_) | Sort::Sub(_)) } else { matches!(r.sort, Sort::Word | Sort::Dot) };
        for row in self.near(&x).filter(sort) {
            let Some(mut got) = self.stands(row, &x) else { continue };
            let args = self.given(row, &mut got)?;
            return Ok(match got.remove("$") {
                Some(on) => X::Dot(Box::new(self.of(on)?), row.word.clone(), args),
                None => X::Word(row.word.clone(), args),
            });
        }
        match x {
            X::New(..) | X::Call(..) | X::Get(..) | X::Array(..) | X::Class(_) | X::Ref(..) => self.lack(x),
            X::Set(..) if made => self.lack(x),
            X::As(t, a) => Ok(X::As(self.ty(&t)?, Box::new(self.say(*a)?))),
            X::Is(a, t) => Ok(X::Is(Box::new(self.say(*a)?), self.ty(&t)?)),
            X::Of(t) => Ok(X::Of(self.ty(&t)?)),
            X::Fn(p, b) => Ok(X::Fn(p, self.say_all(b)?)),
            X::With(a, mods) => Ok(X::With(Box::new(self.say(*a)?), mods.into_iter().map(|m| self.say(m)).collect::<R<_>>()?)),
            x => x.each(&mut |x| self.say(x)),
        }
    }
    /// What something is said of. `$` stays: it is the thing that is being made.
    fn of(&self, x: X) -> R<X> {
        if x == X::var("$") { Ok(x) } else { self.say(x) }
    }
    fn given(&self, row: &Row, got: &mut BTreeMap<String, X>) -> R<Vec<X>> {
        row.params
            .iter()
            .map(|p| {
                let x = got.remove(&p.name).ok_or(format!("{} does not say its {}", row.word, p.name))?;
                match (p.kind.as_str(), x) {
                    ("value", X::Call(c, n, v)) if *c == X::Class("StaticValue".into()) && n == "get" && matches!(v.as_slice(), [X::Int(_)]) => Ok(v[0].clone()),
                    // A number where Java has no value made of it would come back as one.
                    ("value", X::Int(_)) => Err(format!("{}: a bare number for its {}", row.word, p.name)),
                    (_, x) => self.say(x),
                }
            })
            .collect()
    }
    /// What a class is built on, from `new Base(...)`.
    pub fn say_make(&self, x: X) -> R<X> {
        for row in self.near(&x) {
            if let Some(mut got) = Some(row).filter(|r| r.sort == Sort::Make).and_then(|r| self.stands(r, &x)) {
                return Ok(X::Word(row.word.clone(), self.given(row, &mut got)?));
            }
        }
        // Only what it is given has words of the other sorts.
        self.missing(&X::With(Box::new(x.clone()), vec![]))?;
        x.each(&mut |x| self.say(x))
    }
    pub fn say_all(&self, v: Vec<St>) -> R<Vec<St>> {
        typed(each_in(v, &mut |x| self.say(x))?, &|t| self.ty(t))
    }
    /// Our name for a type.
    pub fn ty(&self, java: &str) -> R<String> {
        if own(java) {
            return Ok(java.into());
        }
        let all = self.types.iter().map(|t| (&t.0, &t.1)).chain(self.enums.iter().map(|e| (&e.word, &e.java)));
        match all.into_iter().find(|t| t.1 == java) {
            Some(t) => Ok(t.0.clone()),
            None => self.lack(X::Of(java.into())).map(|_| java.into()),
        }
    }
    pub fn java_ty(&self, word: &str) -> R<String> {
        if own(word) {
            return Ok(word.into());
        }
        let all = self.types.iter().map(|t| (&t.0, &t.1)).chain(self.enums.iter().map(|e| (&e.word, &e.java)));
        all.into_iter().find(|t| t.0 == word).map(|t| t.1.clone()).ok_or(format!("no such type: {word}"))
    }

    /// The Java that words stand for.
    pub fn java(&self, x: X) -> R<X> {
        let make = |row: &Row, on: Option<X>, args: Vec<X>| {
            let mut got: BTreeMap<String, X> = on.map(|x| ("$".to_string(), x)).into_iter().collect();
            for (p, a) in row.params.iter().zip(args) {
                let a = match (p.kind.as_str(), a) {
                    ("value", X::Int(i)) => X::Call(Box::new(X::Class("StaticValue".into())), "get".into(), vec![X::Int(i)]),
                    (_, a) => self.java(a)?,
                };
                got.insert(p.name.clone(), a);
            }
            fill(row.java.clone(), &got)
        };
        match x {
            X::One(e, v) => {
                let e = self.kind(&e).ok_or(format!("no such enum: {e}"))?;
                let v = e.values.iter().find(|x| x.0 == v).ok_or(format!("{} has no {v}", e.word))?;
                Ok(X::Get(Box::new(X::Class(e.java.clone())), v.1.clone()))
            }
            X::Word(w, args) if own(&w) => Ok(X::New(w, args.into_iter().map(|a| self.java(a)).collect::<R<_>>()?)),
            X::Word(w, args) => make(self.free(&w).ok_or(format!("no such word: {w}"))?, None, args),
            X::Dot(on, w, args) => {
                let (on, row) = if *on == X::var("$") { (*on, self.done(&w)) } else { (self.java(*on)?, self.said(&w)) };
                if mine(&w) {
                    let on = Box::new(on);
                    return Ok(if w.starts_with("my_") { X::Call(on, w, self.java_each(args)?) } else { X::Get(on, w) });
                }
                make(row.ok_or(format!("no such word: {w}"))?, Some(on), args)
            }
            X::As(t, a) => Ok(X::As(self.java_ty(&t)?, Box::new(self.java(*a)?))),
            X::Is(a, t) => Ok(X::Is(Box::new(self.java(*a)?), self.java_ty(&t)?)),
            X::Of(t) => Ok(X::Of(self.java_ty(&t)?)),
            X::Fn(p, b) => Ok(X::Fn(p, self.java_all(b)?)),
            x => x.each(&mut |x| self.java(x)),
        }
    }
    fn java_each(&self, v: Vec<X>) -> R<Vec<X>> {
        v.into_iter().map(|x| self.java(x)).collect()
    }
    pub fn java_all(&self, v: Vec<St>) -> R<Vec<St>> {
        typed(each_in(v, &mut |x| self.java(x))?, &|t| self.java_ty(t))
    }
}
/// Statements with every type in them put through something.
pub fn typed(v: Vec<St>, ty: &dyn Fn(&str) -> R<String>) -> R<Vec<St>> {
    let go = |b| typed(b, ty);
    let one = |s| {
        Ok(match s {
            St::Let(n, t, x) => St::Let(n, ty(&t)?, x),
            St::Each(n, t, x, b) => St::Each(n, ty(&t)?, x, go(b)?),
            St::If(c, y, n) => St::If(c, go(y)?, go(n)?),
            St::While(c, b) => St::While(c, go(b)?),
            St::Until(b, c) => St::Until(go(b)?, c),
            St::For(i, c, u, b) => St::For(go(i)?, c, u, go(b)?),
            St::Switch(x, arms) => St::Switch(x, arms.into_iter().map(|(l, b)| Ok((l, go(b)?))).collect::<R<_>>()?),
            s => s,
        })
    };
    v.into_iter().map(one).collect()
}
/// Whether a name is a class's by the looks of it: `EventType`, and not `EVENT_TYPE`.
pub fn camel(n: &str) -> bool {
    n.starts_with(|c: char| c.is_ascii_uppercase()) && n.contains(|c: char| c.is_ascii_lowercase())
}
/// `my1`, a field, or `my_name`, a method: of one of the card's own classes.
pub fn mine(n: &str) -> bool {
    n.strip_prefix("my").is_some_and(|n| n.starts_with('_') || !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}
/// The name that a method of the card's own has in Java: `myName` was `my_my_name`.
pub fn java_name(word: &str) -> String {
    let Some(rest) = word.strip_prefix("my_") else { return word.into() };
    let mut up = false;
    rest.chars().filter_map(|c| {
        let was = std::mem::replace(&mut up, c == '_');
        (c != '_').then(|| if was { c.to_ascii_uppercase() } else { c })
    }).collect()
}
/// `shared1`, `shared2`...: what there is one of for all copies of the card.
pub fn shared(n: &str) -> bool {
    n.strip_prefix("shared").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}
/// `part1`, `part2`...: a class of the card's own.
pub fn own(n: &str) -> bool {
    n.strip_prefix("part").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn fill(x: X, got: &BTreeMap<String, X>) -> R<X> {
    let list = |v: Vec<X>| -> R<Vec<X>> {
        let mut out = vec![];
        for x in v {
            match x {
                X::Rest(n) => match got.get(&n) {
                    Some(X::List(v)) => out.extend(v.iter().cloned()),
                    _ => return Err(format!("{n} has to be a list")),
                },
                x => out.push(fill(x, got)?),
            }
        }
        Ok(out)
    };
    match x {
        X::Hole(n) => got.get(&n).cloned().ok_or(format!("nothing for {n}")),
        X::Var(n) if n == "$" => got.get("$").cloned().ok_or("said of nothing".into()),
        X::New(n, v) => Ok(X::New(n, list(v)?)),
        X::Array(n, v) => Ok(X::Array(n, list(v)?)),
        X::Call(o, n, v) => Ok(X::Call(Box::new(fill(*o, got)?), n, list(v)?)),
        x => x.each(&mut |x| fill(x, got)),
    }
}
/// Where parts of a row that are in no parentheses and no text begin, with what is there.
fn outside(s: &str) -> Vec<(usize, char)> {
    let (mut open, mut text, mut skip, mut out) = (0, None, false, vec![]);
    for (i, c) in s.char_indices() {
        if std::mem::take(&mut skip) {
            continue;
        }
        match (text, c) {
            (Some(_), '\\') => skip = true,
            (Some(q), c) if c == q => text = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => text = Some(c),
            (None, '(' | '[') => open += 1,
            (None, ')' | ']') => open -= 1,
            _ if open == 0 => out.push((i, c)),
            _ => {}
        }
    }
    out
}
/// What is before the first ` = ` that is in no parentheses, and what is after it.
fn halves(s: &str) -> Option<(&str, &str)> {
    let at = outside(s).into_iter().map(|(i, _)| i).find(|i| s[*i..].starts_with(" = "))?;
    Some((&s[..at], &s[at + 3..]))
}
/// `word(name: kind = usual, ...)`
#[allow(clippy::type_complexity)]
fn signature(s: &str) -> R<(String, Vec<(String, String, Option<String>)>)> {
    let Some((word, ps)) = s.split_once('(') else { return Ok((s.trim().into(), vec![])) };
    let ps = ps.strip_suffix(')').ok_or("a parenthesis is open")?;
    let (mut out, mut from) = (vec![], 0);
    let cut = |p: &str| {
        let (p, usual) = p.split_once(" = ").map_or((p, None), |(a, b)| (a, Some(b.trim().to_string())));
        let (n, k) = p.split_once(": ").unwrap_or((p, ""));
        (n.trim().to_string(), k.trim().to_string(), usual)
    };
    for (i, _) in outside(ps).into_iter().filter(|c| c.1 == ',') {
        out.push(cut(&ps[from..i]));
        from = i + 1;
    }
    if !ps.trim().is_empty() {
        out.push(cut(&ps[from..]));
    }
    Ok((word.trim().into(), out))
}
