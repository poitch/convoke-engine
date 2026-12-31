//! How a definition is written down, and reading it back. One way to write each thing, and no choices.
use super::card::{Card, Copy, Method, Part};
use super::tree::*;
use super::words::*;
use std::fmt::Write;

pub(super) const OPS: &[(&str, &str, u8)] = &[
    ("||", "or", 1), ("&&", "and", 2), ("==", "==", 3), ("!=", "!=", 3), ("<", "<", 4), (">", ">", 4), ("<=", "<=", 4), (">=", ">=", 4),
    ("|", "|", 5), ("&", "&", 5), ("^", "^", 5), (">>>", ">>>", 5), (">>", ">>", 5), ("<<", "<<", 5), ("+", "+", 6), ("-", "-", 6), ("*", "*", 7), ("/", "/", 7), ("%", "%", 7),
];
const LOOSE: u8 = 0;
const TIGHT: u8 = 9;

pub fn write(w: &Words, c: &Card) -> String {
    let mut out = String::new();
    for (i, p) in c.parts.iter().enumerate() {
        if i > 0 {
            write!(out, "\n{}", p.name).unwrap();
            if !p.params.is_empty() {
                write!(out, "({})", p.params.iter().map(|(n, t)| format!("{n}: {t}")).collect::<Vec<_>>().join(", ")).unwrap();
            }
            out += " = ";
        }
        out += &say(w, &p.make, "", LOOSE);
        out += "\n";
        for f in &p.fields {
            write!(out, "  {}: {}", f.name, f.ty).unwrap();
            f.first.iter().for_each(|x| write!(out, " = {}", say(w, x, "", LOOSE)).unwrap());
            out += if f.copied { " copied\n" } else { "\n" };
        }
        if p.single {
            out += "  single\n";
        }
        if !p.also.is_empty() {
            writeln!(out, "  also {}", p.also.join(", ")).unwrap();
        }
        match &p.copy {
            Copy::Usual => {}
            Copy::None => out += "  no_copy\n",
            Copy::From(b) => {
                out += "  copying\n";
                block(w, b, 2, &mut out);
            }
            Copy::Own(b) => {
                out += "  own_copy\n";
                block(w, b, 2, &mut out);
            }
        }
        for (n, x) in &p.lets {
            thing(w, &format!("let {n} = "), x, 1, &mut out, "");
        }
        p.mods.iter().for_each(|m| done(w, m, 1, &mut out));
        if !p.begin.is_empty() {
            out += "  making\n";
            block(w, &p.begin, 2, &mut out);
        }
        for m in &p.methods {
            out += "  on ";
            out += &m.word;
            if let Some((params, ret)) = &m.own {
                write!(out, "({}): {ret}", params.iter().map(|(n, t)| format!("{n}: {t}")).collect::<Vec<_>>().join(", ")).unwrap();
            }
            out += if m.fixed { " static\n" } else { "\n" };
            block(w, &m.body, 2, &mut out);
        }
    }
    for (n, x) in &c.shared {
        out += "\n";
        thing(w, &format!("{n} = "), x, 0, &mut out, "");
    }
    c.mended.iter().for_each(|m| write!(out, "\nmended = \"{m}\"\n").unwrap());
    out
}
/// Something done to what is above it, with what is done to its own last thing below.
fn done(w: &Words, m: &X, deep: usize, out: &mut String) {
    match m {
        X::With(m, mods) => {
            let X::Dot(_, word, _) = &**m else { return };
            writeln!(out, "{}{word}", "  ".repeat(deep)).unwrap();
            mods.iter().for_each(|m| done(w, m, deep + 1, out));
        }
        X::Dot(on, word, args) if **on == X::var("$") => match args.as_slice() {
            [x @ X::With(..)] => thing(w, &format!("{word}("), x, deep, out, ")"),
            _ => writeln!(out, "{}{word}{}", "  ".repeat(deep), given(w, w.said(word), args)).unwrap(),
        },
        // Something with a field of its own.
        m => writeln!(out, "{}{}", "  ".repeat(deep), say(w, m, "", LOOSE)).unwrap(),
    }
}
fn thing(w: &Words, before: &str, x: &X, deep: usize, out: &mut String, after: &str) {
    let (x, mods) = match x {
        X::With(x, mods) => (&**x, mods.as_slice()),
        x => (x, &[][..]),
    };
    writeln!(out, "{}{before}{}{after}", "  ".repeat(deep), say(w, x, "", LOOSE)).unwrap();
    mods.iter().for_each(|m| done(w, m, deep + 1, out));
}
fn block(w: &Words, b: &[St], deep: usize, out: &mut String) {
    let pad = "  ".repeat(deep);
    let x = |x: &X| say(w, x, "", LOOSE);
    for s in b {
        out.push_str(&pad);
        match s {
            St::Let(n, t, None) => writeln!(out, "{n}: {t}").unwrap(),
            St::Let(n, t, Some(v)) => writeln!(out, "{n}: {t} = {}", x(v)).unwrap(),
            St::Do(v) => writeln!(out, "{}", x(v)).unwrap(),
            St::If(c, y, n) => {
                writeln!(out, "if {}", x(c)).unwrap();
                block(w, y, deep + 1, out);
                if !n.is_empty() {
                    writeln!(out, "{pad}else").unwrap();
                    block(w, n, deep + 1, out);
                }
            }
            St::Each(n, t, v, b) => {
                writeln!(out, "for {n}: {t} in {}", x(v)).unwrap();
                block(w, b, deep + 1, out);
            }
            St::While(c, b) => {
                writeln!(out, "while {}", x(c)).unwrap();
                block(w, b, deep + 1, out);
            }
            St::Until(b, c) => {
                writeln!(out, "again while {}", x(c)).unwrap();
                block(w, b, deep + 1, out);
            }
            St::For(i, c, u, b) => {
                let c = c.as_ref().map_or(String::new(), x);
                writeln!(out, "from {{ {} }} while {c} then {{ {} }}", inline(w, i), u.iter().map(x).collect::<Vec<_>>().join("; ")).unwrap();
                block(w, b, deep + 1, out);
            }
            St::Switch(v, arms) => {
                writeln!(out, "switch {}", x(v)).unwrap();
                for (l, b) in arms {
                    let l = l.iter().map(x).collect::<Vec<_>>().join(", ");
                    writeln!(out, "{pad}  {}", if l.is_empty() { "otherwise".into() } else { format!("case {l}") }).unwrap();
                    block(w, b, deep + 2, out);
                }
            }
            St::Give(None) => out.push_str("give\n"),
            St::Give(Some(v)) => writeln!(out, "give {}", x(v)).unwrap(),
            St::Throw(v) => writeln!(out, "throw {}", x(v)).unwrap(),
            St::Break => out.push_str("break\n"),
            St::Next => out.push_str("next\n"),
        }
    }
}
fn inline(w: &Words, b: &[St]) -> String {
    let mut out = String::new();
    block(w, b, 0, &mut out);
    let mut all = String::new();
    // What is deeper belongs to what is before it.
    let lines: Vec<&str> = out.lines().collect();
    let mut open = 0;
    for (i, l) in lines.iter().enumerate() {
        let deep = (l.len() - l.trim_start().len()) / 2;
        if deep > open {
            all += " { ";
        } else if i > 0 {
            all += &" }".repeat(open - deep);
            all += "; ";
        }
        open = deep;
        all += l.trim_start();
    }
    all + &" }".repeat(open)
}

/// The values in parentheses, but for what is usual.
fn given(w: &Words, row: Option<&Row>, args: &[X]) -> String {
    let (mut out, mut skipped) = (vec![], false);
    for (i, a) in args.iter().enumerate() {
        let p = row.and_then(|r| r.params.get(i));
        if p.is_some_and(|p| p.usual.as_ref() == Some(a)) {
            skipped = true;
            continue;
        }
        let v = say(w, a, p.map_or("", |p| &p.kind), LOOSE);
        out.push(if skipped { format!("{}: {v}", p.map_or("", |p| &p.name)) } else { v });
    }
    if out.is_empty() { String::new() } else { format!("({})", out.join(", ")) }
}
/// A text as Java writes it, and we do too.
pub(super) fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            '\n' => out += "\\n",
            '\t' => out += "\\t",
            c => out.push(c),
        }
    }
    out + "\""
}
/// Whether a text is mana symbols and nothing else.
fn mana(s: &str) -> bool {
    !s.is_empty() && s.starts_with('{') && s.ends_with('}') && s[1..s.len() - 1].split("}{").all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'/'))
}
/// Whether something is called like what a method calls its own: a, b, c and so on.
fn local(n: &str) -> bool {
    n.starts_with(|c: char| c.is_ascii_lowercase()) && n[1..].bytes().all(|b| b.is_ascii_digit())
}
pub fn say(w: &Words, x: &X, kind: &str, tight: u8) -> String {
    let go = |x: &X| say(w, x, "", LOOSE);
    let hold = |x: &X| say(w, x, "", TIGHT);
    let part = |s: String, at: u8| if at < tight { format!("({s})") } else { s };
    match x {
        X::Null => "nothing".into(),
        X::Bool(b) => if *b { "yes" } else { "no" }.into(),
        X::Int(i) => part(i.to_string(), if *i < 0 { 8 } else { TIGHT }),
        X::Long(i) => format!("{i}L"),
        X::Dbl(d) => format!("{d}d"),
        X::Char(c) => format!("'{}'", if *c == '\'' || *c == '\\' { format!("\\{c}") } else { c.to_string() }),
        X::Str(s) if kind == "mana" && mana(s) => s.clone(),
        X::Str(s) => quoted(s),
        X::Var(n) => n.clone(),
        X::One(e, v) if e == kind && !local(v) => v.clone(),
        X::One(e, v) => format!("{e}.{v}"),
        X::List(v) => format!("[{}]", v.iter().map(|x| say(w, x, kind.trim_matches(['[', ']']), LOOSE)).collect::<Vec<_>>().join(", ")),
        // A word that is called like a value of the enum that belongs here.
        X::Word(n, args) => {
            let args = given(w, w.free(n), args);
            let doubt = args.is_empty() && (own(n) || w.kind(kind).is_some_and(|e| e.values.iter().any(|v| v.0 == *n)));
            format!("{n}{}", if doubt { "()" } else { &args })
        }
        X::Dot(on, n, args) if **on == X::var("$") => format!("{n}{}", given(w, w.said(n), args)),
        // A field of something of the card's own.
        X::Dot(on, n, _) if mine(n) && !n.starts_with("my_") => format!("{}.{n}", hold(on)),
        X::Dot(on, n, args) => {
            let args = given(w, w.said(n), args);
            format!("{}.{n}{}", hold(on), if args.is_empty() { "()" } else { &args })
        }
        X::With(a, mods) => part(format!("{} with [{}]", hold(a), mods.iter().map(go).collect::<Vec<_>>().join(", ")), LOOSE),
        X::Un(o, a) => part(if o == "!" { format!("not {}", hold(a)) } else { format!("{o}{}", hold(a)) }, 8),
        X::Bin(o, l, r) => {
            let (_, ours, at) = OPS.iter().find(|p| p.0 == o).copied().unwrap_or(("", "?", 0));
            // Both sides of `and` read from the left, as Java has it.
            part(format!("{} {ours} {}", say(w, l, "", at), say(w, r, "", at + 1)), at)
        }
        X::If(c, y, n) => format!("(if {} then {} else {})", go(c), go(y), go(n)),
        X::Set(o, l, r) => part(format!("{} {o} {}", go(l), go(r)), LOOSE),
        X::Step(o, true, a) => part(format!("{o}{}", hold(a)), 8),
        X::Step(o, false, a) => part(format!("{}{o}", hold(a)), 8),
        X::As(t, a) => format!("({} as {t})", hold(a)),
        X::Is(a, t) => part(format!("{} is {t}", hold(a)), 4),
        X::Of(t) => format!("type {t}"),
        X::At(a, i) => format!("{}[{}]", hold(a), go(i)),
        X::Fn(p, b) => {
            let b = match b.as_slice() {
                [St::Give(Some(x))] => go(x),
                b => format!("{{ {} }}", inline(w, b)),
            };
            part(format!("({}) => {b}", p.join(", ")), LOOSE)
        }
        // None of these is left once everything has its word.
        X::Class(_) | X::Get(..) | X::Call(..) | X::New(..) | X::Array(..) | X::Ref(..) | X::Obj(_) | X::Hole(_) | X::Rest(_) => format!("<{}>", super::java::brief(x)),
    }
}

// Reading.

#[derive(Clone, Debug, PartialEq)]
enum T {
    Id(String),
    Num(String),
    Str(String),
    Char(char),
    Mana(String),
    Op(&'static str),
    End,
}
const SIGNS: &[&str] = &[">>>", ">>", "<<", "=>", "==", "!=", "<=", ">=", "++", "--", "+=", "-=", "*=", "/=", "|=", "&=", "(", ")", "[", "]", ",", ":", ";", ".", "=", "<", ">", "+", "-", "*", "/", "%", "|", "&", "^", "~", "{", "}"];
fn lex(s: &str) -> R<Vec<T>> {
    let c: Vec<char> = s.chars().collect();
    let (mut i, mut out) = (0, vec![]);
    while i < c.len() {
        let from = i;
        if c[i] == ' ' {
            i += 1;
        } else if c[i].is_alphabetic() || c[i] == '_' || c[i] == '$' {
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_' || c[i] == '$') {
                i += 1;
            }
            out.push(T::Id(c[from..i].iter().collect()));
        } else if c[i].is_ascii_digit() {
            while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '.' && c.get(i + 1).is_some_and(|c| c.is_ascii_digit())) {
                i += 1;
            }
            out.push(T::Num(c[from..i].iter().collect()));
        } else if c[i] == '"' || c[i] == '\'' {
            let mut text = String::new();
            i += 1;
            while *c.get(i).ok_or("a text without an end")? != c[from] {
                if c[i] == '\\' {
                    i += 1;
                    text.push(match c.get(i).ok_or("a text without an end")? { 'n' => '\n', 't' => '\t', c => *c });
                } else {
                    text.push(c[i]);
                }
                i += 1;
            }
            i += 1;
            out.push(if c[from] == '"' { T::Str(text) } else { T::Char(text.chars().next().ok_or("no character")?) });
        } else if c[i] == '{' && c.get(i + 1).is_some_and(|c| *c != ' ') {
            while c.get(i) == Some(&'{') && c.get(i + 1) != Some(&' ') {
                i += c[i..].iter().position(|c| *c == '}').ok_or("mana without an end")? + 1;
            }
            out.push(T::Mana(c[from..i].iter().collect()));
        } else {
            let op = SIGNS.iter().find(|o| c[i..].starts_with(&o.chars().collect::<Vec<_>>())).ok_or(format!("what is {}?", c[i]))?;
            i += op.len();
            out.push(T::Op(op));
        }
    }
    out.push(T::End);
    Ok(out)
}
struct P<'a> {
    w: &'a Words,
    t: Vec<T>,
    i: usize,
}
/// One value, where one of this kind belongs.
pub fn value(w: &Words, s: &str, kind: &str) -> R<X> {
    let mut p = P { w, t: lex(s)?, i: 0 };
    let x = p.expr(0, kind)?;
    p.end()?;
    Ok(x)
}
impl P<'_> {
    fn is(&self, o: &str) -> bool {
        matches!(self.t.get(self.i), Some(T::Op(p)) if *p == o)
    }
    fn word(&self, w: &str) -> bool {
        matches!(self.t.get(self.i), Some(T::Id(p)) if p == w)
    }
    fn eat(&mut self, o: &str) -> bool {
        let is = self.is(o) || self.word(o);
        self.i += is as usize;
        is
    }
    fn need(&mut self, o: &str) -> R<()> {
        if self.eat(o) { Ok(()) } else { Err(format!("{o} belongs before {:?}", self.t.get(self.i))) }
    }
    fn id(&mut self) -> R<String> {
        match self.t.get(self.i) {
            Some(T::Id(n)) => {
                self.i += 1;
                Ok(n.clone())
            }
            t => Err(format!("a name belongs before {t:?}")),
        }
    }
    fn end(&self) -> R<()> {
        if self.t[self.i] == T::End { Ok(()) } else { Err(format!("nothing belongs before {:?}", self.t[self.i])) }
    }
    fn ty(&mut self) -> R<String> {
        let mut t = self.id()?;
        while self.is("[") && matches!(self.t.get(self.i + 1), Some(T::Op("]"))) {
            self.i += 2;
            t += "[]";
        }
        Ok(t)
    }
    /// `name: type, ...)`
    fn params(&mut self) -> R<Vec<(String, String)>> {
        let mut out = vec![];
        while !self.eat(")") {
            let n = self.id()?;
            self.need(":")?;
            out.push((n, self.ty()?));
            self.eat(",");
        }
        Ok(out)
    }

    fn expr(&mut self, least: u8, kind: &str) -> R<X> {
        let bx = Box::new;
        if self.eat("not") {
            return Ok(X::Un("!".into(), bx(self.expr(TIGHT, "")?))).and_then(|x| self.after(x, least));
        }
        if self.is("-") || self.is("~") {
            let o = if self.is("-") { "-" } else { "~" };
            self.i += 1;
            // There is one more of them below zero than above.
            if o == "-" && self.t[self.i] == T::Num(LEAST.into()) {
                self.i += 1;
                return self.after(X::Int(-(1 << 31)), least);
            }
            let x = match self.expr(TIGHT, "")? {
                X::Int(i) if o == "-" => X::Int(-i),
                x => X::Un(o.into(), bx(x)),
            };
            return self.after(x, least);
        }
        if self.is("++") || self.is("--") {
            let o = if self.is("++") { "++" } else { "--" };
            self.i += 1;
            let x = X::Step(o.into(), true, bx(self.expr(TIGHT, "")?));
            return self.after(x, least);
        }
        let x = self.tail(kind)?;
        self.after(x, least)
    }
    /// What stands between two values.
    fn after(&mut self, mut l: X, least: u8) -> R<X> {
        let bx = Box::new;
        if least >= TIGHT {
            return Ok(l);
        }
        loop {
            let op = match &self.t[self.i] {
                T::Op(o) => o.to_string(),
                T::Id(o) => o.clone(),
                _ => return Ok(l),
            };
            if let Some((java, _, at)) = OPS.iter().find(|p| p.1 == op) {
                if *at < least {
                    return Ok(l);
                }
                self.i += 1;
                let r = self.expr(at + 1, "")?;
                l = X::Bin(java.to_string(), bx(l), bx(r));
            } else if op == "is" && matches!(l, X::Un(..)) {
                return Err("what is not so belongs in parentheses".into());
            } else if op == "is" && least <= 4 {
                self.i += 1;
                l = X::Is(bx(l), self.ty()?);
            } else if op == "with" && least == LOOSE {
                self.i += 1;
                self.need("[")?;
                let mut mods = vec![];
                while !self.eat("]") {
                    mods.push(self.done()?);
                    self.eat(",");
                }
                l = X::With(bx(l), mods);
            } else if ["=", "+=", "-=", "*=", "/=", "|=", "&="].contains(&op.as_str()) && least == LOOSE {
                self.i += 1;
                l = X::Set(op, bx(l), bx(self.expr(LOOSE, "")?));
            } else {
                return Ok(l);
            }
        }
    }
    /// Something done to what is being made.
    fn done(&mut self) -> R<X> {
        let n = self.id()?;
        let args = self.args(&n, self.w.said(&n))?;
        let x = X::Dot(Box::new(X::var("$")), n, args);
        // Where all of it is on one line, what is done to a part comes right after it.
        if self.word("with") { self.after(x, LOOSE) } else { Ok(x) }
    }
    /// The values after a word, with the usual ones where none is given.
    fn args(&mut self, word: &str, row: Option<&Row>) -> R<Vec<X>> {
        let mut plain = vec![];
        let Some(row) = row else {
            if !own(word) && !mine(word) {
                return Err(format!("no such word: {word}"));
            }
            if self.eat("(") {
                while !self.eat(")") {
                    plain.push(self.expr(LOOSE, "")?);
                    self.eat(",");
                }
            }
            return Ok(plain);
        };
        let mut got: Vec<Option<X>> = row.params.iter().map(|_| None).collect();
        if self.eat("(") {
            let mut next = 0;
            while !self.eat(")") {
                if let (T::Id(n), Some(T::Op(":"))) = (&self.t[self.i], self.t.get(self.i + 1)) {
                    next = row.params.iter().position(|p| p.name == *n).ok_or(format!("{word} has no {n}"))?;
                    self.i += 2;
                }
                let p = row.params.get(next).ok_or(format!("too much for {word}"))?;
                if got[next].is_some() {
                    return Err(format!("{word} is told its {} twice", p.name));
                }
                got[next] = Some(self.expr(LOOSE, &p.kind)?);
                next += 1;
                if !self.is(")") {
                    self.need(",")?;
                }
            }
        }
        got.into_iter().zip(&row.params).map(|(x, p)| x.or_else(|| p.usual.clone()).ok_or(format!("{word} needs its {}", p.name))).collect()
    }
    fn tail(&mut self, kind: &str) -> R<X> {
        let bx = Box::new;
        let mut x = self.single(kind)?;
        loop {
            if self.eat(".") {
                let n = self.id()?;
                let args = self.args(&n, self.w.said(&n))?;
                x = X::Dot(bx(x), n, args);
            } else if self.is("[") {
                self.i += 1;
                x = X::At(bx(x), bx(self.expr(LOOSE, "")?));
                self.need("]")?;
            } else if self.is("++") || self.is("--") {
                x = X::Step(if self.is("++") { "++" } else { "--" }.into(), false, bx(x));
                self.i += 1;
            } else {
                return Ok(x);
            }
        }
    }
    fn single(&mut self, kind: &str) -> R<X> {
        let bx = Box::new;
        let t = self.t[self.i].clone();
        self.i += 1;
        Ok(match t {
            T::Str(s) | T::Mana(s) => X::Str(s),
            T::Char(c) => X::Char(c),
            T::Num(n) => match (n.strip_suffix('L'), n.strip_suffix('d')) {
                (Some(l), _) => X::Long(l.parse().map_err(|_| "a wrong number")?),
                (_, Some(d)) => X::Dbl(format!("{:?}", d.parse::<f64>().map_err(|_| "a wrong number")?)),
                _ => X::Int(n.parse().ok().filter(|n| *n < 1 << 31).ok_or("a wrong number")?),
            },
            T::Op("[") => {
                let inside = kind.trim_matches(['[', ']']).to_string();
                let mut v = vec![];
                while !self.eat("]") {
                    v.push(self.expr(LOOSE, &inside)?);
                    if !self.is("]") {
                        self.need(",")?;
                    }
                }
                X::List(v)
            }
            T::Op("(") => {
                // Names and then `=>`: something to be done with them.
                let close = self.t[self.i..].iter().position(|t| *t == T::Op(")")).ok_or("a parenthesis is open")? + self.i;
                let names = self.t[self.i..close].iter().all(|t| matches!(t, T::Id(_) | T::Op(",")));
                if names && self.t.get(close + 1) == Some(&T::Op("=>")) {
                    let p = self.t[self.i..close].iter().filter_map(|t| if let T::Id(n) = t { Some(n.clone()) } else { None }).collect();
                    self.i = close + 2;
                    return Ok(X::Fn(p, if self.eat("{") { self.inside()? } else { vec![St::Give(Some(self.expr(LOOSE, "")?))] }));
                }
                if self.eat("if") {
                    let c = self.expr(LOOSE, "")?;
                    self.need("then")?;
                    let y = self.expr(LOOSE, "")?;
                    self.need("else")?;
                    let n = self.expr(LOOSE, "")?;
                    self.need(")")?;
                    return Ok(X::If(bx(c), bx(y), bx(n)));
                }
                let x = self.expr(LOOSE, "")?;
                let x = if self.eat("as") { X::As(self.ty()?, bx(x)) } else { x };
                self.need(")")?;
                x
            }
            T::Id(n) => match n.as_str() {
                "nothing" => X::Null,
                "yes" => X::Bool(true),
                "no" => X::Bool(false),
                "type" => X::Of(self.ty()?),
                _ => {
                    let one = |e: &Enum, v: &str| e.values.iter().any(|x| x.0 == v).then(|| X::One(e.word.clone(), v.into()));
                    if let Some(x) = self.w.kind(kind).filter(|_| !self.is("(") && !self.is(".") && !local(&n)).and_then(|e| one(e, &n)) {
                        return Ok(x);
                    }
                    if let (Some(e), true, Some(T::Id(v))) = (self.w.kind(&n), self.is("."), self.t.get(self.i + 1)) {
                        let x = one(e, v).ok_or(format!("{n} has no {v}"))?;
                        self.i += 2;
                        return Ok(x);
                    }
                    if own(&n) && !self.is("(") || self.w.free(&n).is_none() && !own(&n) {
                        return Ok(X::Var(n));
                    }
                    let args = self.args(&n, self.w.free(&n))?;
                    X::Word(n, args)
                }
            },
            t => return Err(format!("a value belongs before {t:?}")),
        })
    }
    /// Statements up to the brace that ends them.
    fn inside(&mut self) -> R<Vec<St>> {
        let mut out = vec![];
        while !self.eat("}") {
            let (s, open) = self.stmt()?;
            let b = if open { self.need("{").and_then(|_| self.inside())? } else { vec![] };
            put(&mut out, s, b)?;
            self.eat(";");
        }
        Ok(out)
    }
    /// One line of a method, and whether something belongs below it.
    fn stmt(&mut self) -> R<(Line, bool)> {
        if let (T::Id(n), Some(T::Op(":"))) = (self.t[self.i].clone(), self.t.get(self.i + 1)) {
            self.i += 2;
            let t = self.ty()?;
            let x = if self.eat("=") { Some(self.expr(LOOSE, "")?) } else { None };
            return Ok((Line::St(St::Let(n, t, x)), false));
        }
        if self.eat("if") {
            return Ok((Line::St(St::If(self.expr(LOOSE, "")?, vec![], vec![])), true));
        }
        if self.eat("else") {
            return Ok((Line::Else, true));
        }
        if self.eat("for") {
            let n = self.id()?;
            self.need(":")?;
            let t = self.ty()?;
            self.need("in")?;
            return Ok((Line::St(St::Each(n, t, self.expr(LOOSE, "")?, vec![])), true));
        }
        if self.eat("while") {
            return Ok((Line::St(St::While(self.expr(LOOSE, "")?, vec![])), true));
        }
        if self.eat("again") {
            self.need("while")?;
            return Ok((Line::St(St::Until(vec![], self.expr(LOOSE, "")?)), true));
        }
        if self.eat("from") {
            self.need("{")?;
            let i = self.inside()?;
            self.need("while")?;
            let c = if self.word("then") { None } else { Some(self.expr(LOOSE, "")?) };
            self.need("then")?;
            self.need("{")?;
            let u = self.inside()?.into_iter().map(|s| if let St::Do(x) = s { Ok(x) } else { Err("only something to do belongs here".to_string()) }).collect::<R<_>>()?;
            return Ok((Line::St(St::For(i, c, u, vec![])), true));
        }
        if self.eat("switch") {
            return Ok((Line::St(St::Switch(self.expr(LOOSE, "")?, vec![])), true));
        }
        if self.eat("case") {
            let mut l = vec![self.expr(LOOSE, "")?];
            while self.eat(",") {
                l.push(self.expr(LOOSE, "")?);
            }
            return Ok((Line::Arm(l), true));
        }
        if self.eat("otherwise") {
            return Ok((Line::Arm(vec![]), true));
        }
        if self.eat("give") {
            let x = if matches!(self.t[self.i], T::End | T::Op("}") | T::Op(";")) { None } else { Some(self.expr(LOOSE, "")?) };
            return Ok((Line::St(St::Give(x)), false));
        }
        if self.eat("throw") {
            return Ok((Line::St(St::Throw(self.expr(LOOSE, "")?)), false));
        }
        if self.eat("break") {
            return Ok((Line::St(St::Break), false));
        }
        if self.eat("next") {
            return Ok((Line::St(St::Next), false));
        }
        Ok((Line::St(St::Do(self.expr(LOOSE, "")?)), false))
    }
}
enum Line {
    St(St),
    Else,
    Arm(Vec<X>),
}
/// Adds a statement with what is below it.
fn put(out: &mut Vec<St>, s: Line, b: Vec<St>) -> R<()> {
    out.push(match s {
        Line::Else => match out.last_mut() {
            Some(St::If(_, _, n)) if n.is_empty() => {
                *n = b;
                return Ok(());
            }
            _ => return Err("an else without its if".into()),
        },
        // One by itself, until what it belongs to is there.
        Line::Arm(l) => St::Switch(X::Null, vec![(l, b)]),
        Line::St(St::Switch(x, _)) => {
            let arm = |s| if let St::Switch(X::Null, a) = s { Ok(a) } else { Err("only a case belongs here".to_string()) };
            St::Switch(x, b.into_iter().map(arm).collect::<R<Vec<_>>>()?.concat())
        }
        Line::St(St::If(c, _, _)) => St::If(c, b, vec![]),
        Line::St(St::Each(n, t, x, _)) => St::Each(n, t, x, b),
        Line::St(St::While(c, _)) => St::While(c, b),
        Line::St(St::Until(_, c)) => St::Until(b, c),
        Line::St(St::For(i, c, u, _)) => St::For(i, c, u, b),
        Line::St(s) => s,
    });
    Ok(())
}

struct Lines<'a> {
    w: &'a Words,
    all: Vec<(usize, usize, &'a str)>,
    i: usize,
}
/// What the least number has after its minus.
const LEAST: &str = "2147483648";
pub fn read(w: &Words, text: &str) -> R<Card> {
    let all: Vec<_> = text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()).map(|(n, l)| (n + 1, l.len() - l.trim_start().len(), l.trim())).collect();
    if let Some((n, _, l)) = all.iter().find(|l| l.1 % 2 != 0) {
        return Err(format!("line {n}: it is neither at one depth nor at the next: {l}"));
    }
    if all.is_empty() {
        return Err("there is nothing in it".into());
    }
    let all = all.into_iter().map(|(n, deep, l)| (n, deep / 2, l)).collect();
    let mut l = Lines { w, all, i: 0 };
    let card = l.card().map_err(|e| {
        let (n, _, line) = l.all.get(l.i).or(l.all.last()).copied().unwrap_or_default();
        format!("line {n}: {e}: {line}")
    })?;
    super::bound::check(w, &card)?;
    Ok(card)
}
/// What its last line says that the engine mended in it, if it does.
pub fn mark(text: &str) -> Option<&str> {
    text.trim_end().rsplit('\n').next()?.strip_prefix("mended = \"")?.strip_suffix('"')
}
impl Lines<'_> {
    fn deep(&self) -> Option<usize> {
        self.all.get(self.i).map(|l| l.1)
    }
    fn p(&self) -> R<P<'_>> {
        Ok(P { w: self.w, t: lex(self.all[self.i].2)?, i: 0 })
    }
    fn card(&mut self) -> R<Card> {
        let (mut parts, mut all, mut mended) = (vec![], vec![], None);
        while self.i < self.all.len() {
            if self.deep() != Some(0) {
                return Err("this belongs to nothing".into());
            }
            if self.i + 1 == self.all.len() && !parts.is_empty() {
                if let Some(m) = mark(self.all[self.i].2) {
                    mended = Some(m.into());
                    break;
                }
            }
            let mut part = Part { name: "card".into(), ..Default::default() };
            let mut p = self.p()?;
            if matches!(p.t.first(), Some(T::Id(n)) if shared(n)) {
                all.push(self.named(1)?);
                continue;
            }
            if !parts.is_empty() {
                part.name = p.id()?;
                if p.eat("(") {
                    part.params = p.params()?;
                }
                p.need("=")?;
            }
            part.make = p.expr(LOOSE, "")?;
            p.end()?;
            self.i += 1;
            while self.deep() == Some(1) {
                self.member(&mut part)?;
            }
            parts.push(part);
        }
        if parts.is_empty() {
            return Err("there is no card".into());
        }
        Ok(Card { parts, shared: all, mended })
    }
    /// `name = something`, with what is done to it below.
    fn named(&mut self, deep: usize) -> R<(String, X)> {
        let mut p = self.p()?;
        p.eat("let");
        let n = p.id()?;
        p.need("=")?;
        let x = p.expr(LOOSE, "")?;
        p.end()?;
        self.i += 1;
        let mods = self.below(deep)?;
        Ok((n, if mods.is_empty() { x } else { X::With(Box::new(x), mods) }))
    }
    fn member(&mut self, part: &mut Part) -> R<()> {
        let mut p = self.p()?;
        if p.eat("no_copy") {
            p.end()?;
            part.copy = Copy::None;
            self.i += 1;
        } else if p.eat("copying") {
            p.end()?;
            self.i += 1;
            part.copy = Copy::From(self.block(2)?);
        } else if p.eat("own_copy") {
            p.end()?;
            self.i += 1;
            part.copy = Copy::Own(self.block(2)?);
        } else if p.eat("making") {
            p.end()?;
            self.i += 1;
            part.begin = self.block(2)?;
        } else if p.eat("also") {
            part.also.push(p.ty()?);
            while p.eat(",") {
                part.also.push(p.ty()?);
            }
            p.end()?;
            self.i += 1;
        } else if p.eat("single") {
            p.end()?;
            part.single = true;
            self.i += 1;
        } else if p.eat("let") {
            part.lets.push(self.named(2)?);
        } else if p.eat("on") {
            let word = p.id()?;
            let own = if p.eat("(") {
                let params = p.params()?;
                p.need(":")?;
                Some((params, p.ty()?))
            } else {
                None
            };
            let fixed = p.eat("static");
            p.end()?;
            self.i += 1;
            let body = self.block(2)?;
            part.methods.push(Method { word, own, fixed, body });
        } else if p.t.get(1) == Some(&T::Op(":")) {
            let name = p.id()?;
            p.i += 1;
            let ty = p.ty()?;
            let first = if p.eat("=") { Some(p.expr(LOOSE, "")?) } else { None };
            let copied = p.eat("copied");
            p.end()?;
            self.i += 1;
            part.fields.push(super::card::Field { name, ty, first, copied });
        } else if [Some(&T::Op("=")), Some(&T::Op("."))].contains(&p.t.get(1)) {
            part.mods.push(p.expr(LOOSE, "")?);
            p.end()?;
            self.i += 1;
        } else {
            let m = self.done(1)?;
            part.mods.push(m);
        }
        Ok(())
    }
    fn below(&mut self, deep: usize) -> R<Vec<X>> {
        let mut out = vec![];
        while self.deep() == Some(deep) {
            out.push(self.done(deep)?);
        }
        Ok(out)
    }
    fn done(&mut self, deep: usize) -> R<X> {
        let mut p = self.p()?;
        let m = p.done()?;
        p.end()?;
        self.i += 1;
        let mods = self.below(deep + 1)?;
        let X::Dot(on, n, mut args) = m else { return Err("what is done to a part belongs on the lines below it".into()) };
        if self.w.said(&n).is_some_and(|r| matches!(r.sort, Sort::Sub(_))) {
            return Ok(X::With(Box::new(X::Dot(on, n, args)), mods));
        }
        if !mods.is_empty() {
            let [x] = &mut args[..] else { return Err(format!("nothing in {n} that this could be done to")) };
            *x = X::With(Box::new(std::mem::replace(x, X::Null)), mods);
        }
        Ok(X::Dot(on, n, args))
    }
    fn block(&mut self, deep: usize) -> R<Vec<St>> {
        let mut out = vec![];
        while self.deep() == Some(deep) {
            let mut p = self.p()?;
            let (s, open) = p.stmt()?;
            p.end()?;
            self.i += 1;
            let b = if open { self.block(deep + 1)? } else { vec![] };
            put(&mut out, s, b)?;
        }
        Ok(out)
    }
}
