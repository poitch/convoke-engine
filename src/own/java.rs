//! From the tree back to Java, for as long as the rules are in Java.
use super::card::{Card, Copy, Part};
use super::lib::Lib;
use super::tree::*;
use super::words::{java_name, own, shared, Words};
use std::collections::BTreeSet;
use std::fmt::Write;

/// One expression by itself.
pub fn text(x: &X) -> String {
    Java::of("", &[]).x(x, "$")
}
/// For a message: enough of it to know which one is meant.
pub fn brief(x: &X) -> String {
    let s = text(x);
    if s.chars().count() > 160 { s.chars().take(160).collect::<String>() + "…" } else { s }
}

/// The Java of a card, by the name its class has at XMage's.
pub fn file(lib: &Lib, w: &Words, full: &str, card: &Card) -> R<String> {
    let (package, name) = full.rsplit_once('.').ok_or("a class without a package")?;
    let mut j = Java::of(name, &card.parts);
    j.lib = Some(lib);
    let mut out = String::new();
    for p in &card.parts {
        j.class(lib, w, p, if p.name == "card" { &card.shared } else { &[] }, &mut out)?;
    }
    if let Some(e) = j.wrong {
        return Err(e);
    }
    let mut head = format!("package {package};\n");
    for c in &j.used {
        let known = lib.full(c);
        if known.is_none() && JAVAS_CLASSES.contains(&c.as_str()) {
            continue;
        }
        let full = ELSEWHERE.iter().find(|e| e.ends_with(&format!(".{c}"))).map(|e| e.to_string());
        writeln!(head, "import {};", known.or(full).ok_or(format!("which {c} is meant?"))?).unwrap();
    }
    for c in &j.cards {
        writeln!(head, "import {};", lib.card(c).ok_or(format!("which {c} is meant?"))?).unwrap();
    }
    Ok(head + "import java.util.*;\nimport java.util.function.*;\nimport java.util.stream.*;\n" + &out)
}

struct Java<'a> {
    card: &'a str,
    /// Things that are made once for the class: `static` methods and fields.
    spare: Vec<String>,
    n: usize,
    used: BTreeSet<String>,
    /// Other cards that are spoken of, but only as what a card can be.
    cards: BTreeSet<String>,
    lib: Option<&'a Lib>,
    parts: &'a [Part],
    /// What could not be said, the last of it.
    wrong: Option<String>,
}
const JAVAS_CLASSES: &[&str] = &["Object", "String", "Integer", "Boolean", "Math", "Set", "List", "Map", "Collection", "Arrays", "Collections", "Collectors", "Objects", "Optional", "UUID", "ArrayList", "HashSet", "HashMap", "LinkedHashSet", "Stream", "IntStream",
    "Iterator", "LinkedHashMap", "LinkedList", "TreeMap", "TreeSet", "EnumSet", "EnumMap", "Comparator", "Locale", "Queue", "Deque", "ArrayDeque", "Random", "Function", "BiFunction", "Predicate", "BiPredicate",
    "Supplier", "Consumer", "BiConsumer", "UnaryOperator", "BinaryOperator", "ToIntFunction", "StringBuilder", "Character", "Long", "Double", "Number", "Iterable", "Comparable", "Enum", "Class", "Void", "System", "AbstractMap", "IntSummaryStatistics", "StringTokenizer", "Exception", "RuntimeException", "IllegalStateException", "IllegalArgumentException", "UnsupportedOperationException",
];
/// Classes that are neither Java's own nor XMage's.
const ELSEWHERE: &[&str] = &["org.apache.log4j.Logger", "java.io.Serializable", "java.util.concurrent.atomic.AtomicInteger", "java.util.concurrent.atomic.AtomicBoolean", "java.util.regex.Pattern", "java.util.regex.Matcher", "java.time.LocalTime", "java.awt.Color", "com.google.common.base.Functions"];

impl<'a> Java<'a> {
    fn of(card: &'a str, parts: &'a [Part]) -> Java<'a> {
        Java { card, spare: vec![], n: 0, used: BTreeSet::new(), cards: BTreeSet::new(), lib: None, parts, wrong: None }
    }
    fn name(&mut self, c: &str) -> String {
        if let Some(rest) = c.strip_prefix("part0") {
            return format!("{}{rest}", self.card);
        }
        if own(c.trim_end_matches("[]")) {
            return format!("{}{}", self.card, c.replacen('p', "P", 1));
        }
        let outer = c.split(['.', '[']).next().unwrap_or(c);
        if outer.starts_with(|c: char| c.is_ascii_uppercase()) {
            self.used.insert(outer.into());
        }
        c.into()
    }
    fn class(&mut self, lib: &Lib, w: &Words, p: &Part, shared: &[(String, X)], out: &mut String) -> R<()> {
        let X::New(base, args) = &p.make else { return Err("a class made of nothing".into()) };
        let is_card = p.name == "card";
        let name = if is_card { self.card.to_string() } else { self.name(&p.name) };
        let known = lib.class(base);
        if known.is_none() && base != "Object" {
            return Err(format!("no class {base}"));
        }
        let on = if known.as_ref().is_some_and(|k| k.0.kind == crate::java::ast::Kind::Interface) { "implements" } else { "extends" };
        let copied = lib.copies(base, &p.also);
        let base = self.name(base);
        let also: Vec<String> = p.also.iter().map(|a| self.name(a)).collect();
        let base = match (on, also.is_empty()) {
            (_, true) => base,
            ("extends", _) => format!("{base} implements {}", also.join(", ")),
            _ => format!("{base}, {}", also.join(", ")),
        };
        let mut body = String::new();
        writeln!(out, "{} {name} {on} {base} {{", if p.single { "enum" } else if is_card { "public final class" } else { "class" }).unwrap();
        if p.single {
            out.push_str("    instance;\n");
        }
        // Java makes them in the order they are written, and one can need another.
        let mut left: Vec<&(String, X)> = shared.iter().collect();
        while !left.is_empty() {
            let at = left.iter().position(|l| !self.needs(&l.1).iter().any(|n| left.iter().any(|l| l.0 == *n))).ok_or("things that need each other to be made")?;
            let (n, x) = left.remove(at);
            let (ty, first) = (self.kind(x), self.lasting(x)?);
            self.spare.drain(..).for_each(|s| out.push_str(&s));
            writeln!(out, "    static final {ty} {n} = {first};").unwrap();
        }
        for f in &p.fields {
            let ty = self.name(&f.ty);
            let first = f.first.as_ref().map(|x| self.before(x, &[])).transpose()?;
            writeln!(body, "    {ty} {}{};", f.name, first.map_or(String::new(), |x| format!(" = {x}"))).unwrap();
        }
        let mut params: Vec<String> = p.params.iter().map(|(n, t)| format!("{} {n}", self.name(t))).collect();
        if is_card {
            params = vec!["UUID ownerId".into(), format!("{} setInfo", self.name("CardSetInfo"))];
        }
        if p.single && !(p.lets.is_empty() && p.mods.is_empty() && p.begin.is_empty() && p.params.is_empty()) {
            return Err(format!("{} is one thing for all, and is told how each one is made", p.name));
        }
        if !p.single {
            writeln!(body, "    public {name}({}) {{", params.join(", ")).unwrap();
            let args: Vec<String> = args.iter().map(|a| self.before(a, &params)).collect::<R<_>>()?;
            if on == "extends" {
                writeln!(body, "        super({});", args.join(", ")).unwrap();
            }
            for (n, x) in &p.lets {
                let made = self.made(x, &mut body)?;
                writeln!(body, "        {} {n} = {made};", self.kind(x)).unwrap();
            }
            for m in &p.mods {
                self.done(m, "this", &mut body)?;
            }
            self.block(&p.begin, 2, &mut body)?;
            body += "    }\n";
        }
        if copied && p.copy != Copy::None {
            let mut given = format!("return {};", if p.single { "this".into() } else { format!("new {name}(this)") });
            if let Copy::Own(b) = &p.copy {
                given.clear();
                self.block(b, 2, &mut given)?;
            } else if !p.single {
                writeln!(body, "    private {name}(final {name} old) {{").unwrap();
                if on == "extends" {
                    body += "        super(old);\n";
                }
                if let Copy::From(b) = &p.copy {
                    self.block(b, 2, &mut body)?;
                } else {
                    for f in &p.fields {
                        let v = format!("old.{}", f.name);
                        writeln!(body, "        this.{} = {};", f.name, if f.copied { format!("{v} == null ? null : {v}.copy()") } else { v }).unwrap();
                    }
                }
                body += "    }\n";
            }
            writeln!(body, "    @Override\n    public {name} copy() {{\n        {}\n    }}", given.trim()).unwrap();
        }
        for m in &p.methods {
            let head = match &m.own {
                Some((ps, ret)) => {
                    let ps: Vec<String> = ps.iter().map(|(n, t)| format!("{} {n}", self.name(t))).collect();
                    format!("    {}{} {}({})", if m.fixed { "static " } else { "" }, self.name(ret), java_name(&m.word), ps.join(", "))
                }
                None => {
                    let o = w.ons.iter().find(|o| o.word == m.word).ok_or(format!("no such method: {}", m.word))?;
                    let ps: Vec<String> = o.types.iter().zip(&o.params).map(|(t, n)| format!("{} {n}", self.name(t))).collect();
                    format!("    @Override\n    public {} {}({})", self.name(&o.ret), o.java, ps.join(", "))
                }
            };
            writeln!(body, "{head} {{").unwrap();
            self.block(&m.body, 2, &mut body)?;
            body += "    }\n";
        }
        self.spare.drain(..).for_each(|s| out.push_str(&s));
        *out += &body;
        *out += "}\n";
        Ok(())
    }
    /// The names this speaks of when it is made, and those that the card's own classes in it do.
    fn needs(&self, x: &X) -> BTreeSet<String> {
        let (mut all, mut left) = (BTreeSet::new(), vec![x.clone()]);
        while let Some(x) = left.pop() {
            x.walk(&mut |x| {
                let (X::New(n, _) | X::Var(n)) = x else { return };
                if !all.insert(n.clone()) {
                    return;
                }
                if let Some(p) = self.parts.iter().find(|p| p.name == *n) {
                    left.extend(p.fields.iter().filter_map(|f| f.first.clone()).chain([p.make.clone(), X::Fn(vec![], p.begin.clone())]));
                    left.extend(p.lets.iter().map(|l| l.1.clone()).chain(p.mods.iter().cloned()));
                }
            });
        }
        all
    }
    fn kind(&mut self, x: &X) -> String {
        match x {
            X::With(x, _) => self.kind(x),
            X::New(c, _) => self.name(c),
            _ => "Object".into(),
        }
    }
    /// Something as it is made in a constructor, where what is done to it can come before it is used.
    fn made(&mut self, x: &X, out: &mut String) -> R<String> {
        let x = self.set_up(x, out)?;
        Ok(self.x(&x, ""))
    }
    /// Makes whatever something is done to and does that, and gives what is left to say.
    fn set_up(&mut self, x: &X, out: &mut String) -> R<X> {
        let mut first = vec![];
        let x = self.apart(x.clone(), &mut first)?;
        for (n, x, mods) in first {
            writeln!(out, "        {} {n} = {};", self.kind(&x), self.x(&x, "")).unwrap();
            for m in mods {
                self.done(&m, &n, out)?;
            }
        }
        Ok(x)
    }
    /// Something that is made before a constructor begins: where anything is done to it, a method of the class makes it.
    fn before(&mut self, x: &X, params: &[String]) -> R<String> {
        fn go(j: &mut Java, x: X, params: &[String]) -> R<X> {
            if !matches!(x, X::With(..)) {
                return if matches!(x, X::Fn(..)) { j.once(x) } else { x.each(&mut |x| go(j, x, params)) };
            }
            j.n += 1;
            let n = format!("k{}", j.n);
            let mut s = format!("    private static {} {n}({}) {{\n", j.kind(&x), params.join(", "));
            let made = j.made(&x, &mut s)?;
            writeln!(s, "        return {made};\n    }}").unwrap();
            j.spare.push(s);
            let given: Vec<&str> = params.iter().map(|p| p.rsplit(' ').next().unwrap()).collect();
            Ok(X::Var(format!("{n}({})", given.join(", "))))
        }
        let x = go(self, x.clone(), params)?;
        Ok(self.x(&x, ""))
    }
    /// Takes out whatever something is done to, the innermost first.
    #[allow(clippy::type_complexity)]
    fn apart(&mut self, x: X, first: &mut Vec<(String, X, Vec<X>)>) -> R<X> {
        match x {
            X::With(x, mods) => {
                let x = self.apart(*x, first)?;
                self.n += 1;
                let n = format!("t{}", self.n);
                first.push((n.clone(), x, mods));
                Ok(X::Var(n))
            }
            // It can run any number of times, and what it uses is made once.
            x @ X::Fn(..) => self.once(x),
            x => x.each(&mut |x| self.apart(x, first)),
        }
    }
    fn done(&mut self, m: &X, on: &str, out: &mut String) -> R<()> {
        if let X::With(part, mods) = m {
            let on = self.x(part, on);
            return mods.iter().try_for_each(|m| self.done(m, &on, out));
        }
        let m = self.set_up(m, out)?;
        writeln!(out, "        {};", self.act(&m, on)).unwrap();
        Ok(())
    }
    /// Something in a method that is always the same: it is made once.
    fn lasting(&mut self, x: &X) -> R<String> {
        let x = self.once(x.clone())?;
        Ok(self.x(&x, ""))
    }
    fn once(&mut self, x: X) -> R<X> {
        if !matches!(x, X::With(..)) {
            // The card's own code may do something to what it is given, and so may whoever keeps it.
            let keeps = |n: &str| ["my_", "set", "add", "with", "put"].iter().any(|p| n.starts_with(p));
            return match x {
                X::New(c, v) if !own(&c) && !self.filters(&c) => Ok(X::New(c, all(v, &mut |x| self.given(x))?)),
                X::Call(on, n, v) if !keeps(&n) => {
                    let on = if n == "match" { self.given(*on)? } else { self.once(*on)? };
                    Ok(X::Call(Box::new(on), n, all(v, &mut |x| self.given(x))?))
                }
                x => x.each(&mut |x| self.once(x)),
            };
        }
        self.n += 1;
        let (n, ty) = (format!("k{}", self.n), self.kind(&x));
        let mut s = format!("    private static {ty} {n}() {{\n");
        let made = self.made(&x, &mut s)?;
        writeln!(s, "        return {made};\n    }}\n    private static final {ty} {n} = {n}();").unwrap();
        self.spare.push(s);
        Ok(X::Var(n))
    }
    /// Something that XMage's code is given, or that is only asked. A filter that is always the same is made
    /// once too: when a word of a card changes, `vm/words.rs` looks for those in its classes. One inside
    /// another filter is not, since a card can ask for that one and add something to it.
    fn given(&mut self, x: X) -> R<X> {
        if let X::If(c, y, n) = x {
            return Ok(X::If(Box::new(self.once(*c)?), Box::new(self.given(*y)?), Box::new(self.given(*n)?)));
        }
        let x = self.once(x)?;
        if !self.is_filter(&x) {
            return Ok(x);
        }
        self.n += 1;
        let (n, ty) = (format!("k{}", self.n), self.kind(&x));
        let s = format!("    private static final {ty} {n} = {};\n", self.x(&x, ""));
        self.spare.push(s);
        Ok(X::Var(n))
    }
    fn is_filter(&self, x: &X) -> bool {
        let mut same = true;
        x.walk(&mut |x| same &= matches!(x, X::New(..) | X::Array(..) | X::Class(_) | X::Get(..) | X::Null | X::Bool(_) | X::Int(_) | X::Str(_)));
        same && matches!(x, X::New(c, _) if self.filters(c))
    }
    fn filters(&self, c: &str) -> bool {
        !own(c) && self.lib.is_some_and(|l| l.is(c, "Filter") == Some(true))
    }
    fn block(&mut self, b: &[St], deep: usize, out: &mut String) -> R<()> {
        let pad = "    ".repeat(deep);
        for s in b {
            match s {
                St::Let(n, t, x) => {
                    let x = x.as_ref().map(|x| self.lasting(x)).transpose()?;
                    writeln!(out, "{pad}{} {n}{};", self.name(t), x.map_or(String::new(), |x| format!(" = {x}"))).unwrap();
                }
                St::Do(x) => {
                    let x = self.once(x.clone())?;
                    writeln!(out, "{pad}{};", self.act(&x, "")).unwrap();
                }
                St::If(c, y, n) => {
                    writeln!(out, "{pad}if ({}) {{", self.lasting(c)?).unwrap();
                    self.block(y, deep + 1, out)?;
                    if !n.is_empty() {
                        writeln!(out, "{pad}}} else {{").unwrap();
                        self.block(n, deep + 1, out)?;
                    }
                    writeln!(out, "{pad}}}").unwrap();
                }
                St::Each(n, t, x, b) => {
                    writeln!(out, "{pad}for ({} {n} : {}) {{", self.name(t), self.lasting(x)?).unwrap();
                    self.block(b, deep + 1, out)?;
                    writeln!(out, "{pad}}}").unwrap();
                }
                St::While(c, b) => {
                    writeln!(out, "{pad}while ({}) {{", self.lasting(c)?).unwrap();
                    self.block(b, deep + 1, out)?;
                    writeln!(out, "{pad}}}").unwrap();
                }
                St::Until(b, c) => {
                    writeln!(out, "{pad}do {{").unwrap();
                    self.block(b, deep + 1, out)?;
                    writeln!(out, "{pad}}} while ({});", self.lasting(c)?).unwrap();
                }
                St::For(i, c, u, b) => {
                    // A block of its own, since what comes first can be more than Java takes there.
                    writeln!(out, "{pad}{{").unwrap();
                    self.block(i, deep, out)?;
                    let c = c.as_ref().map(|c| self.lasting(c)).transpose()?.unwrap_or_default();
                    let u: Vec<String> = u.iter().map(|x| self.once(x.clone()).map(|x| self.act(&x, ""))).collect::<R<_>>()?;
                    writeln!(out, "{pad}for (; {c}; {}) {{", u.join(", ")).unwrap();
                    self.block(b, deep + 1, out)?;
                    writeln!(out, "{pad}}}\n{pad}}}").unwrap();
                }
                St::Switch(x, arms) => {
                    writeln!(out, "{pad}switch ({}) {{", self.lasting(x)?).unwrap();
                    for (l, b) in arms {
                        l.iter().for_each(|l| writeln!(out, "{pad}    case {}:", self.x(l, "")).unwrap());
                        // What it declares is its own.
                        writeln!(out, "{pad}    {}{{", if l.is_empty() { "default: " } else { "" }).unwrap();
                        self.block(b, deep + 2, out)?;
                        writeln!(out, "{pad}    }}\n{pad}    break;").unwrap();
                    }
                    writeln!(out, "{pad}}}").unwrap();
                }
                St::Give(None) => writeln!(out, "{pad}return;").unwrap(),
                St::Give(Some(x)) => writeln!(out, "{pad}return {};", self.lasting(x)?).unwrap(),
                St::Throw(x) => writeln!(out, "{pad}throw {};", self.lasting(x)?).unwrap(),
                St::Break => writeln!(out, "{pad}break;").unwrap(),
                St::Next => writeln!(out, "{pad}continue;").unwrap(),
            }
        }
        Ok(())
    }
    fn all(&mut self, v: &[X], on: &str) -> String {
        v.iter().map(|x| self.x(x, on)).collect::<Vec<_>>().join(", ")
    }
    /// An expression that is all of a statement. Java has no parentheses around that.
    fn act(&mut self, x: &X, on: &str) -> String {
        if let X::Set(o, l, r) = x { format!("{} {o} {}", self.x(l, on), self.x(r, on)) } else { self.x(x, on) }
    }
    /// An expression; `on` is what `$` stands for.
    fn x(&mut self, x: &X, on: &str) -> String {
        match x {
            X::Null => "null".into(),
            X::Bool(b) => b.to_string(),
            X::Int(i) if *i < 0 => format!("({i})"),
            X::Int(i) => i.to_string(),
            X::Long(i) => format!("{i}L"),
            X::Dbl(d) => d.clone(),
            X::Char(c) => format!("'{}'", match c { '\'' => "\\'".into(), '\\' => "\\\\".into(), '\n' => "\\n".into(), c => c.to_string() }),
            X::Str(s) => super::text::quoted(s),
            X::Var(n) if n == "$" || n == "itself" => on.into(),
            X::Var(n) if own(n) => self.name(n) + if self.parts.iter().any(|p| p.single && p.name == *n) { ".instance" } else { "" },
            X::Var(n) if shared(n) => format!("{}.{n}", self.card),
            X::Var(n) => n.clone(),
            X::Class(c) => self.name(c),
            X::Get(a, n) => format!("{}.{n}", self.x(a, on)),
            X::Call(a, n, v) => format!("{}.{}({})", self.x(a, on), java_name(n), self.all(v, on)),
            X::New(c, v) => format!("new {}({})", self.name(c), self.all(v, on)),
            X::Array(c, v) => format!("new {}[]{{{}}}", self.name(c), self.all(v, on)),
            X::At(a, i) => format!("{}[{}]", self.x(a, on), self.x(i, on)),
            X::Un(o, a) => format!("{o}({})", self.x(a, on)),
            X::Bin(o, l, r) => format!("({} {o} {})", self.x(l, on), self.x(r, on)),
            X::If(c, y, n) => format!("({} ? {} : {})", self.x(c, on), self.x(y, on), self.x(n, on)),
            X::Set(..) => format!("({})", self.act(x, on)),
            X::Step(o, true, a) => format!("{o}{}", self.x(a, on)),
            X::Step(o, false, a) => format!("{}{o}", self.x(a, on)),
            X::As(t, a) => format!("(({}) {})", self.name(t), self.x(a, on)),
            X::Is(a, t) => format!("({} instanceof {})", self.x(a, on), self.name(t)),
            X::Of(t) if self.lib.is_some_and(|l| l.card(t).is_some()) => {
                self.cards.insert(t.clone());
                format!("{t}.class")
            }
            X::Of(t) => self.name(t) + ".class",
            X::Ref(a, n) => format!("{}::{n}", self.x(a, on)),
            X::Fn(p, b) => match b.as_slice() {
                [St::Give(Some(x))] => format!("({}) -> {}", p.join(", "), self.act(x, on)),
                b => {
                    let mut s = String::new();
                    if let Err(e) = self.block(b, 0, &mut s) {
                        self.wrong = Some(e);
                    }
                    format!("({}) -> {{\n{s}}}", p.join(", "))
                }
            },
            X::Hole(n) => format!("${n}"),
            X::Rest(n) => format!("$${n}"),
            X::Obj(i) => format!("#{i}"),
            X::With(a, _) => {
                self.wrong = Some("something is done to what is made in the middle of an expression".into());
                self.x(a, on)
            }
            X::Word(n, _) | X::Dot(_, n, _) => format!("<{n}>"),
            X::One(e, v) => format!("<{e}.{v}>"),
            X::List(v) => format!("[{}]", self.all(v, on)),
        }
    }
}
