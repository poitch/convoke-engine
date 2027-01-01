use super::ast::*;
use super::lex::{lex, lex_from, Tok, T};
use super::sym::{intern, s, Sym};
use std::sync::Arc;

type R<X> = Result<X, String>;

pub fn parse(src: &str) -> R<File> {
    let toks = lex(src)?;
    let mut lines = vec![0u32];
    lines.extend(src.bytes().enumerate().filter(|(_, b)| *b == b'\n').map(|(i, _)| i as u32 + 1));
    let mut p = P { t: toks, i: 0, text: Arc::new(Text { src: src.into(), lines }), marks: vec![] };
    let f = p.file();
    p.placed(f)
}
/// The statements of a method, from its `{` to its `}`.
pub fn body(text: &Arc<Text>, (from, to): (u32, u32)) -> R<Vec<Stmt>> {
    let mut p = P { t: lex_from(&text.src[..to as usize], from as usize)?, i: 0, text: text.clone(), marks: vec![] };
    let b = p.block();
    p.placed(b)
}

/// One expression by itself.
pub fn single(src: &str) -> R<Expr> {
    let mut p = P { t: lex(src)?, i: 0, text: Arc::new(Text { src: src.into(), lines: vec![0] }), marks: vec![] };
    let e = p.expr();
    match p.at(0) {
        T::Eof => p.placed(e),
        _ => p.placed(e.and(Err("more than one expression".into()))),
    }
}

struct P {
    t: Vec<Tok>,
    i: usize,
    text: Arc<Text>,
    /// Annotations on what is being read.
    marks: Vec<(Sym, Option<Sym>)>,
}

fn prim(n: Sym) -> bool {
    [s::int, s::long, s::short, s::byte, s::char_, s::boolean, s::double, s::float, s::void].contains(&n)
}

fn keyword(n: Sym) -> bool {
    n.0 >= s::this.0 && n.0 <= s::void.0
}

impl P {
    fn placed<X>(&self, r: R<X>) -> R<X> {
        r.map_err(|e| format!("line {}: {e}, at {:?}", self.line(), self.at(0)))
    }
    /// Steps over a method's body, leaving it to be read when it is wanted.
    fn later(&mut self) -> R<Body> {
        let (from, mut open) = (self.t[self.i].pos, 0);
        loop {
            match self.t.get(self.i).map(|t| &t.t) {
                Some(T::P("{")) => open += 1,
                Some(T::P("}")) => open -= 1,
                Some(_) => {}
                None => return Err("a body without an end".into()),
            }
            self.i += 1;
            if open == 0 {
                break;
            }
        }
        Ok(Body { text: self.text.clone(), at: (from, self.t[self.i - 1].pos + 1) })
    }
    fn line(&self) -> u32 {
        let pos = self.t[self.i.min(self.t.len() - 1)].pos;
        self.text.lines.partition_point(|&l| l <= pos) as u32
    }
    fn at(&self, n: usize) -> &T {
        &self.t[(self.i + n).min(self.t.len() - 1)].t
    }
    fn is(&self, op: &'static str) -> bool {
        matches!(self.at(0), T::P(o) if *o == op)
    }
    fn isn(&self, n: usize, op: &'static str) -> bool {
        matches!(self.at(n), T::P(o) if *o == op)
    }
    fn kw(&self, k: Sym) -> bool {
        matches!(self.at(0), T::Id(n) if *n == k)
    }
    fn eat(&mut self, op: &'static str) -> bool {
        let y = self.is(op);
        self.i += y as usize;
        y
    }
    fn eat_kw(&mut self, k: Sym) -> bool {
        let y = self.kw(k);
        self.i += y as usize;
        y
    }
    fn need(&mut self, op: &'static str) -> R<()> {
        if self.eat(op) {
            Ok(())
        } else {
            Err(format!("expected {op}"))
        }
    }
    fn ident(&mut self) -> R<Sym> {
        match self.at(0) {
            T::Id(n) => {
                let n = *n;
                self.i += 1;
                Ok(n)
            }
            _ => Err("expected a name".into()),
        }
    }
    fn dotted(&mut self) -> R<Vec<Sym>> {
        let mut v = vec![self.ident()?];
        while self.is(".") && matches!(self.at(1), T::Id(_)) {
            self.i += 1;
            v.push(self.ident()?);
        }
        Ok(v)
    }

    fn file(&mut self) -> R<File> {
        let mut f = File { package: s::empty, imports: vec![], stars: vec![], statics: vec![], classes: vec![] };
        while self.is("@") {
            self.annotation()?;
        }
        if self.eat_kw(s::package) {
            f.package = join(&self.dotted()?);
            self.need(";")?;
        }
        while self.eat_kw(s::import) {
            let stat = self.eat_kw(s::static_);
            let mut d = self.dotted()?;
            let star = self.eat(".") && self.eat("*");
            self.need(";")?;
            if stat {
                let last = if star { intern("*") } else { d.pop().unwrap() };
                f.statics.push((last, join(&d)));
            } else if star {
                f.stars.push(join(&d));
            } else {
                f.imports.push((*d.last().unwrap(), join(&d)));
            }
        }
        while !matches!(self.at(0), T::Eof) {
            if self.eat(";") {
                continue;
            }
            let mods = self.mods()?;
            f.classes.push(Arc::new(self.class(mods)?));
        }
        Ok(f)
    }

    fn annotation(&mut self) -> R<()> {
        self.need("@")?;
        let name = *self.dotted()?.last().unwrap();
        let from = self.i;
        if self.is("(") {
            self.skip_parens();
        }
        // `@Test(expected = X.class)` is the only argument anything needs.
        let has = |n: &str| self.t[from..self.i].iter().any(|t| matches!(&t.t, T::Id(x) if x.str() == n));
        let arg = if has("expected") {
            self.t[from..self.i].iter().rev().filter_map(|t| if let T::Id(x) = &t.t { Some(*x) } else { None }).nth(1)
        } else {
            None
        };
        self.marks.push((name, arg));
        Ok(())
    }
    fn skip_parens(&mut self) {
        let mut d = 0;
        loop {
            match self.at(0) {
                T::P("(") => d += 1,
                T::P(")") => d -= 1,
                T::Eof => return,
                _ => {}
            }
            self.i += 1;
            if d == 0 {
                return;
            }
        }
    }

    /// Leaves the annotations among them in `marks`.
    fn mods(&mut self) -> R<Mods> {
        self.marks.clear();
        let mut out = 0;
        loop {
            if self.is("@") && !matches!(self.at(1), T::Id(n) if *n == s::interface) {
                self.annotation()?;
                continue;
            }
            let T::Id(n) = *self.at(0) else { return Ok(out) };
            out |= match n {
                s::static_ => m::STATIC,
                s::abstract_ => m::ABSTRACT,
                s::public => m::PUBLIC,
                s::private => m::PRIVATE,
                s::protected => m::PROTECTED,
                s::final_ => m::FINAL,
                s::transient => m::TRANSIENT,
                s::default if !self.isn(1, ":") => m::DEFAULT,
                s::synchronized | s::volatile | s::native | s::strictfp => 0,
                _ => return Ok(out),
            };
            if n == s::synchronized && self.isn(1, "(") {
                return Ok(out);
            }
            self.i += 1;
        }
    }

    fn tparams(&mut self) -> R<Vec<Sym>> {
        let mut out = vec![];
        if self.eat("<") {
            loop {
                out.push(self.ident()?);
                if self.eat_kw(s::extends) {
                    self.ty()?;
                    while self.eat("&") {
                        self.ty()?;
                    }
                }
                if !self.eat(",") {
                    break;
                }
            }
            self.need(">")?;
        }
        Ok(out)
    }

    /// A type; generic arguments are read and dropped.
    fn ty(&mut self) -> R<Ty> {
        while self.is("@") {
            self.annotation()?;
        }
        if self.eat("?") {
            if self.eat_kw(s::extends) || self.eat_kw(s::super_) {
                return self.ty();
            }
            return Ok(Ty { name: intern("Object"), dims: 0 });
        }
        let mut name = vec![];
        loop {
            let n = self.ident()?;
            if keyword(n) && !prim(n) {
                return Err("keyword where a type belongs".into());
            }
            name.push(n);
            self.targs()?;
            if self.is(".") && matches!(self.at(1), T::Id(_)) {
                self.i += 1;
            } else {
                break;
            }
        }
        let mut dims = 0;
        while self.is("[") && self.isn(1, "]") {
            self.i += 2;
            dims += 1;
        }
        Ok(Ty { name: join(&name), dims })
    }
    fn targs(&mut self) -> R<()> {
        if self.eat("<") {
            if self.eat(">") {
                return Ok(());
            }
            loop {
                self.ty()?;
                while self.eat("&") {
                    self.ty()?;
                }
                if !self.eat(",") {
                    break;
                }
            }
            self.need(">")?;
        }
        Ok(())
    }

    fn class(&mut self, mut mods: Mods) -> R<ClassDecl> {
        self.eat("@");
        let kind = match self.ident()? {
            s::class => Kind::Class,
            s::interface => Kind::Interface,
            s::enum_ => Kind::Enum,
            k => return Err(format!("expected a class, found {k}")),
        };
        if kind != Kind::Class {
            mods |= m::STATIC;
        }
        let marks = std::mem::take(&mut self.marks).into_iter().map(|m| m.0).collect();
        let name = self.ident()?;
        let tparams = self.tparams()?;
        let (mut ext, mut imps) = (None, vec![]);
        if self.eat_kw(s::extends) {
            if kind == Kind::Interface {
                imps = self.types()?;
            } else {
                ext = Some(self.ty()?);
            }
        }
        if self.eat_kw(s::implements) {
            imps = self.types()?;
        }
        let mut c = ClassDecl {
            name, kind, mods, tparams, ext, imps, consts: vec![], fields: vec![], inits: vec![], methods: vec![], inners: vec![], marks,
        };
        self.class_body(&mut c)?;
        Ok(c)
    }
    fn types(&mut self) -> R<Vec<Ty>> {
        let mut v = vec![self.ty()?];
        while self.eat(",") {
            v.push(self.ty()?);
        }
        Ok(v)
    }
    fn anon(&mut self, ty: Ty) -> R<Arc<ClassDecl>> {
        let mut c = ClassDecl {
            name: s::empty, kind: Kind::Class, mods: 0, tparams: vec![], ext: Some(ty), imps: vec![], consts: vec![], fields: vec![],
            inits: vec![], methods: vec![], inners: vec![], marks: vec![],
        };
        self.class_body(&mut c)?;
        Ok(Arc::new(c))
    }

    fn class_body(&mut self, c: &mut ClassDecl) -> R<()> {
        self.need("{")?;
        if c.kind == Kind::Enum {
            while !self.is(";") && !self.is("}") {
                while self.is("@") {
                    self.annotation()?;
                }
                let name = self.ident()?;
                let args = if self.is("(") { self.args()? } else { vec![] };
                let body = if self.is("{") { Some(self.anon(Ty { name: c.name, dims: 0 })?) } else { None };
                c.consts.push(EnumConst { name, args, body });
                if !self.eat(",") {
                    break;
                }
            }
            if !self.is("}") {
                self.need(";")?;
            }
        }
        while !self.eat("}") {
            if self.eat(";") {
                continue;
            }
            self.member(c)?;
        }
        Ok(())
    }

    fn member(&mut self, c: &mut ClassDecl) -> R<()> {
        let from = self.t[self.i.min(self.t.len() - 1)].pos;
        let mut mods = self.mods()?;
        let marks = std::mem::take(&mut self.marks);
        if self.is("{") {
            let body = self.block()?;
            c.inits.push(Init::Block { is_static: mods & m::STATIC != 0, body });
            return Ok(());
        }
        if self.kw(s::class) || self.kw(s::interface) || self.kw(s::enum_) || self.is("@") {
            if c.kind == Kind::Interface {
                mods |= m::STATIC;
            }
            self.marks = marks;
            c.inners.push(Arc::new(self.class(mods)?));
            return Ok(());
        }
        let tparams = self.tparams()?;
        let ctor = self.kw(c.name) && self.isn(1, "(");
        let (ret, name) = if ctor {
            self.i += 1;
            (Ty { name: s::void, dims: 0 }, s::init)
        } else {
            (self.ty()?, self.ident()?)
        };
        if self.is("(") {
            self.i += 1;
            let (mut params, mut varargs) = (vec![], false);
            while !self.eat(")") {
                self.mods()?;
                let mut t = self.ty()?;
                if self.eat("...") {
                    varargs = true;
                    t.dims += 1;
                }
                let n = self.ident()?;
                while self.eat("[") {
                    self.need("]")?;
                    t.dims += 1;
                }
                params.push((n, t));
                self.eat(",");
            }
            if self.eat_kw(s::throws) {
                self.types()?;
            }
            let body = if self.is("{") {
                Some(self.later()?)
            } else {
                if self.eat_kw(s::default) {
                    self.expr()?;
                }
                self.need(";")?;
                None
            };
            if body.is_none() {
                mods |= m::ABSTRACT;
            }
            c.methods.push(Method { name, mods, tparams, params, varargs, ret, body, at: (from, self.t[self.i - 1].pos + 1), marks });
            return Ok(());
        }
        if c.kind == Kind::Interface {
            mods |= m::STATIC;
        }
        let mut name = name;
        loop {
            let mut ty = ret;
            while self.eat("[") {
                self.need("]")?;
                ty.dims += 1;
            }
            let idx = c.fields.len();
            c.fields.push(Field { name, mods, ty });
            if self.eat("=") {
                let value = self.var_init(ty)?;
                c.inits.push(Init::Field { idx, value });
            }
            if !self.eat(",") {
                break;
            }
            name = self.ident()?;
        }
        self.need(";")
    }

    fn var_init(&mut self, ty: Ty) -> R<Expr> {
        if self.is("{") {
            self.array_lit(Ty { dims: ty.dims.saturating_sub(1), ..ty })
        } else {
            self.expr()
        }
    }
    fn array_lit(&mut self, elem: Ty) -> R<Expr> {
        let line = self.line();
        self.need("{")?;
        let mut v = vec![];
        while !self.eat("}") {
            v.push(self.var_init(elem)?);
            self.eat(",");
        }
        Ok(Expr { k: E::ArrayLit(elem, v), line })
    }

    fn block(&mut self) -> R<Vec<Stmt>> {
        self.need("{")?;
        let mut v = vec![];
        while !self.eat("}") {
            v.push(self.stmt()?);
        }
        Ok(v)
    }

    /// Is this `Type name` followed by something only a declaration has?
    fn local_decl(&mut self) -> Option<Ty> {
        let T::Id(n) = *self.at(0) else { return None };
        if keyword(n) && !prim(n) {
            return None;
        }
        let save = self.i;
        if let Ok(t) = self.ty() {
            if matches!(self.at(0), T::Id(n) if *n != s::instanceof)
                && (self.isn(1, "=") || self.isn(1, ";") || self.isn(1, ":") || self.isn(1, ",") || self.isn(1, "["))
            {
                return Some(t);
            }
        }
        self.i = save;
        None
    }
    fn locals(&mut self, t: Ty) -> R<Stmt> {
        let mut v = vec![];
        loop {
            let n = self.ident()?;
            let mut ty = t;
            while self.eat("[") {
                self.need("]")?;
                ty.dims += 1;
            }
            let init = if self.eat("=") { Some(self.var_init(ty)?) } else { None };
            v.push((n, init));
            if !self.eat(",") {
                break;
            }
        }
        Ok(Stmt::Local(t, v))
    }

    fn stmt(&mut self) -> R<Stmt> {
        if self.is("{") {
            return Ok(Stmt::Block(self.block()?));
        }
        if self.eat(";") {
            return Ok(Stmt::Empty);
        }
        if let T::Id(k) = *self.at(0) {
            if self.isn(1, ":") && !keyword(k) {
                self.i += 2;
                return Ok(Stmt::Label(k, Box::new(self.stmt()?)));
            }
            match k {
                s::if_ => {
                    self.i += 1;
                    self.need("(")?;
                    let c = self.expr()?;
                    self.need(")")?;
                    let a = self.stmt()?;
                    let b = if self.eat_kw(s::else_) { Some(Box::new(self.stmt()?)) } else { None };
                    return Ok(Stmt::If(c, Box::new(a), b));
                }
                s::for_ => return self.for_(),
                s::while_ => {
                    self.i += 1;
                    self.need("(")?;
                    let c = self.expr()?;
                    self.need(")")?;
                    return Ok(Stmt::While(c, Box::new(self.stmt()?)));
                }
                s::do_ => {
                    self.i += 1;
                    let b = self.stmt()?;
                    if !self.eat_kw(s::while_) {
                        return Err("expected while".into());
                    }
                    self.need("(")?;
                    let c = self.expr()?;
                    self.need(")")?;
                    self.need(";")?;
                    return Ok(Stmt::Do(Box::new(b), c));
                }
                s::return_ => {
                    self.i += 1;
                    let v = if self.is(";") { None } else { Some(self.expr()?) };
                    self.need(";")?;
                    return Ok(Stmt::Return(v));
                }
                s::break_ | s::continue_ => {
                    self.i += 1;
                    let l = if self.is(";") { None } else { Some(self.ident()?) };
                    self.need(";")?;
                    return Ok(if k == s::break_ { Stmt::Break(l) } else { Stmt::Continue(l) });
                }
                s::throw => {
                    self.i += 1;
                    let v = self.expr()?;
                    self.need(";")?;
                    return Ok(Stmt::Throw(v));
                }
                s::switch => return self.switch(),
                s::try_ => return self.try_(),
                s::synchronized => {
                    self.i += 1;
                    self.skip_parens();
                    return Ok(Stmt::Block(self.block()?));
                }
                s::assert => {
                    while !self.eat(";") {
                        self.i += 1;
                    }
                    return Ok(Stmt::Empty);
                }
                s::final_ | s::abstract_ | s::class | s::static_ => {
                    let mods = self.mods()?;
                    if self.kw(s::class) || self.kw(s::enum_) || self.kw(s::interface) {
                        return Ok(Stmt::Class(Arc::new(self.class(mods)?)));
                    }
                }
                _ => {}
            }
        }
        if self.is("@") {
            self.mods()?;
        }
        if let Some(t) = self.local_decl() {
            let l = self.locals(t)?;
            self.need(";")?;
            return Ok(l);
        }
        let e = self.expr()?;
        self.need(";")?;
        Ok(Stmt::Expr(e))
    }

    fn for_(&mut self) -> R<Stmt> {
        self.i += 1;
        self.need("(")?;
        let mut init = vec![];
        if !self.is(";") {
            self.mods()?;
            if let Some(t) = self.local_decl() {
                if self.isn(1, ":") {
                    let n = self.ident()?;
                    self.i += 1;
                    let e = self.expr()?;
                    self.need(")")?;
                    return Ok(Stmt::Each(t, n, e, Box::new(self.stmt()?)));
                }
                init.push(self.locals(t)?);
            } else {
                loop {
                    init.push(Stmt::Expr(self.expr()?));
                    if !self.eat(",") {
                        break;
                    }
                }
            }
        }
        self.need(";")?;
        let c = if self.is(";") { None } else { Some(self.expr()?) };
        self.need(";")?;
        let mut step = vec![];
        while !self.eat(")") {
            step.push(self.expr()?);
            self.eat(",");
        }
        Ok(Stmt::For(init, c, step, Box::new(self.stmt()?)))
    }

    fn switch(&mut self) -> R<Stmt> {
        self.i += 1;
        self.need("(")?;
        let e = self.expr()?;
        self.need(")")?;
        self.need("{")?;
        let mut arms = vec![];
        while !self.eat("}") {
            let mut labels = vec![];
            loop {
                if self.eat_kw(s::case) {
                    labels.push(Some(self.ternary()?));
                } else if self.kw(s::default) && self.isn(1, ":") {
                    self.i += 1;
                    labels.push(None);
                } else {
                    break;
                }
                self.need(":")?;
            }
            if labels.is_empty() {
                return Err("expected case".into());
            }
            let mut body = vec![];
            while !self.is("}") && !self.kw(s::case) && !(self.kw(s::default) && self.isn(1, ":")) {
                body.push(self.stmt()?);
            }
            arms.push((labels, body));
        }
        Ok(Stmt::Switch(e, arms))
    }

    fn try_(&mut self) -> R<Stmt> {
        self.i += 1;
        let mut res = vec![];
        if self.eat("(") {
            while !self.eat(")") {
                self.mods()?;
                let t = self.ty()?;
                res.push(self.locals(t)?);
                self.eat(";");
            }
        }
        let body = self.block()?;
        let mut catches = vec![];
        while self.eat_kw(s::catch) {
            self.need("(")?;
            self.mods()?;
            let mut tys = vec![self.ty()?];
            while self.eat("|") {
                tys.push(self.ty()?);
            }
            let n = self.ident()?;
            self.need(")")?;
            catches.push((tys, n, self.block()?));
        }
        let fin = if self.eat_kw(s::finally) { Some(self.block()?) } else { None };
        Ok(Stmt::Try { res, body, catches, fin })
    }

    fn args(&mut self) -> R<Vec<Expr>> {
        self.need("(")?;
        let mut v = vec![];
        while !self.eat(")") {
            v.push(self.expr()?);
            if !self.is(")") {
                self.need(",")?;
            }
        }
        Ok(v)
    }

    pub fn expr(&mut self) -> R<Expr> {
        let line = self.line();
        if let Some(l) = self.lambda()? {
            return Ok(l);
        }
        let l = self.ternary()?;
        if let T::P(op @ ("=" | "+=" | "-=" | "*=" | "/=" | "&=" | "|=" | "^=" | "%=")) = *self.at(0) {
            self.i += 1;
            let r = if self.is("{") { self.array_lit(Ty { name: intern("Object"), dims: 0 })? } else { self.expr()? };
            return Ok(Expr { k: E::Assign(op, Box::new(l), Box::new(r)), line });
        }
        Ok(l)
    }

    fn lambda(&mut self) -> R<Option<Expr>> {
        let line = self.line();
        let mut params = vec![];
        if matches!(self.at(0), T::Id(_)) && self.isn(1, "->") {
            params.push((self.ident()?, None));
        } else if self.is("(") {
            let mut d = 0;
            let mut j = 0;
            loop {
                match self.at(j) {
                    T::P("(") => d += 1,
                    T::P(")") => d -= 1,
                    T::Eof => return Ok(None),
                    _ => {}
                }
                j += 1;
                if d == 0 {
                    break;
                }
            }
            if !self.isn(j, "->") {
                return Ok(None);
            }
            self.i += 1;
            while !self.eat(")") {
                self.mods()?;
                if self.isn(1, ",") || self.isn(1, ")") {
                    params.push((self.ident()?, None));
                } else {
                    let t = self.ty()?;
                    params.push((self.ident()?, Some(t)));
                }
                self.eat(",");
            }
        } else {
            return Ok(None);
        }
        self.need("->")?;
        let body = if self.is("{") { LambdaBody::Block(self.block()?) } else { LambdaBody::Expr(self.expr()?) };
        Ok(Some(Expr { k: E::Lambda(params, Arc::new(body)), line }))
    }

    fn ternary(&mut self) -> R<Expr> {
        let line = self.line();
        let c = self.binary(0)?;
        if self.eat("?") {
            let a = self.expr()?;
            self.need(":")?;
            let b = match self.lambda()? {
                Some(l) => l,
                None => self.ternary()?,
            };
            return Ok(Expr { k: E::Cond(Box::new(c), Box::new(a), Box::new(b)), line });
        }
        Ok(c)
    }

    fn binop(&self) -> Option<(&'static str, u8, usize)> {
        let T::P(op) = *self.at(0) else {
            return self.kw(s::instanceof).then_some(("instanceof", 6, 1));
        };
        Some(match op {
            "||" => (op, 0, 1),
            "&&" => (op, 1, 1),
            "|" => (op, 2, 1),
            "^" => (op, 3, 1),
            "&" => (op, 4, 1),
            "==" | "!=" => (op, 5, 1),
            ">" if self.isn(1, ">") && self.t[self.i + 1].pos == self.t[self.i].pos + 1 => {
                if self.isn(2, ">") && self.t[self.i + 2].pos == self.t[self.i].pos + 2 {
                    (">>>", 7, 3)
                } else {
                    (">>", 7, 2)
                }
            }
            "<" | ">" | "<=" | ">=" => (op, 6, 1),
            "<<" => (op, 7, 1),
            "+" | "-" => (op, 8, 1),
            "*" | "/" | "%" => (op, 9, 1),
            _ => return None,
        })
    }
    fn binary(&mut self, min: u8) -> R<Expr> {
        let line = self.line();
        let mut l = self.unary()?;
        while let Some((op, prec, n)) = self.binop() {
            if prec < min {
                break;
            }
            self.i += n;
            l = if op == "instanceof" {
                self.eat_kw(s::final_);
                Expr { k: E::InstanceOf(Box::new(l), self.ty()?), line }
            } else {
                let r = self.binary(prec + 1)?;
                Expr { k: E::Bin(op, Box::new(l), Box::new(r)), line }
            };
        }
        Ok(l)
    }

    fn unary(&mut self) -> R<Expr> {
        let line = self.line();
        if let T::P(op) = *self.at(0) {
            match op {
                "-" => {
                    self.i += 1;
                    let e = self.unary()?;
                    let k = match e.k {
                        E::Int(n) => E::Int(n.wrapping_neg()),
                        E::Long(n) => E::Long(n.wrapping_neg()),
                        E::Dbl(n) => E::Dbl(-n),
                        k => E::Un("-", Box::new(Expr { k, line })),
                    };
                    return Ok(Expr { k, line });
                }
                "!" | "~" | "+" => {
                    self.i += 1;
                    return Ok(Expr { k: E::Un(op, Box::new(self.unary()?)), line });
                }
                "++" | "--" => {
                    self.i += 1;
                    return Ok(Expr { k: E::IncDec(op, true, Box::new(self.unary()?)), line });
                }
                "(" => {
                    if let Some(t) = self.cast() {
                        let e = match self.lambda()? {
                            Some(l) => l,
                            None => self.unary()?,
                        };
                        return Ok(Expr { k: E::Cast(t, Box::new(e)), line });
                    }
                }
                _ => {}
            }
        }
        let mut e = self.primary()?;
        loop {
            if let T::P(op @ ("++" | "--")) = *self.at(0) {
                self.i += 1;
                e = Expr { k: E::IncDec(op, false, Box::new(e)), line };
            } else {
                return Ok(e);
            }
        }
    }

    fn cast(&mut self) -> Option<Ty> {
        let save = self.i;
        self.i += 1;
        if let Ok(t) = self.ty() {
            while self.eat("&") {
                if self.ty().is_err() {
                    self.i = save;
                    return None;
                }
            }
            if self.eat(")") {
                let ok = match self.at(0) {
                    T::Id(n) => *n != s::instanceof,
                    T::Int(_) | T::Long(_) | T::Dbl(_) | T::Str(_) | T::Char(_) => true,
                    T::P(o) => matches!(*o, "(" | "!" | "~") || (prim(t.name) && t.dims == 0 && matches!(*o, "-" | "+" | "++" | "--")),
                    T::Eof => false,
                };
                if ok {
                    return Some(t);
                }
            }
        }
        self.i = save;
        None
    }

    fn primary(&mut self) -> R<Expr> {
        let line = self.line();
        let k = match self.at(0).clone() {
            T::Int(n) => E::Int(n),
            T::Long(n) => E::Long(n),
            T::Dbl(n) => E::Dbl(n),
            T::Str(x) => E::Str(x),
            T::Char(c) => E::Char(c),
            T::P("(") => {
                self.i += 1;
                let e = self.expr()?;
                self.need(")")?;
                return self.postfix(e);
            }
            T::Id(n) => match n {
                s::null => E::Null,
                s::true_ => E::Bool(true),
                s::false_ => E::Bool(false),
                s::this | s::super_ if self.isn(1, "(") => {
                    self.i += 1;
                    let a = self.args()?;
                    return Ok(Expr { k: E::Call(None, n, a), line });
                }
                s::this => E::This,
                s::super_ => E::Super,
                s::new => {
                    self.i += 1;
                    let e = self.new_(None)?;
                    return self.postfix(e);
                }
                _ if self.isn(1, "(") => {
                    self.i += 1;
                    let a = self.args()?;
                    return self.postfix(Expr { k: E::Call(None, n, a), line });
                }
                _ => {
                    // `List<UUID>::size`, `Foo[]::new`, `int.class`
                    if self.isn(1, "<") || self.isn(1, "[") || prim(n) {
                        let save = self.i;
                        if let Ok(t) = self.ty() {
                            if self.is("::") || (self.is(".") && matches!(self.at(1), T::Id(s::class))) {
                                let e = Expr { k: E::TypeRef(t), line };
                                return self.postfix(e);
                            }
                        }
                        self.i = save;
                    }
                    if keyword(n) {
                        return Err(format!("unexpected {n}"));
                    }
                    E::Name(n)
                }
            },
            _ => return Err("expected an expression".into()),
        };
        self.i += 1;
        self.postfix(Expr { k, line })
    }

    fn new_(&mut self, outer: Option<Box<Expr>>) -> R<Expr> {
        let line = self.line();
        let mut name = vec![];
        loop {
            name.push(self.ident()?);
            self.targs()?;
            if !self.eat(".") {
                break;
            }
        }
        let ty = Ty { name: join(&name), dims: 0 };
        if self.is("[") {
            let (mut sizes, mut dims) = (vec![], 0);
            while self.eat("[") {
                if !self.is("]") {
                    sizes.push(self.expr()?);
                }
                self.need("]")?;
                dims += 1;
            }
            if self.is("{") {
                return self.array_lit(Ty { dims: dims - 1, ..ty });
            }
            return Ok(Expr { k: E::NewArray(ty, sizes), line });
        }
        let a = self.args()?;
        let body = if self.is("{") { Some(self.anon(ty)?) } else { None };
        Ok(Expr { k: E::New(outer, ty, a, body), line })
    }

    fn postfix(&mut self, mut e: Expr) -> R<Expr> {
        loop {
            let line = self.line();
            if self.eat(".") {
                if self.eat_kw(s::new) {
                    e = self.new_(Some(Box::new(e)))?;
                    continue;
                }
                self.targs()?;
                let n = self.ident()?;
                if self.is("(") {
                    let a = self.args()?;
                    e = Expr { k: E::Call(Some(Box::new(e)), n, a), line };
                } else if n == s::class {
                    let t = match e.k {
                        E::TypeRef(t) => t,
                        _ => Ty { name: path(&e).ok_or("class of what?")?, dims: 0 },
                    };
                    e = Expr { k: E::ClassLit(t), line };
                } else {
                    e = Expr { k: E::Field(Box::new(e), n), line };
                }
            } else if self.is("[") {
                self.i += 1;
                let i = self.expr()?;
                self.need("]")?;
                e = Expr { k: E::Index(Box::new(e), Box::new(i)), line };
            } else if self.eat("::") {
                let n = self.ident()?;
                e = Expr { k: E::MethodRef(Box::new(e), n), line };
            } else {
                return Ok(e);
            }
        }
    }
}

/// The dotted name an expression spells, if it is only names.
pub fn path(e: &Expr) -> Option<Sym> {
    match &e.k {
        E::Name(n) => Some(*n),
        E::Field(o, n) => Some(intern(&format!("{}.{}", path(o)?, n))),
        _ => None,
    }
}

fn join(v: &[Sym]) -> Sym {
    if v.len() == 1 {
        return v[0];
    }
    intern(&v.iter().map(|x| x.str()).collect::<Vec<_>>().join("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_is_read_when_wanted_and_knows_its_lines() {
        let f = parse("class A {\n  int f(int n) {\n    String s = \"}\";\n    return n;\n  }\n  void g() { new Object() { void h() { } }; }\n  void bad() {\n    int = 3;\n  }\n  int last;\n}\n").unwrap();
        let of = |i: usize| f.classes[0].methods[i].body.as_ref().unwrap();
        let b = of(0).stmts().unwrap();
        assert_eq!(b.len(), 2);
        assert!(matches!(&b[1], Stmt::Return(Some(e)) if e.line == 4));
        assert_eq!(of(1).stmts().unwrap().len(), 1);
        // A mistake in one is that method's, and is found when it is read.
        assert!(of(2).stmts().unwrap_err().starts_with("line 8:"));
        assert_eq!(f.classes[0].fields.len(), 1);
    }

    #[test]
    fn annotations_belong_to_what_they_stand_on() {
        let f = parse("package a;\n@Ignore public class A {\n  @Test(expected = X.class) @Deprecated public void f(@Null int n) { }\n  void g() { }\n  @Before static class In { }\n  class Bare { }\n}\nclass B { }\n").unwrap();
        let on = |c: &ClassDecl| c.marks.iter().map(|m| m.str()).collect::<Vec<_>>().join(" ");
        let a = &f.classes[0];
        assert_eq!([on(a), on(&a.inners[0]), on(&a.inners[1]), on(&f.classes[1])], ["Ignore", "Before", "", ""]);
        assert_eq!(a.methods[0].marks, [(intern("Test"), Some(intern("X"))), (intern("Deprecated"), None)]);
        assert!(a.methods[1].marks.is_empty());
    }
}
