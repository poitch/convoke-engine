//! Shows all that is in some Java to someone, one expression after the other and from the outside in.
use super::ast::*;

/// Who is shown that. The answer matters for a class that is made in the middle of an expression: whether to go into it.
pub type See<'a> = dyn FnMut(&Expr) -> bool + 'a;

pub fn class(d: &ClassDecl, see: &mut See) {
    d.consts.iter().flat_map(|c| &c.args).for_each(|e| expr(e, see));
    for i in &d.inits {
        match i {
            Init::Field { value, .. } => expr(value, see),
            Init::Block { body, .. } => stmts(body, see),
        }
    }
    for m in &d.methods {
        if let Some(Ok(b)) = m.body.as_ref().map(|b| b.stmts()) {
            stmts(&b, see);
        }
    }
    d.inners.iter().for_each(|c| class(c, see));
}
pub fn stmts(b: &[Stmt], see: &mut See) {
    b.iter().for_each(|x| stmt(x, see));
}
fn stmt(st: &Stmt, see: &mut See) {
    match st {
        Stmt::Local(_, v) => v.iter().filter_map(|x| x.1.as_ref()).for_each(|e| expr(e, see)),
        Stmt::Expr(e) | Stmt::Throw(e) | Stmt::Return(Some(e)) => expr(e, see),
        Stmt::If(c, a, b) => {
            expr(c, see);
            stmt(a, see);
            b.iter().for_each(|b| stmt(b, see));
        }
        Stmt::For(i, c, s, b) => {
            stmts(i, see);
            c.iter().chain(s).for_each(|e| expr(e, see));
            stmt(b, see);
        }
        Stmt::Each(_, _, e, b) | Stmt::While(e, b) | Stmt::Do(b, e) => {
            expr(e, see);
            stmt(b, see);
        }
        Stmt::Block(b) => stmts(b, see),
        Stmt::Switch(e, arms) => {
            expr(e, see);
            for (l, b) in arms {
                l.iter().flatten().for_each(|e| expr(e, see));
                stmts(b, see);
            }
        }
        Stmt::Try { res, body, catches, fin } => {
            stmts(res, see);
            stmts(body, see);
            catches.iter().for_each(|c| stmts(&c.2, see));
            fin.iter().for_each(|b| stmts(b, see));
        }
        Stmt::Label(_, b) => stmt(b, see),
        Stmt::Class(d) => class(d, see),
        Stmt::Return(None) | Stmt::Break(_) | Stmt::Continue(_) | Stmt::Empty => {}
    }
}
pub fn expr(e: &Expr, see: &mut See) {
    let into = see(e);
    match &e.k {
        E::Field(o, _) | E::Un(_, o) | E::IncDec(_, _, o) | E::Cast(_, o) | E::InstanceOf(o, _) | E::MethodRef(o, _) => expr(o, see),
        E::Call(t, _, a) => t.iter().map(|t| &**t).chain(a).for_each(|x| expr(x, see)),
        E::New(o, _, a, b) => {
            o.iter().map(|o| &**o).chain(a).for_each(|x| expr(x, see));
            b.iter().filter(|_| into).for_each(|b| class(b, see));
        }
        E::NewArray(_, a) | E::ArrayLit(_, a) => a.iter().for_each(|x| expr(x, see)),
        E::Index(a, b) | E::Bin(_, a, b) | E::Assign(_, a, b) => {
            expr(a, see);
            expr(b, see);
        }
        E::Cond(a, b, c) => [a, b, c].iter().for_each(|x| expr(x, see)),
        E::Lambda(_, b) => match &**b {
            LambdaBody::Expr(e) => expr(e, see),
            LambdaBody::Block(b) => stmts(b, see),
        },
        _ => {}
    }
}
