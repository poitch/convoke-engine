//! What Java and our definitions have in common: an expression, a statement.
use std::fmt::Debug;

/// An expression. The first kinds are Java's; `Word` to `List` are only in ours.
#[derive(Clone, Debug, PartialEq)]
pub enum X {
    Null,
    Bool(bool),
    Int(i64),
    Long(i64),
    Dbl(String),
    Char(char),
    Str(String),
    /// A local, a parameter or a field of the class's own, `this`, or `$`: what the word is said of.
    Var(String),
    /// A class by its short name, `Outer.Inner` if it is in another.
    Class(String),
    Get(Box<X>, String),
    Call(Box<X>, String, Vec<X>),
    New(String, Vec<X>),
    Array(String, Vec<X>),
    At(Box<X>, Box<X>),
    Un(String, Box<X>),
    Bin(String, Box<X>, Box<X>),
    If(Box<X>, Box<X>, Box<X>),
    Set(String, Box<X>, Box<X>),
    /// `++` or `--`, and whether the new value is the result.
    Step(String, bool, Box<X>),
    As(String, Box<X>),
    Is(Box<X>, String),
    /// `X.class`
    Of(String),
    Fn(Vec<String>, Vec<St>),
    Ref(Box<X>, String),
    /// Something made while a card is put together, by its place among those.
    Obj(usize),
    /// In a row of the table: one thing, or all that are left.
    Hole(String),
    Rest(String),
    /// One of our words with a value for each of its parameters.
    Word(String, Vec<X>),
    /// A word said of something.
    Dot(Box<X>, String, Vec<X>),
    /// A value of one of our enums.
    One(String, String),
    List(Vec<X>),
    /// Something, and what is done to it as it is made. It is there before there are words for it.
    With(Box<X>, Vec<X>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum St {
    /// A local, its type, and what it begins as.
    Let(String, String, Option<X>),
    Do(X),
    If(X, Vec<St>, Vec<St>),
    Each(String, String, X, Vec<St>),
    While(X, Vec<St>),
    /// Once at least.
    Until(Vec<St>, X),
    For(Vec<St>, Option<X>, Vec<X>, Vec<St>),
    Throw(X),
    /// What to do for each of these values, and without any, for all the others. That one comes last.
    Switch(X, Vec<(Vec<X>, Vec<St>)>),
    Give(Option<X>),
    Break,
    Next,
}

impl X {
    /// The number that a value is made of, if that is all there is to it.
    pub fn number(&self) -> Option<&X> {
        match self {
            X::Call(c, n, v) if **c == X::Class("StaticValue".into()) && n == "get" => v.first().filter(|x| matches!(x, X::Int(_)) && v.len() == 1),
            _ => None,
        }
    }
    pub fn var(s: &str) -> X {
        X::Var(s.into())
    }
    /// The same with `f` done to each expression right inside it.
    pub fn each(self, f: &mut dyn FnMut(X) -> R<X>) -> R<X> {
        let mut b = |x: Box<X>| f(*x).map(Box::new);
        Ok(match self {
            X::Get(a, n) => X::Get(b(a)?, n),
            X::At(a, i) => X::At(b(a)?, b(i)?),
            X::Un(o, a) => X::Un(o, b(a)?),
            X::Bin(o, l, r) => X::Bin(o, b(l)?, b(r)?),
            X::If(c, y, n) => X::If(b(c)?, b(y)?, b(n)?),
            X::Set(o, l, r) => X::Set(o, b(l)?, b(r)?),
            X::Step(o, p, a) => X::Step(o, p, b(a)?),
            X::As(t, a) => X::As(t, b(a)?),
            X::Is(a, t) => X::Is(b(a)?, t),
            X::Ref(a, n) => X::Ref(b(a)?, n),
            X::Call(a, n, v) => X::Call(b(a)?, n, all(v, f)?),
            X::Dot(a, n, v) => X::Dot(b(a)?, n, all(v, f)?),
            X::With(a, v) => X::With(b(a)?, all(v, f)?),
            X::New(n, v) => X::New(n, all(v, f)?),
            X::Array(n, v) => X::Array(n, all(v, f)?),
            X::Word(n, v) => X::Word(n, all(v, f)?),
            X::List(v) => X::List(all(v, f)?),
            X::Fn(p, body) => X::Fn(p, each_in(body, f)?),
            x => x,
        })
    }
    /// What is right inside it, but for what is in the body of a function.
    pub fn parts(&self) -> Vec<&X> {
        match self {
            X::Null | X::Bool(_) | X::Int(_) | X::Long(_) | X::Dbl(_) | X::Char(_) | X::Str(_) | X::Var(_) | X::Class(_) => vec![],
            X::Of(_) | X::Fn(..) | X::Obj(_) | X::Hole(_) | X::Rest(_) | X::One(..) => vec![],
            X::Get(a, _) | X::Un(_, a) | X::Step(_, _, a) | X::As(_, a) | X::Is(a, _) | X::Ref(a, _) => vec![a],
            X::At(a, b) | X::Bin(_, a, b) | X::Set(_, a, b) => vec![a, b],
            X::If(a, b, c) => vec![a, b, c],
            X::Call(a, _, v) | X::Dot(a, _, v) | X::With(a, v) => std::iter::once(&**a).chain(v).collect(),
            X::New(_, v) | X::Array(_, v) | X::Word(_, v) | X::List(v) => v.iter().collect(),
        }
    }
    /// Does `f` to this and everything inside it, in the order it is written.
    pub fn walk(&self, f: &mut dyn FnMut(&X)) {
        fn go(x: X, f: &mut dyn FnMut(&X)) -> R<X> {
            f(&x);
            x.each(&mut |x| go(x, f))
        }
        // Taking it apart by hand would say every kind of statement twice.
        let _ = go(self.clone(), f);
    }
}
pub type R<T> = Result<T, String>;

pub fn all(v: Vec<X>, f: &mut dyn FnMut(X) -> R<X>) -> R<Vec<X>> {
    v.into_iter().map(f).collect()
}
/// Statements with `f` done to each of their expressions.
pub fn each_in(v: Vec<St>, f: &mut dyn FnMut(X) -> R<X>) -> R<Vec<St>> {
    v.into_iter()
        .map(|s| {
            Ok(match s {
                St::Let(n, t, x) => St::Let(n, t, x.map(&mut *f).transpose()?),
                St::Do(x) => St::Do(f(x)?),
                St::If(c, y, n) => St::If(f(c)?, each_in(y, f)?, each_in(n, f)?),
                St::Each(n, t, x, b) => St::Each(n, t, f(x)?, each_in(b, f)?),
                St::While(c, b) => St::While(f(c)?, each_in(b, f)?),
                St::Until(b, c) => St::Until(each_in(b, f)?, f(c)?),
                St::For(i, c, u, b) => St::For(each_in(i, f)?, c.map(&mut *f).transpose()?, all(u, f)?, each_in(b, f)?),
                St::Throw(x) => St::Throw(f(x)?),
                St::Switch(x, arms) => {
                    let x = f(x)?;
                    St::Switch(x, arms.into_iter().map(|(l, b)| Ok((all(l, f)?, each_in(b, f)?))).collect::<R<_>>()?)
                }
                St::Give(x) => St::Give(x.map(&mut *f).transpose()?),
                St::Break => St::Break,
                St::Next => St::Next,
            })
        })
        .collect()
}
impl Default for X {
    fn default() -> X {
        X::Null
    }
}
