//! Whether every name in a definition stands for something, and every class of the card's own gets what it is
//! made from. Otherwise that would be found out only when the game gets there.
use super::card::{Card, Copy, Part};
use super::tree::*;
use super::words::{mine, own, Words};

struct Names<'a> {
    known: Vec<&'a str>,
    parts: &'a [Part],
}
impl<'a> Names<'a> {
    /// Looks at something with these names besides.
    fn with(&mut self, more: impl IntoIterator<Item = &'a str>, f: impl FnOnce(&mut Self) -> R<()>) -> R<()> {
        let n = self.known.len();
        self.known.extend(more);
        let done = f(self);
        self.known.truncate(n);
        done
    }
    fn x(&mut self, x: &'a X) -> R<()> {
        match x {
            X::Var(n) if !self.known.contains(&n.as_str()) => Err(format!("nothing is called {n} here")),
            X::Word(n, v) if own(n) => {
                let p = self.parts.iter().find(|p| p.name == *n).ok_or(format!("there is no {n}"))?;
                if p.params.len() != v.len() {
                    return Err(format!("{n} is made from {} things, and gets {}", p.params.len(), v.len()));
                }
                v.iter().try_for_each(|x| self.x(x))
            }
            X::Dot(on, n, v) if mine(n) => {
                if !self.parts.iter().any(|p| p.fields.iter().any(|f| f.name == *n) || p.methods.iter().any(|m| m.word == *n)) {
                    return Err(format!("nothing has a {n}"));
                }
                self.x(on)?;
                v.iter().try_for_each(|x| self.x(x))
            }
            // What is done to something speaks of it.
            X::With(on, v) => {
                self.x(on)?;
                self.with(["$", "itself"], |s| v.iter().try_for_each(|x| s.x(x)))
            }
            X::Fn(p, b) => self.with(p.iter().map(|p| p.as_str()), |s| s.block(b)),
            x => x.parts().into_iter().try_for_each(|x| self.x(x)),
        }
    }
    fn block(&mut self, b: &'a [St]) -> R<()> {
        self.with([], |s| s.run(b))
    }
    /// The same without forgetting at the end what is declared in it.
    fn run(&mut self, b: &'a [St]) -> R<()> {
        for s in b {
            match s {
                St::Let(n, _, x) => {
                    x.iter().try_for_each(|x| self.x(x))?;
                    self.known.push(n);
                }
                St::Do(x) | St::Throw(x) | St::Give(Some(x)) => self.x(x)?,
                St::If(c, y, n) => {
                    self.x(c)?;
                    self.block(y)?;
                    self.block(n)?;
                }
                St::Each(n, _, x, b) => {
                    self.x(x)?;
                    self.with([n.as_str()], |s| s.block(b))?;
                }
                St::While(x, b) | St::Until(b, x) => {
                    self.x(x)?;
                    self.block(b)?;
                }
                St::For(i, c, u, b) => self.with([], |s| {
                    s.run(i)?;
                    c.iter().chain(u).try_for_each(|x| s.x(x))?;
                    s.block(b)
                })?,
                St::Switch(X::Null, _) => return Err("a case without its switch".into()),
                St::Switch(x, arms) => {
                    self.x(x)?;
                    for (labels, b) in arms {
                        // The name of a value says by itself which it is.
                        labels.iter().filter(|l| !matches!(l, X::Var(_))).try_for_each(|l| self.x(l))?;
                        self.block(b)?;
                    }
                }
                St::Give(None) | St::Break | St::Next => {}
            }
        }
        Ok(())
    }
    fn part(&mut self, w: &'a Words, p: &'a Part) -> R<()> {
        let fields = || p.fields.iter().map(|f| f.name.as_str());
        // What every card is given, and what is given to one of its own classes.
        let params = if p.name == "card" { ["ownerId", "setInfo"].to_vec() } else { p.params.iter().map(|p| p.0.as_str()).collect() };
        // A field gets its first value before anything that the class is given is there.
        self.with(fields(), |s| p.fields.iter().flat_map(|f| &f.first).try_for_each(|x| s.x(x)))?;
        self.with(params, |s| {
            s.x(&p.make)?;
            s.with(fields(), |s| {
                for (n, x) in &p.lets {
                    s.x(x)?;
                    s.known.push(n);
                }
                s.with(["$", "itself"], |s| p.mods.iter().try_for_each(|m| s.x(m)))?;
                s.block(&p.begin)
            })
        })?;
        self.with(fields(), |s| {
            match &p.copy {
                Copy::From(b) => s.with(["old"], |s| s.block(b))?,
                Copy::Own(b) => s.block(b)?,
                Copy::Usual | Copy::None => {}
            }
            for m in &p.methods {
                let given: Vec<&str> = match &m.own {
                    Some((all, _)) => all.iter().map(|p| p.0.as_str()).collect(),
                    None => w.ons.iter().filter(|o| o.word == m.word).flat_map(|o| &o.params).map(|p| p.as_str()).collect(),
                };
                s.with(given, |s| s.block(&m.body)).map_err(|e| format!("on {}: {e}", m.word))?;
            }
            Ok(())
        })
    }
}
pub fn check(w: &Words, c: &Card) -> R<()> {
    // The card's own class is `part0` wherever it is spoken of.
    let parts = c.parts.iter().map(|p| if own(&p.name) { p.name.as_str() } else { "part0" });
    let mut names = Names { known: c.shared.iter().map(|s| s.0.as_str()).chain(parts).collect(), parts: &c.parts };
    c.shared.iter().try_for_each(|(n, x)| names.x(x).map_err(|e| format!("{n}: {e}")))?;
    names.known.extend(["this", "super"]);
    c.parts.iter().try_for_each(|p| names.part(w, p).map_err(|e| format!("{}: {e}", p.name)))
}
