//! From Java's syntax to the tree, with the names of locals and fields taken away.
use super::lib::{Lib, Names};
use super::tree::*;
use super::words::camel;
use crate::java::ast::*;
use crate::java::sym::{intern, Sym};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// What a class of the card's own goes by here. No class of XMage's or Java's ends in this, so that none is ever
/// taken for one that is called the same.
pub const OWN: &str = "\u{2032}";
pub fn own_name(class: &str) -> String {
    format!("{class}{OWN}")
}

/// What names mean in some place of a file.
#[derive(Clone)]
pub struct Scope<'a> {
    names: Arc<Names>,
    /// XMage's classes, to tell one inside another from a value.
    lib: Option<&'a Lib>,
    locals: Vec<(Sym, String)>,
    /// How many locals have had a name so far.
    given: usize,
    /// The class's own fields, and its constants with the class they are in.
    pub fields: HashMap<Sym, String>,
    pub consts: HashMap<Sym, String>,
    /// Classes inside this one, what it is built on and what it is inside of, which it can name by themselves.
    pub near: Inner,
    /// For each of the card's own classes, those that can be named with it in front.
    pub inner: Arc<HashMap<String, Inner>>,
    /// What the file brings in from classes by its name alone, and those classes.
    pub statics: HashMap<Sym, String>,
    /// All of the card's own classes.
    pub own: Vec<Arc<ClassDecl>>,
    /// The locals around a class that is made in the middle of an expression.
    pub around: HashSet<Sym>,
    /// Those classes, with what was around them. They have no names of their own, so they get one here.
    pub made: Arc<Mutex<Vec<Made>>>,
}
/// Classes by what they are called in some place.
pub type Inner = HashMap<String, String>;
pub struct Made {
    pub decl: Arc<ClassDecl>,
    pub around: HashSet<Sym>,
}
impl<'a> Scope<'a> {
    pub fn new(names: Arc<Names>, lib: Option<&'a Lib>) -> Scope<'a> {
        Scope { statics: names.statics.clone(), names, lib, locals: vec![], given: 0, fields: Default::default(), consts: Default::default(), near: Default::default(), inner: Default::default(), own: vec![], around: Default::default(), made: Default::default() }
    }
    pub fn bind(&mut self, n: Sym, to: &str) {
        self.locals.push((n, to.into()));
    }
    /// A new local. They are a, b, c and so on in the order they come up, whatever they are called there.
    pub fn local(&mut self, n: Sym) -> String {
        let to = letter(self.given);
        self.given += 1;
        self.bind(n, &to);
        to
    }
    /// The one name that a class goes by, whatever it is called here. One of the card's own has no other in front.
    pub fn class(&self, n: Sym) -> String {
        let n = n.str();
        // By its whole name. With the package of this file that is one of its own, if it has one called so.
        if n.contains('.') && n.starts_with(|c: char| c.is_ascii_lowercase()) {
            // None of them is in a file of XMage's.
            let own = self.names.here(n).map(|(c, rest)| (own_name(&c), rest)).filter(|c| self.inner.contains_key(&c.0));
            return own.map_or_else(|| self.names.class(n), |(c, rest)| self.further(c, &rest));
        }
        let (first, rest) = n.split_once('.').unwrap_or((n, ""));
        let class = self.near.get(first).cloned().unwrap_or_else(|| self.names.class(first));
        self.further(class, rest)
    }
    /// The one that `rest` is inside of a class.
    fn further(&self, class: String, rest: &str) -> String {
        rest.split('.').filter(|n| !n.is_empty()).fold(class, |c, n| self.inside(&c, n).unwrap_or(format!("{c}.{n}")))
    }
    /// The name of `Outer.Inner`, if there is such a class.
    fn inside(&self, class: &str, n: &str) -> Option<String> {
        if let Some(its) = self.inner.get(class) {
            return its.get(n).cloned();
        }
        let lib = self.lib?;
        match lib.class(class) {
            Some(_) => lib.inside(class).get(n).cloned(),
            // Of Java's own classes there is only the name to go by.
            None => camel(n).then(|| format!("{class}.{n}")),
        }
    }
    pub fn ty(&self, t: &Ty) -> String {
        self.class(t.name) + &"[]".repeat(t.dims as usize)
    }
    /// Whether anything that can be named here is called so, or a field of any class of the card's own.
    fn knows(&self, n: Sym) -> bool {
        let field = self.own.iter().any(|c| c.fields.iter().any(|f| f.name == n));
        field || self.around.contains(&n) || self.locals.iter().any(|l| l.0 == n) || self.consts.contains_key(&n) || self.statics.contains_key(&n)
    }
    /// Whether an enum has all of these values.
    fn are_values(&self, names: &[Sym]) -> bool {
        let own = |c: &Arc<ClassDecl>| names.iter().all(|n| c.consts.iter().any(|v| v.name == *n));
        self.own.iter().any(own) || self.lib.is_none_or(|l| l.are_values(names))
    }
    fn look(&self, n: Sym) -> X {
        if let Some((_, to)) = self.locals.iter().rev().find(|l| l.0 == n) {
            return X::Var(to.clone());
        }
        if let Some(to) = self.fields.get(&n) {
            return X::Var(to.clone());
        }
        if let Some(c) = self.consts.get(&n).or_else(|| self.statics.get(&n)) {
            return X::Get(Box::new(X::Class(c.clone())), n.to_string());
        }
        match self.names.own.contains(&n) || n.str().starts_with(|c: char| c.is_ascii_uppercase()) {
            true => X::Class(self.class(n)),
            false => X::Get(Box::new(X::var("this")), n.to_string()),
        }
    }
}
pub fn letter(n: usize) -> String {
    let l = (b'a' + (n % 26) as u8) as char;
    if n < 26 { l.to_string() } else { format!("{l}{}", n / 26) }
}

pub const SETS: &str = "something sets a constant of a class";
/// What is set. A constant of a class is what it is from the start, wherever it is used.
fn set(e: &Expr, sc: &mut Scope) -> R<X> {
    match expr(e, sc)? {
        X::Get(on, _) if matches!(*on, X::Class(_)) => Err(SETS.into()),
        x => Ok(x),
    }
}
pub fn expr(e: &Expr, sc: &mut Scope) -> R<X> {
    let bx = |x: X| Box::new(x);
    Ok(match &e.k {
        E::Null => X::Null,
        E::Bool(b) => X::Bool(*b),
        E::Int(i) => X::Int(*i as i64),
        E::Long(i) => X::Long(*i),
        E::Dbl(d) => X::Dbl(format!("{d:?}")),
        E::Char(c) => X::Char(*c),
        E::Str(s) => X::Str(s.to_string()),
        E::This => X::var("this"),
        E::Super => X::var("super"),
        E::Name(n) if sc.around.contains(n) && !sc.fields.contains_key(n) && !sc.locals.iter().any(|l| l.0 == *n) => {
            return Err(format!("a class made in the middle of an expression that uses the {n} around it"))
        }
        E::Name(n) => sc.look(*n),
        E::Field(o, n) => match expr(o, sc)? {
            X::Var(v) if v == "this" => match sc.fields.get(n) {
                Some(to) => X::Var(to.clone()),
                None if sc.consts.contains_key(n) => X::Get(bx(X::Class(sc.consts[n].clone())), n.to_string()),
                None => X::Get(bx(X::var("this")), n.to_string()),
            },
            o => {
                // A class by its whole name, or by the one it is inside of.
                let whole = package(&o).filter(|_| n.str().starts_with(|c: char| c.is_ascii_uppercase())).map(|p| sc.class(intern(&format!("{p}.{n}"))));
                match whole.or_else(|| if let X::Class(c) = &o { sc.inside(c, n.str()) } else { None }) {
                    Some(c) => X::Class(c),
                    None => X::Get(bx(o), n.to_string()),
                }
            }
        },
        E::Call(on, n, v) => {
            let on = match on {
                Some(o) => expr(o, sc)?,
                None => match sc.statics.get(n) {
                    Some(c) => X::Class(c.clone()),
                    None => X::var("this"),
                },
            };
            X::Call(bx(on), n.to_string(), exprs(v, sc)?)
        }
        E::New(None, t, v, None) => X::New(sc.class(t.name), exprs(v, sc)?),
        E::New(None, _, v, Some(c)) if v.is_empty() && c.inners.is_empty() => {
            let mut decl = (**c).clone();
            let mut made = sc.made.lock().unwrap();
            decl.name = intern(&own_name(&format!("Made {}", made.len() + 1)));
            let n = decl.name.to_string();
            made.push(Made { decl: Arc::new(decl), around: sc.around.iter().copied().chain(sc.locals.iter().map(|l| l.0)).collect() });
            X::New(n, vec![])
        }
        E::New(..) => return Err("a class made in the middle of an expression, from something or with one inside of it".into()),
        E::NewArray(..) => return Err("an array of a certain size".into()),
        E::ArrayLit(t, v) => X::Array(sc.ty(t), exprs(v, sc)?),
        E::Index(a, i) => X::At(bx(expr(a, sc)?), bx(expr(i, sc)?)),
        E::Un(o, a) => match (*o, expr(a, sc)?) {
            ("-", X::Int(i)) => X::Int(-i),
            ("+", a @ (X::Int(_) | X::Long(_) | X::Dbl(_))) => a,
            ("+", _) => return Err("a plus in front of something".into()),
            (o, a) => X::Un(o.into(), bx(a)),
        },
        E::IncDec(o, new, a) => X::Step(o.to_string(), *new, bx(set(a, sc)?)),
        E::Bin(o, l, r) => match (*o, expr(l, sc)?, expr(r, sc)?) {
            ("+", X::Str(l), X::Str(r)) => X::Str(l + &r),
            ("+", X::Bin(o, l, m), X::Str(r)) if o == "+" && matches!(*m, X::Str(_)) => {
                let X::Str(m) = *m else { unreachable!() };
                X::Bin(o, l, bx(X::Str(m + &r)))
            }
            (o, l, r) => X::Bin(o.into(), bx(l), bx(r)),
        },
        E::Assign(o, l, r) => X::Set(o.to_string(), bx(set(l, sc)?), bx(expr(r, sc)?)),
        E::Cond(c, y, n) => X::If(bx(expr(c, sc)?), bx(expr(y, sc)?), bx(expr(n, sc)?)),
        E::Cast(t, a) => X::As(sc.ty(t), bx(expr(a, sc)?)),
        E::InstanceOf(a, t) => X::Is(bx(expr(a, sc)?), sc.ty(t)),
        E::Lambda(p, body) => {
            let depth = sc.locals.len();
            let p = p.iter().map(|(n, _)| sc.local(*n)).collect();
            let body = match &**body {
                LambdaBody::Expr(e) => vec![St::Give(Some(expr(e, sc)?))],
                LambdaBody::Block(b) => stmts(b, sc)?,
            };
            sc.locals.truncate(depth);
            X::Fn(p, body)
        }
        E::MethodRef(a, n) => X::Ref(bx(expr(a, sc)?), n.to_string()),
        E::TypeRef(t) => X::Class(sc.ty(t)),
        E::ClassLit(t) => X::Of(sc.ty(t)),
    })
}
/// The package, if this is `mage.abilities` or the like.
fn package(x: &X) -> Option<String> {
    match x {
        X::Get(on, n) if **on == X::var("this") => ["mage", "java", "convoke"].contains(&n.as_str()).then(|| n.clone()),
        X::Get(on, n) => Some(format!("{}.{n}", package(on)?)),
        _ => None,
    }
}
fn exprs(v: &[Expr], sc: &mut Scope) -> R<Vec<X>> {
    v.iter().map(|e| expr(e, sc)).collect()
}

/// A block, whose locals end with it.
pub fn stmts(v: &[Stmt], sc: &mut Scope) -> R<Vec<St>> {
    let depth = sc.locals.len();
    let mut out = vec![];
    for s in v {
        stmt(s, sc, &mut out)?;
    }
    sc.locals.truncate(depth);
    Ok(out)
}
fn one(s: &Stmt, sc: &mut Scope) -> R<Vec<St>> {
    match s {
        Stmt::Block(b) => stmts(b, sc),
        s => stmts(std::slice::from_ref(s), sc),
    }
}
/// Whether there is a way out of the switch that these statements are in.
fn breaks(b: &[St]) -> bool {
    b.iter().any(|s| matches!(s, St::Break) || matches!(s, St::If(_, y, n) if breaks(y) || breaks(n)))
}
/// Whether nothing after these statements is ever reached.
fn ends(b: &[St]) -> bool {
    match b.last() {
        Some(St::Give(_) | St::Next | St::Throw(_)) => true,
        Some(St::If(_, y, n)) => ends(y) && ends(n),
        Some(St::Switch(_, arms)) => arms.last().is_some_and(|a| a.0.is_empty()) && arms.iter().all(|a| ends(&a.1) && !breaks(&a.1)),
        _ => false,
    }
}
fn stmt(s: &Stmt, sc: &mut Scope, out: &mut Vec<St>) -> R<()> {
    out.push(match s {
        Stmt::Empty => return Ok(()),
        Stmt::Block(b) => {
            let mut inside = stmts(b, sc)?;
            out.append(&mut inside);
            return Ok(());
        }
        Stmt::Local(t, vars) => {
            for (n, x) in vars {
                let x = x.as_ref().map(|x| expr(x, sc)).transpose()?;
                let ty = sc.ty(t);
                out.push(St::Let(sc.local(*n), ty, x));
            }
            return Ok(());
        }
        Stmt::Expr(e) => St::Do(expr(e, sc)?),
        Stmt::If(c, y, n) => St::If(expr(c, sc)?, one(y, sc)?, n.as_ref().map_or(Ok(vec![]), |n| one(n, sc))?),
        Stmt::Each(t, n, x, b) => {
            let x = expr(x, sc)?;
            let (ty, depth) = (sc.ty(t), sc.locals.len());
            let n = sc.local(*n);
            let b = one(b, sc)?;
            sc.locals.truncate(depth);
            St::Each(n, ty, x, b)
        }
        Stmt::While(c, b) => St::While(expr(c, sc)?, one(b, sc)?),
        Stmt::Do(b, c) => St::Until(one(b, sc)?, expr(c, sc)?),
        Stmt::For(i, c, u, b) => {
            let depth = sc.locals.len();
            let mut init = vec![];
            i.iter().try_for_each(|s| stmt(s, sc, &mut init))?;
            let f = St::For(init, c.as_ref().map(|c| expr(c, sc)).transpose()?, exprs(u, sc)?, one(b, sc)?);
            sc.locals.truncate(depth);
            f
        }
        Stmt::Return(x) => St::Give(x.as_ref().map(|x| expr(x, sc)).transpose()?),
        Stmt::Break(None) => St::Break,
        Stmt::Continue(None) => St::Next,
        Stmt::Break(_) | Stmt::Continue(_) | Stmt::Label(..) => return Err("a jump to a label".into()),
        Stmt::Throw(x) => St::Throw(expr(x, sc)?),
        Stmt::Switch(x, arms) => {
            let x = expr(x, sc)?;
            let (mut out, mut others, mut labels, mut open): (Vec<(Vec<X>, Vec<St>)>, _, _, _) = (vec![], None, vec![], false);
            // Which ones go on into the next.
            let (mut on, mut others_on) = (HashSet::new(), None);
            // Before which one of the rest the one without a value stands.
            let mut others_at = None;
            // Whether it is about an enum: then each case is only a name, and there is one that has them all.
            let names: Option<Vec<Sym>> = arms.iter().flat_map(|a| a.0.iter().flatten()).map(|l| if let E::Name(n) = &l.k { Some(*n) } else { None }).collect();
            let values = names.is_some_and(|n| sc.are_values(&n));
            for (i, (l, b)) in arms.iter().enumerate() {
                open |= l.is_empty() || l.iter().any(|l| l.is_none());
                let label = |l: &Expr| match &l.k {
                    // A value goes by its name alone, since what is asked about says of which enum it is.
                    E::Name(n) if values && !sc.knows(*n) => Ok(X::Var(n.to_string())),
                    // And otherwise it is a constant of the card's own.
                    E::Name(n) => match sc.look(*n) {
                        x @ X::Get(..) if !values && sc.consts.get(n).is_some_and(|c| c.ends_with(OWN)) && !sc.around.contains(n) => Ok(x),
                        _ => Err(format!("{n}, a case that could be two things")),
                    },
                    _ => expr(l, sc),
                };
                labels.extend(l.iter().flatten().map(label).collect::<R<Vec<_>>>()?);
                if b.is_empty() && i + 1 < arms.len() {
                    continue;
                }
                let mut b = stmts(b, sc)?;
                match b.last() {
                    Some(St::Break) => drop(b.pop()),
                    _ if i + 1 == arms.len() || ends(&b) => {}
                    _ if open => others_on = Some(out.len()),
                    _ => drop(on.insert(out.len())),
                }
                match std::mem::take(&mut open) {
                    true => (others, labels, others_at) = (Some(b), vec![], Some(out.len())),
                    false => out.push((std::mem::take(&mut labels), b)),
                }
            }
            // What goes on into the next does what that does too.
            for i in (0..=out.len()).rev() {
                if on.contains(&i) {
                    let last = out.len() == i + 1 || others_at == Some(i + 1);
                    let more = if last { others.clone().unwrap_or_default() } else { out[i + 1].1.clone() };
                    out[i].1.extend(more);
                }
                if others_on == Some(i) {
                    let more = out.get(i).map_or(vec![], |a| a.1.clone());
                    others.iter_mut().for_each(|b: &mut Vec<St>| b.extend(more.clone()));
                }
            }
            out.extend(others.map(|b| (vec![], b)));
            St::Switch(x, out)
        }
        Stmt::Try { .. } => return Err("a try".into()),
        Stmt::Class(_) => return Err("a class inside a method".into()),
    });
    Ok(())
}
