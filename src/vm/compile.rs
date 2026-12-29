//! Turns a method's syntax tree into code for the machine in `run`.
use super::program::{Class, Ct, Method, Program, Scope};
use super::value::{Cls, V};
use crate::java::ast::*;
use crate::java::parse::path;
use crate::java::sym::{intern, s, Sym};
use rustc_hash::FxHashMap;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub enum Op {
    Null,
    True,
    False,
    Int(i32),
    Const(u32),
    Enum(Cls, u16),
    Class(Cls),
    Load(u16),
    /// A field of a local. Stands for `Load` and the `GetF` after it, which it steps over.
    LoadF(u16, u16),
    /// Fields of this object set from fields of a local, as in a copy constructor. Stands for the
    /// first `Load` of a run of such assignments, and steps over all of them.
    CopyF(u16),
    Store(u16),
    /// Read a value the lambda captured.
    Cap(u16),
    Dup,
    Dup2,
    /// Copy the top value beneath the given number of others.
    DupX(u8),
    Pop,
    GetF(u16),
    PutF(u16),
    GetDyn(Sym),
    PutDyn(Sym),
    GetS(u32),
    PutS(u32),
    ArrLen,
    ALoad,
    AStore,
    NewArr(u8, u32),
    ArrLit(u32),
    New(Cls),
    /// Field of a new object, leaving the object.
    SetF(u16),
    EnumNew(u16, Cls),
    Call(u32),
    CallSuper(u32),
    CallStatic(u32),
    Ctor(u32),
    JdkInit(u8),
    Init(Cls),
    Lambda(u32),
    RefBound(Sym),
    RefCls(Cls, Sym),
    /// The function on top is one of these.
    AsIface(Cls),
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
    Ushr,
    And,
    Or,
    Xor,
    Neg,
    Not,
    Inv,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    Inc(u16, i16),
    ToInt,
    ToLong,
    ToDbl,
    ToChar,
    ToShort,
    ToByte,
    Inst(Cls),
    InstArr,
    Jmp(u32),
    JmpF(u32),
    JmpT(u32),
    Iter(u16),
    /// Next item of the collection in local `.0` (position in `.0 + 1`), or jump.
    Next(u16, u32),
    Switch(u32),
    Throw,
    Ret,
    RetV,
}

pub struct Site {
    pub name: Sym,
    pub argc: u8,
    pub hints: Box<[Ct]>,
    /// Some argument is a function, which may have to be told what interface it stands for.
    pub fun: bool,
    /// Class to start from for `super`, static and constructor calls.
    pub cls: Cls,
    /// Receiver class in the high half, index into its methods of this name in the low half.
    pub cache: AtomicU64,
}

pub struct Try {
    pub from: u32,
    pub to: u32,
    pub target: u32,
    /// Empty catches everything.
    pub types: Vec<Cls>,
}

#[derive(PartialEq, Eq, Hash, Debug, Clone)]
pub enum Label {
    Name(Sym),
    Int(i32),
    Str(Arc<String>),
    Char(char),
}

pub struct Code {
    pub name: String,
    pub file: String,
    pub ops: Vec<Op>,
    pub lines: Vec<u32>,
    pub nlocals: usize,
    pub nparams: usize,
    pub consts: Vec<V>,
    pub sites: Vec<Site>,
    pub tries: Vec<Try>,
    pub statics: Vec<(Cls, u16)>,
    pub lambdas: Vec<(&'static Code, usize)>,
    pub switches: Vec<(FxHashMap<Label, u32>, u32)>,
    /// For `CopyF`: the local, and which field goes to which.
    pub copies: Vec<(u16, Box<[(u16, u16)]>)>,
    pub quick: Quick,
}
/// Methods that can be answered on the spot.
#[derive(Clone, Copy, Debug)]
pub enum Quick {
    No,
    /// Gives a field of the object.
    Field(u16),
    /// Gives the same constant every time; the operation that makes it.
    Same(Op),
}

type R<T> = Result<T, String>;

#[derive(Clone, Copy, Debug)]
enum Var {
    Local(u16, Ct),
    Cap(u16, Ct),
}

/// Something that can be assigned to; the objects it needs are already on the stack.
#[derive(Clone, Copy)]
enum Place {
    Local(u16, Ct),
    Field(u16, Ct),
    Dyn(Sym),
    Static(u32, Ct),
    Item,
}

struct Loop {
    label: Option<Sym>,
    brk: Vec<usize>,
    cont: Vec<usize>,
    is_loop: bool,
    fins: usize,
}

struct Comp<'a> {
    p: &'a Program,
    cls: &'static Class,
    /// The code a lambda is written in.
    parent: Option<*mut Comp<'a>>,
    caps: Vec<(Sym, Ct, Var)>,
    scopes: Vec<Vec<(Sym, u16, Ct)>>,
    local_classes: Vec<(Sym, Cls)>,
    n: u16,
    max: u16,
    loops: Vec<Loop>,
    fins: Vec<&'a [Stmt]>,
    label: Option<Sym>,
    ret: Ct,
    line: u32,
    anon: usize,
    c: Code,
}

pub fn method(p: &Program, m: &'static Method) -> &'static Code {
    let cls = p.class(m.cls);
    let (d, i) = m.decl.as_ref().expect("a method with source");
    let md = &d.methods[*i];
    let r = if m.name == s::init { ctor(p, cls, md, m) } else { plain(p, cls, md, m) };
    finish(p, cls, m.name, r)
}

fn finish(p: &Program, cls: &'static Class, name: Sym, r: R<Code>) -> &'static Code {
    Box::leak(Box::new(match r {
        Ok(mut c) => {
            tighten(&mut c);
            c
        }
        Err(e) => {
            let e = format!("{}.{name}: {e}", cls.full);
            p.note(format!("cannot compile {e}"));
            let mut c = blank(cls, name);
            c.nparams = 0;
            c.nlocals = 32;
            c.consts.push(V::str(e));
            c.ops = vec![Op::Const(0), Op::Throw];
            c.lines = vec![0, 0];
            c
        }
    }))
}

fn blank(cls: &Class, name: Sym) -> Code {
    Code {
        name: format!("{}.{name}", cls.full),
        file: cls.file.path.clone(),
        ops: vec![],
        lines: vec![],
        nlocals: 0,
        nparams: 0,
        consts: vec![],
        sites: vec![],
        tries: vec![],
        statics: vec![],
        lambdas: vec![],
        switches: vec![],
        copies: vec![],
        quick: Quick::No,
    }
}
/// Finds what the machine has a shorter way for. Nothing moves, so that jumps stay right.
fn tighten(c: &mut Code) {
    c.quick = match c.ops[..] {
        [Op::Load(0), Op::GetF(i), Op::RetV, ..] if c.nparams == 1 => Quick::Field(i),
        [op @ (Op::Null | Op::True | Op::False | Op::Int(_) | Op::Enum(..)), Op::RetV, ..] => Quick::Same(op),
        _ => Quick::No,
    };
    let mut i = 0;
    while i < c.ops.len() {
        let (mut from, mut run) = (None, vec![]);
        while let Some(&[Op::Load(0), Op::Load(l), Op::GetF(a), Op::PutF(b)]) = c.ops.get(i + run.len() * 4..i + run.len() * 4 + 4) {
            if *from.get_or_insert(l) != l {
                break;
            }
            run.push((a, b));
        }
        if let (Some(l), 2..) = (from, run.len()) {
            c.ops[i] = Op::CopyF(c.copies.len() as u16);
            i += run.len() * 4;
            c.copies.push((l, run.into()));
        } else {
            i += 1;
        }
    }
    for i in 1..c.ops.len() {
        if let (Op::Load(l), Op::GetF(k)) = (c.ops[i - 1], c.ops[i]) {
            c.ops[i - 1] = Op::LoadF(l, k);
        }
    }
}

fn new_comp<'a>(p: &'a Program, cls: &'static Class, name: Sym, is_static: bool) -> Comp<'a> {
    let mut c = Comp {
        p, cls, parent: None, caps: vec![], scopes: vec![vec![]], local_classes: vec![], n: 0, max: 0, loops: vec![], fins: vec![],
        label: None, ret: Ct::Any, line: 0, anon: 0, c: blank(cls, name),
    };
    if !is_static {
        c.declare(s::this, Ct::Cls(cls.id));
    }
    c
}

fn plain(p: &Program, cls: &'static Class, md: &'static Method_, m: &'static Method) -> R<Code> {
    let body = md.body.as_ref().ok_or("abstract method called")?.stmts()?;
    let mut c = new_comp(p, cls, md.name, m.is_static);
    c.ret = m.ret;
    params(&mut c, md, m);
    c.block(&body)?;
    c.op(Op::Ret);
    Ok(c.done())
}
type Method_ = crate::java::ast::Method;
fn params(c: &mut Comp, md: &Method_, m: &Method) {
    for ((n, t), ct) in md.params.iter().zip(&m.params) {
        // An `Integer` is told from an `int` in the body, though not by who calls it.
        let ct = if *ct == Ct::Int { c.ty(t) } else { *ct };
        c.declare(*n, ct);
    }
    c.c.nparams = c.n as usize;
}

fn ctor(p: &Program, cls: &'static Class, md: &'static Method_, m: &'static Method) -> R<Code> {
    let body = md.body.as_ref().ok_or("constructor without a body")?.stmts()?;
    let mut c = new_comp(p, cls, s::init, false);
    params(&mut c, md, m);
    let mut rest = &body[..];
    match body.first() {
        Some(Stmt::Expr(Expr { k: E::Call(None, s::this, a), line })) => {
            c.line = *line;
            c.op(Op::Load(0));
            let h = c.args(a)?;
            c.site(Op::Ctor, s::init, cls.id, h);
            rest = &rest[1..];
        }
        first => {
            let args: &[Expr] = match first {
                Some(Stmt::Expr(Expr { k: E::Call(None, s::super_, a), .. })) => {
                    rest = &rest[1..];
                    a
                }
                _ => &[],
            };
            c.super_ctor(args)?;
            c.op(Op::Init(cls.id));
        }
    }
    c.block(rest)?;
    c.op(Op::Ret);
    Ok(c.done())
}

/// The constructor of a class that declares none: hands its arguments up.
pub fn default_ctor(p: &Program, cls: &'static Class, argc: usize) -> &'static Code {
    let mut c = new_comp(p, cls, s::init, false);
    for i in 0..argc {
        c.declare(intern(&format!("arg{i}")), Ct::Any);
    }
    c.c.nparams = argc + 1;
    let r = (|| {
        c.outer_for_super()?;
        c.op(Op::Load(0));
        for i in 0..argc {
            c.op(Op::Load(i as u16 + 1));
        }
        c.up(vec![Ct::Any; argc]);
        c.op(Op::Init(cls.id));
        c.op(Op::Ret);
        Ok(())
    })();
    finish(p, cls, s::init, r.map(|_| c.done()))
}

/// Field initialisers and initialiser blocks of an instance.
pub fn instance_init(p: &Program, cls: &'static Class) -> &'static Code {
    let d: &'static ClassDecl = unsafe { std::mem::transmute(cls.decl.as_deref().unwrap()) };
    let mut c = new_comp(p, cls, intern("<fields>"), false);
    c.c.nparams = 1;
    let r = (|| {
        for i in &d.inits {
            match i {
                Init::Field { idx, value } if d.fields[*idx].mods & m::STATIC == 0 => {
                    let f = &d.fields[*idx];
                    let slot = cls.slot[&f.name];
                    let t = cls.fields[slot as usize].1;
                    c.op(Op::Load(0));
                    let from = c.expr(value)?;
                    c.widen(t, from);
                    c.op(Op::PutF(slot));
                }
                Init::Block { is_static: false, body } => c.block(body)?,
                _ => {}
            }
        }
        c.op(Op::Ret);
        Ok(())
    })();
    finish(p, cls, intern("<fields>"), r.map(|_| c.done()))
}

pub fn class_init(p: &Program, cls: &'static Class) -> &'static Code {
    let d: &'static ClassDecl = unsafe { std::mem::transmute(cls.decl.as_deref().unwrap()) };
    let name = intern("<clinit>");
    let mut c = new_comp(p, cls, name, true);
    let r = (|| {
        for (i, k) in d.consts.iter().enumerate() {
            let of = match &k.body {
                Some(b) => p.declare(b.clone(), cls.file.clone(), Some(cls.id), false, vec![], intern(&format!("{}.{}$", cls.full, k.name))),
                None => cls.id,
            };
            c.op(Op::EnumNew(i as u16, of));
            let h = c.args(&k.args)?;
            c.site(Op::Ctor, s::init, of, h);
        }
        for i in &d.inits {
            match i {
                Init::Field { idx, value } if d.fields[*idx].mods & m::STATIC != 0 => {
                    let (slot, t) = cls.statics[&d.fields[*idx].name];
                    let from = c.expr(value)?;
                    c.widen(t, from);
                    let r = c.static_ref(cls.id, slot);
                    c.op(Op::PutS(r));
                }
                Init::Block { is_static: true, body } => c.block(body)?,
                _ => {}
            }
        }
        c.op(Op::Ret);
        Ok(())
    })();
    finish(p, cls, name, r.map(|_| c.done()))
}

impl<'a> Comp<'a> {
    fn done(mut self) -> Code {
        self.c.nlocals = self.max as usize;
        self.c.ops.shrink_to_fit();
        self.c.lines.shrink_to_fit();
        self.c.sites.shrink_to_fit();
        self.c.consts.shrink_to_fit();
        self.c
    }
    fn op(&mut self, o: Op) -> usize {
        self.c.ops.push(o);
        self.c.lines.push(self.line);
        self.c.ops.len() - 1
    }
    fn here(&self) -> u32 {
        self.c.ops.len() as u32
    }
    fn patch(&mut self, at: usize) {
        let to = self.here();
        self.patch_to(at, to);
    }
    fn patch_to(&mut self, at: usize, to: u32) {
        match &mut self.c.ops[at] {
            Op::Jmp(t) | Op::JmpF(t) | Op::JmpT(t) | Op::Next(_, t) => *t = to,
            _ => unreachable!(),
        }
    }
    fn slot(&mut self) -> u16 {
        let i = self.n;
        self.n += 1;
        self.max = self.max.max(self.n);
        i
    }
    fn declare(&mut self, n: Sym, t: Ct) -> u16 {
        let i = self.slot();
        self.scopes.last_mut().unwrap().push((n, i, t));
        i
    }
    fn constant(&mut self, v: V) {
        self.c.consts.push(v);
        let i = self.c.consts.len() as u32 - 1;
        self.op(Op::Const(i));
    }
    fn site(&mut self, f: fn(u32) -> Op, name: Sym, cls: Cls, hints: Vec<Ct>) {
        self.c.sites.push(Site { name, argc: hints.len() as u8, fun: hints.iter().any(|h| matches!(h, Ct::Fun(_))), hints: hints.into_iter().map(Ct::plain).collect(), cls, cache: AtomicU64::new(u64::MAX) });
        let i = self.c.sites.len() as u32 - 1;
        self.op(f(i));
    }
    fn static_ref(&mut self, c: Cls, i: u16) -> u32 {
        self.c.statics.push((c, i));
        self.c.statics.len() as u32 - 1
    }
    fn scope(&self) -> Scope<'static> {
        Scope { file: &self.cls.file, outer: self.cls.outer, own: self.cls.decl.as_deref().map(|d| (self.cls.id, d)) }
    }
    fn local_class(&self, n: Sym) -> Option<Cls> {
        self.local_classes.iter().rev().find(|(x, _)| *x == n).map(|x| x.1).or_else(|| self.parent.and_then(|p| unsafe { &*p }.local_class(n)))
    }
    fn resolve(&self, n: Sym) -> Option<Cls> {
        self.local_class(n).or_else(|| self.p.resolve(&self.scope(), n))
    }
    fn ty(&self, t: &Ty) -> Ct {
        if t.dims == 0 {
            if let Some(c) = self.local_class(t.name) {
                return Ct::Cls(c);
            }
        }
        self.p.ct(&self.scope(), t, &[])
    }
    fn widen(&mut self, to: Ct, from: Ct) {
        if to != from {
            match to {
                Ct::Dbl if from != Ct::Null => self.op(Op::ToDbl),
                Ct::Long if from != Ct::Null => self.op(Op::ToLong),
                _ => 0,
            };
        }
    }

    // names

    fn lookup(&mut self, n: Sym) -> Option<Var> {
        for sc in self.scopes.iter().rev() {
            if let Some((_, i, t)) = sc.iter().rev().find(|x| x.0 == n) {
                return Some(Var::Local(*i, *t));
            }
        }
        if let Some(i) = self.caps.iter().position(|c| c.0 == n) {
            return Some(Var::Cap(i as u16, self.caps[i].1));
        }
        let v = unsafe { &mut *self.parent? }.lookup(n)?;
        let (Var::Local(_, t) | Var::Cap(_, t)) = v;
        self.caps.push((n, t, v));
        Some(Var::Cap(self.caps.len() as u16 - 1, t))
    }
    fn load(&mut self, v: Var) -> Ct {
        match v {
            Var::Local(i, t) => {
                self.op(Op::Load(i));
                t
            }
            Var::Cap(i, t) => {
                self.op(Op::Cap(i));
                t
            }
        }
    }
    fn this(&mut self) -> R<Ct> {
        let v = self.lookup(s::this).ok_or("no `this` here")?;
        Ok(self.load(v))
    }
    fn has_this(&mut self) -> bool {
        self.lookup(s::this).is_some()
    }

    /// Whether the nearest field called `n` in a class or its superclasses is a static one.
    fn hides(&self, c: Cls, n: Sym) -> bool {
        let mut c = Some(c);
        while let Some(k) = c.map(|c| self.p.class(c)) {
            if k.statics.contains_key(&n) || k.consts.contains(&n) {
                return true;
            }
            if k.decl.as_ref().is_some_and(|d| d.fields.iter().any(|f| f.name == n)) {
                return false;
            }
            c = k.sup;
        }
        false
    }
    fn static_of(&self, c: Cls, n: Sym) -> Option<(Cls, u16, Ct, bool)> {
        let k = self.p.class(c);
        if let Some(i) = k.consts.iter().position(|x| *x == n) {
            return Some((c, i as u16, Ct::Cls(c), true));
        }
        if let Some(&(i, t)) = k.statics.get(&n) {
            return Some((c, i, t, false));
        }
        k.sup.iter().chain(&k.ifaces).find_map(|a| self.static_of(*a, n))
    }
    fn load_static(&mut self, (c, i, t, konst): (Cls, u16, Ct, bool)) -> Ct {
        if konst {
            self.op(Op::Enum(c, i));
        } else {
            let r = self.static_ref(c, i);
            self.op(Op::GetS(r));
        }
        t
    }

    /// Finds a field by its bare name in this class or the ones around it. Objects needed to reach
    /// it are pushed.
    fn bare_field(&mut self, n: Sym) -> R<Option<Place>> {
        let mut c = self.cls;
        let mut depth = 0;
        loop {
            let val = intern(&format!("val${n}"));
            for f in [n, val] {
                if let Some(&i) = c.slot.get(&f) {
                    if self.has_this() && !self.hides(c.id, f) {
                        self.outward(depth)?;
                        return Ok(Some(Place::Field(i, c.fields[i as usize].1)));
                    }
                }
            }
            if let Some((o, i, t, konst)) = self.static_of(c.id, n) {
                if konst {
                    return Ok(None);
                }
                let r = self.static_ref(o, i);
                return Ok(Some(Place::Static(r, t)));
            }
            let Some(o) = c.outer else { return Ok(None) };
            depth += 1;
            c = self.p.class(o);
        }
    }
    /// Push the object `depth` classes outward.
    fn outward(&mut self, depth: usize) -> R<Ct> {
        let mut t = self.this()?;
        let mut c = self.cls;
        for _ in 0..depth {
            let i = *c.slot.get(&s::outer).filter(|_| c.has_outer).ok_or_else(|| format!("{} has no enclosing object", c.full))?;
            self.op(Op::GetF(i));
            c = self.p.class(c.outer.unwrap());
            t = Ct::Cls(c.id);
        }
        Ok(t)
    }
    /// How far out the nearest enclosing class that is `of` lies.
    fn depth_of(&self, of: Cls) -> Option<usize> {
        let mut c = self.cls;
        let mut d = 0;
        loop {
            if c.anc.contains_key(&of) {
                return Some(d);
            }
            c = self.p.class(c.outer?);
            d += 1;
        }
    }

    fn is_var(&mut self, n: Sym) -> bool {
        if self.lookup(n).is_some() {
            return true;
        }
        let mut c = self.cls;
        loop {
            if c.slot.contains_key(&n) || c.slot.contains_key(&intern(&format!("val${n}"))) || self.static_of(c.id, n).is_some() {
                return true;
            }
            match c.outer {
                Some(o) => c = self.p.class(o),
                None => return self.static_import(n).is_some(),
            }
        }
    }
    fn static_import(&self, n: Sym) -> Option<(Cls, u16, Ct, bool)> {
        self.cls.file.statics.iter().filter(|(x, _)| *x == n || x.str() == "*").find_map(|(_, c)| {
            let c = self.p.resolve(&self.scope(), *c)?;
            self.static_of(c, n)
        })
    }
    /// The class an expression names, if it names one rather than a value.
    fn as_type(&mut self, e: &Expr) -> Option<Cls> {
        match &e.k {
            E::Name(n) => {
                if self.is_var(*n) {
                    return None;
                }
                self.resolve(*n)
            }
            E::Field(o, n) => {
                if let Some(c) = self.as_type(o) {
                    return if self.static_of(c, *n).is_some() { None } else { self.p.inner(c, *n).or_else(|| self.p.known(path(e)?)) };
                }
                let full = path(e)?;
                let head = intern(full.str().split('.').next().unwrap());
                if self.is_var(head) || !head.str().starts_with(|c: char| c.is_lowercase()) {
                    return None;
                }
                self.resolve(full)
            }
            E::TypeRef(t) if t.dims == 0 => self.resolve(t.name),
            _ => None,
        }
    }

    // statements

    fn block(&mut self, b: &'a [Stmt]) -> R<()> {
        self.scopes.push(vec![]);
        let (n, l) = (self.n, self.local_classes.len());
        for x in b {
            self.stmt(x)?;
        }
        self.scopes.pop();
        self.n = n;
        self.local_classes.truncate(l);
        Ok(())
    }

    fn local(&mut self, t: &Ty, vs: &'a [(Sym, Option<Expr>)]) -> R<()> {
        let ct = self.ty(t);
        for (n, init) in vs {
            if let Some(e) = init {
                let from = self.expr(e)?;
                self.widen(ct, from);
                let i = self.declare(*n, ct);
                self.op(Op::Store(i));
            } else {
                let i = self.declare(*n, ct);
                self.op(Op::Null);
                self.op(Op::Store(i));
            }
        }
        Ok(())
    }

    fn body(&mut self, b: &'a Stmt) -> R<()> {
        self.block(std::slice::from_ref(b))
    }

    fn stmt(&mut self, st: &'a Stmt) -> R<()> {
        let label = self.label.take();
        match st {
            Stmt::Empty => {}
            Stmt::Local(t, vs) => self.local(t, vs)?,
            Stmt::Expr(e) => self.effect(e)?,
            Stmt::Block(b) => self.block(b)?,
            Stmt::If(c, a, b) => {
                let no = self.jump_if(c, false)?;
                self.body(a)?;
                if let Some(b) = b {
                    let end = self.op(Op::Jmp(0));
                    no.into_iter().for_each(|x| self.patch(x));
                    self.body(b)?;
                    self.patch(end);
                } else {
                    no.into_iter().for_each(|x| self.patch(x));
                }
            }
            Stmt::While(c, b) => {
                let top = self.here();
                let out = self.jump_if(c, false)?;
                self.enter(label, true);
                self.body(b)?;
                self.op(Op::Jmp(top));
                out.into_iter().for_each(|x| self.patch(x));
                self.leave(top);
            }
            Stmt::Do(b, c) => {
                let top = self.here();
                self.enter(label, true);
                self.body(b)?;
                let test = self.here();
                let again = self.jump_if(c, true)?;
                again.into_iter().for_each(|x| self.patch_to(x, top));
                self.leave(test);
            }
            Stmt::For(init, c, step, b) => {
                self.scopes.push(vec![]);
                let n = self.n;
                for x in init {
                    self.stmt(x)?;
                }
                let top = self.here();
                let out = match c {
                    Some(c) => self.jump_if(c, false)?,
                    None => vec![],
                };
                self.enter(label, true);
                self.body(b)?;
                let next = self.here();
                for x in step {
                    self.effect(x)?;
                }
                self.op(Op::Jmp(top));
                out.into_iter().for_each(|x| self.patch(x));
                self.leave(next);
                self.scopes.pop();
                self.n = n;
            }
            Stmt::Each(t, name, e, b) => {
                self.scopes.push(vec![]);
                let n = self.n;
                self.expr(e)?;
                let it = self.slot();
                self.slot();
                self.op(Op::Iter(it));
                let top = self.op(Op::Next(it, 0)) as u32;
                let ct = self.ty(t);
                let v = self.declare(*name, ct);
                self.op(Op::Store(v));
                self.enter(label, true);
                self.body(b)?;
                self.op(Op::Jmp(top));
                self.patch(top as usize);
                self.leave(top);
                self.scopes.pop();
                self.n = n;
            }
            Stmt::Return(e) => {
                if let Some(e) = e {
                    let t = self.expr(e)?;
                    let r = self.ret;
                    self.widen(r, t);
                }
                if !self.fins.is_empty() {
                    let tmp = self.slot();
                    if e.is_some() {
                        self.op(Op::Store(tmp));
                    }
                    self.run_fins(0)?;
                    if e.is_some() {
                        self.op(Op::Load(tmp));
                    }
                }
                self.op(if e.is_some() { Op::RetV } else { Op::Ret });
            }
            Stmt::Break(l) | Stmt::Continue(l) => {
                let is_break = matches!(st, Stmt::Break(_));
                let i = self
                    .loops
                    .iter()
                    .rposition(|x| match l {
                        Some(l) => x.label == Some(*l),
                        None => is_break || x.is_loop,
                    })
                    .ok_or("break outside a loop")?;
                self.run_fins(self.loops[i].fins)?;
                let j = self.op(Op::Jmp(0));
                if is_break {
                    self.loops[i].brk.push(j);
                } else {
                    self.loops[i].cont.push(j);
                }
            }
            Stmt::Throw(e) => {
                self.expr(e)?;
                self.op(Op::Throw);
            }
            Stmt::Label(l, b) => {
                self.label = Some(*l);
                self.stmt(b)?;
                self.label = None;
            }
            Stmt::Class(d) => {
                let c = self.declare_class(d, d.name)?;
                self.local_classes.push((d.name, c));
            }
            Stmt::Switch(e, arms) => self.switch(e, arms, label)?,
            Stmt::Try { res, body, catches, fin } => self.try_(res, body, catches, fin.as_deref())?,
        }
        Ok(())
    }

    fn enter(&mut self, label: Option<Sym>, is_loop: bool) {
        self.loops.push(Loop { label, brk: vec![], cont: vec![], is_loop, fins: self.fins.len() });
    }
    fn leave(&mut self, cont: u32) {
        let l = self.loops.pop().unwrap();
        l.brk.into_iter().for_each(|x| self.patch(x));
        l.cont.into_iter().for_each(|x| self.patch_to(x, cont));
    }
    fn run_fins(&mut self, down_to: usize) -> R<()> {
        let saved = self.fins.clone();
        while self.fins.len() > down_to {
            let f = self.fins.pop().unwrap();
            self.block(f)?;
        }
        self.fins = saved;
        Ok(())
    }

    fn try_(&mut self, res: &'a [Stmt], body: &'a [Stmt], catches: &'a [(Vec<Ty>, Sym, Vec<Stmt>)], fin: Option<&'a [Stmt]>) -> R<()> {
        self.scopes.push(vec![]);
        let n = self.n;
        if let Some(f) = fin {
            self.fins.push(f);
        }
        let from = self.here();
        for r in res {
            self.stmt(r)?;
        }
        self.block(body)?;
        let to = self.here();
        let mut ends = vec![self.op(Op::Jmp(0))];
        for (tys, name, b) in catches {
            // Nothing here is what an unknown type names, so that catches nothing.
            let types = tys.iter().map(|t| self.resolve(t.name).unwrap_or_else(|| self.p.id(t.name))).collect();
            let target = self.here();
            self.c.tries.push(Try { from, to, target, types });
            self.scopes.push(vec![]);
            let ct = self.ty(&tys[0]);
            let i = self.declare(*name, ct);
            self.op(Op::Store(i));
            self.block(b)?;
            self.scopes.pop();
            ends.push(self.op(Op::Jmp(0)));
        }
        if let Some(f) = fin {
            self.fins.pop();
            let target = self.here();
            self.c.tries.push(Try { from, to: target, target, types: vec![] });
            let tmp = self.slot();
            self.op(Op::Store(tmp));
            self.block(f)?;
            self.op(Op::Load(tmp));
            self.op(Op::Throw);
            ends.into_iter().for_each(|x| self.patch(x));
            self.block(f)?;
        } else {
            ends.into_iter().for_each(|x| self.patch(x));
        }
        self.scopes.pop();
        self.n = n;
        Ok(())
    }

    fn switch(&mut self, e: &'a Expr, arms: &'a [(Vec<Option<Expr>>, Vec<Stmt>)], label: Option<Sym>) -> R<()> {
        let t = self.expr(e)?;
        let named = matches!(t, Ct::Any) || matches!(t, Ct::Cls(c) if self.p.class(c).kind == Kind::Enum);
        self.scopes.push(vec![]);
        let n = self.n;
        let mut map: FxHashMap<Label, u32> = FxHashMap::default();
        let table = self.c.switches.len();
        let mut tests = vec![];
        let simple = arms.iter().flat_map(|a| &a.0).flatten().all(|l| match l.k {
            E::Name(_) => named,
            E::Int(_) | E::Str(_) | E::Char(_) => true,
            _ => false,
        });
        let mut skip = None;
        if simple {
            self.c.switches.push((FxHashMap::default(), 0));
            self.op(Op::Switch(table as u32));
        } else {
            let tmp = self.slot();
            self.op(Op::Store(tmp));
            for (i, a) in arms.iter().enumerate() {
                for l in a.0.iter().flatten() {
                    self.op(Op::Load(tmp));
                    self.expr(l)?;
                    self.op(Op::Eq);
                    tests.push((self.op(Op::JmpT(0)), i));
                }
            }
            skip = Some(self.op(Op::Jmp(0)));
        }
        self.enter(label, false);
        let mut default = None;
        for (i, (labels, body)) in arms.iter().enumerate() {
            let at = self.here();
            tests.iter().filter(|t| t.1 == i).map(|t| t.0).collect::<Vec<_>>().into_iter().for_each(|x| self.patch_to(x, at));
            for l in labels {
                let key = match l.as_ref().map(|l| &l.k) {
                    None => {
                        default = Some(at);
                        continue;
                    }
                    Some(E::Name(n)) => Label::Name(*n),
                    Some(E::Int(n)) => Label::Int(*n),
                    Some(E::Str(x)) => Label::Str(x.clone()),
                    Some(E::Char(c)) => Label::Char(*c),
                    _ => continue,
                };
                map.insert(key, at);
            }
            for x in body {
                self.stmt(x)?;
            }
        }
        let end = self.here();
        if simple {
            self.c.switches[table] = (map, default.unwrap_or(end));
        } else {
            self.patch_to(skip.unwrap(), default.unwrap_or(end));
        }
        self.leave(end);
        self.scopes.pop();
        self.n = n;
        Ok(())
    }

    // expressions

    /// An expression whose value is not used.
    fn effect(&mut self, e: &'a Expr) -> R<()> {
        self.line = e.line;
        match &e.k {
            E::Assign(op, l, r) => self.assign(op, l, r, false).map(|_| ()),
            E::IncDec(op, _, l) => self.incdec(op, true, l, false).map(|_| ()),
            _ => {
                self.expr(e)?;
                self.op(Op::Pop);
                Ok(())
            }
        }
    }

    /// Jumps when `e` equals `when`; returns the jumps to patch.
    fn jump_if(&mut self, e: &'a Expr, when: bool) -> R<Vec<usize>> {
        match &e.k {
            E::Un("!", x) => self.jump_if(x, !when),
            E::Bin(op @ ("&&" | "||"), a, b) => {
                if (*op == "&&") == when {
                    // Both must hold: leave early when the first decides it.
                    let out = self.jump_if(a, !when)?;
                    let r = self.jump_if(b, when)?;
                    out.into_iter().for_each(|x| self.patch(x));
                    Ok(r)
                } else {
                    let mut r = self.jump_if(a, when)?;
                    r.extend(self.jump_if(b, when)?);
                    Ok(r)
                }
            }
            _ => {
                self.expr(e)?;
                Ok(vec![self.op(if when { Op::JmpT(0) } else { Op::JmpF(0) })])
            }
        }
    }

    fn args(&mut self, a: &'a [Expr]) -> R<Vec<Ct>> {
        a.iter().map(|x| self.expr(x)).collect()
    }

    fn expr(&mut self, e: &'a Expr) -> R<Ct> {
        self.line = e.line;
        Ok(match &e.k {
            E::Null => {
                self.op(Op::Null);
                Ct::Null
            }
            E::Bool(b) => {
                self.op(if *b { Op::True } else { Op::False });
                Ct::Bool
            }
            E::Int(n) => {
                self.op(Op::Int(*n));
                Ct::Int
            }
            E::Long(n) => {
                self.constant(V::Long(*n));
                Ct::Long
            }
            E::Dbl(n) => {
                self.constant(V::Dbl(*n));
                Ct::Dbl
            }
            E::Char(c) => {
                self.constant(V::Char(*c));
                Ct::Char
            }
            E::Str(x) => {
                self.constant(V::Str(x.clone()));
                self.string()
            }
            E::This => self.this()?,
            E::Super => return Err("bare super".into()),
            E::Name(n) => self.name(*n)?,
            E::Field(o, n) => self.field(e, o, *n)?,
            E::Call(t, n, a) => self.call(t.as_deref(), *n, a)?,
            E::New(outer, t, a, body) => self.new_(outer.as_deref(), t, a, body.as_ref())?,
            E::NewArray(t, sizes) => {
                for x in sizes {
                    self.expr(x)?;
                }
                let z = if super::program::primitive(t) { super::program::zero(self.ty(t)) } else { V::Null };
                self.c.consts.push(z);
                let k = self.c.consts.len() as u32 - 1;
                self.op(Op::NewArr(sizes.len() as u8, k));
                Ct::Arr
            }
            E::ArrayLit(t, v) => {
                let ct = self.ty(t);
                for x in v {
                    let from = self.expr(x)?;
                    self.widen(ct, from);
                }
                self.op(Op::ArrLit(v.len() as u32));
                Ct::Arr
            }
            E::Index(a, i) => {
                self.expr(a)?;
                self.expr(i)?;
                self.op(Op::ALoad);
                Ct::Any
            }
            E::Un(op, x) => {
                let t = self.expr(x)?;
                match *op {
                    "!" => self.op(Op::Not),
                    "-" => self.op(Op::Neg),
                    "~" => self.op(Op::Inv),
                    _ => 0,
                };
                t.plain()
            }
            E::IncDec(op, pre, l) => self.incdec(op, *pre, l, true)?,
            E::Assign(op, l, r) => self.assign(op, l, r, true)?,
            E::Bin(op, a, b) => self.bin(e, op, a, b)?,
            E::Cond(c, a, b) => {
                let no = self.jump_if(c, false)?;
                let ta = self.expr(a)?;
                let end = self.op(Op::Jmp(0));
                no.into_iter().for_each(|x| self.patch(x));
                let tb = self.expr(b)?;
                self.patch(end);
                match (ta, tb) {
                    (a, b) if a == b => a,
                    (a, b) if a.plain() == b.plain() => Ct::Int,
                    (Ct::Null, x) | (x, Ct::Null) => x,
                    (Ct::Cls(a), Ct::Cls(b)) if self.p.is_a(a, b) => tb,
                    (Ct::Cls(a), Ct::Cls(b)) if self.p.is_a(b, a) => ta,
                    _ => Ct::Any,
                }
            }
            E::Cast(t, x) => {
                let from = self.expr(x)?;
                let to = self.ty(t);
                match t.name {
                    _ if t.dims > 0 => 0,
                    s::short => self.op(Op::ToShort),
                    s::byte => self.op(Op::ToByte),
                    s::int => self.op(Op::ToInt),
                    s::long => self.op(Op::ToLong),
                    s::double | s::float => self.op(Op::ToDbl),
                    s::char_ => self.op(Op::ToChar),
                    _ => match (&x.k, &to) {
                        (E::Lambda(..) | E::MethodRef(..), Ct::Cls(c)) => self.op(Op::AsIface(*c)),
                        _ => 0,
                    },
                };
                if to == Ct::Any && from != Ct::Null {
                    Ct::Any
                } else {
                    to
                }
            }
            E::InstanceOf(x, t) => {
                self.expr(x)?;
                if t.dims > 0 {
                    self.op(Op::InstArr);
                } else {
                    let c = self.resolve(t.name).or_else(|| self.p.stray(self.cls.file.package, t.name)).ok_or_else(|| format!("unknown type {}", t.name))?;
                    self.op(Op::Inst(c));
                }
                Ct::Bool
            }
            E::ClassLit(t) => {
                let c = self.p.named(t.name).or_else(|| self.resolve(t.name)).unwrap_or(0);
                self.op(Op::Class(c));
                Ct::Cls(self.p.id(intern("Class")))
            }
            E::Lambda(ps, body) => self.lambda(ps, body)?,
            E::MethodRef(t, n) => {
                match &t.k {
                    E::TypeRef(t) if t.dims > 0 => {
                        let c = self.p.id(intern("Array"));
                        self.op(Op::RefCls(c, *n));
                    }
                    E::Super => {
                        self.this()?;
                        self.op(Op::RefBound(*n));
                    }
                    // `T::getRule`: any object, found by what it turns out to be.
                    E::Name(x) if !self.is_var(*x) && self.cls.tparams.contains(x) => {
                        let c = self.p.id(intern("Object"));
                        self.op(Op::RefCls(c, *n));
                    }
                    _ => match self.as_type(t) {
                        Some(c) => {
                            self.op(Op::RefCls(c, *n));
                        }
                        None => {
                            self.expr(t)?;
                            self.op(Op::RefBound(*n));
                        }
                    },
                }
                Ct::Fun(u8::MAX)
            }
            E::TypeRef(t) => return Err(format!("type {} used as a value", t.name)),
        })
    }

    fn string(&self) -> Ct {
        Ct::Cls(self.p.id(intern("String")))
    }

    fn name(&mut self, n: Sym) -> R<Ct> {
        if let Some(v) = self.lookup(n) {
            return Ok(self.load(v));
        }
        if let Some(p) = self.bare_field(n)? {
            return Ok(self.get(p));
        }
        let mut c = Some(self.cls);
        while let Some(k) = c {
            if let Some(x) = self.static_of(k.id, n) {
                return Ok(self.load_static(x));
            }
            c = k.outer.map(|o| self.p.class(o));
        }
        if let Some(x) = self.static_import(n) {
            return Ok(self.load_static(x));
        }
        Err(format!("unknown name {n}, line {}", self.line))
    }

    fn field(&mut self, whole: &'a Expr, o: &'a Expr, n: Sym) -> R<Ct> {
        if n == s::this {
            let c = self.as_type(o).ok_or("this of what?")?;
            let d = self.depth_of(c).ok_or("not inside that class")?;
            return self.outward(d);
        }
        if let Some(c) = self.as_type(o) {
            if let Some(x) = self.static_of(c, n) {
                return Ok(self.load_static(x));
            }
            if let Some(v) = super::jdk::static_field(self.p, c, n) {
                let t = match v {
                    V::Int(_) => Ct::Int,
                    V::Long(_) => Ct::Long,
                    _ => Ct::Any,
                };
                self.constant(v);
                return Ok(t);
            }
            return Err(format!("unknown static {:?}.{n}, line {}", self.p.name(c), whole.line));
        }
        let t = self.holder(o)?;
        let p = self.member(t, n);
        Ok(self.get(p))
    }
    /// What a field is read from or written to. `super.x` is a field of this same object.
    fn holder(&mut self, o: &'a Expr) -> R<Ct> {
        if let E::Super = o.k {
            self.this()?;
            return Ok(self.cls.sup.map_or(Ct::Any, Ct::Cls));
        }
        self.expr(o)
    }
    fn member(&mut self, t: Ct, n: Sym) -> Place {
        if let Ct::Cls(c) = t {
            let k = self.p.class(c);
            if let Some(&i) = k.slot.get(&n) {
                return Place::Field(i, k.fields[i as usize].1);
            }
        }
        Place::Dyn(n)
    }
    fn get(&mut self, p: Place) -> Ct {
        match p {
            Place::Local(i, t) => {
                self.op(Op::Load(i));
                t
            }
            Place::Field(i, t) => {
                self.op(Op::GetF(i));
                t
            }
            Place::Dyn(s::length) => {
                self.op(Op::ArrLen);
                Ct::Int
            }
            Place::Dyn(n) => {
                self.op(Op::GetDyn(n));
                Ct::Any
            }
            Place::Static(i, t) => {
                self.op(Op::GetS(i));
                t
            }
            Place::Item => {
                self.op(Op::ALoad);
                Ct::Any
            }
        }
    }
    fn put(&mut self, p: Place) {
        self.op(match p {
            Place::Local(i, _) => Op::Store(i),
            Place::Field(i, _) => Op::PutF(i),
            Place::Dyn(n) => Op::PutDyn(n),
            Place::Static(i, _) => Op::PutS(i),
            Place::Item => Op::AStore,
        });
    }
    fn place(&mut self, e: &'a Expr) -> R<Place> {
        match &e.k {
            E::Name(n) => {
                if let Some(Var::Local(i, t)) = self.lookup(*n) {
                    return Ok(Place::Local(i, t));
                }
                self.bare_field(*n)?.ok_or_else(|| format!("cannot assign {n}"))
            }
            E::Field(o, n) => {
                if let Some(c) = self.as_type(o) {
                    let (c, i, t, _) = self.static_of(c, *n).ok_or("unknown static")?;
                    return Ok(Place::Static(self.static_ref(c, i), t));
                }
                let t = self.holder(o)?;
                Ok(self.member(t, *n))
            }
            E::Index(a, i) => {
                self.expr(a)?;
                self.expr(i)?;
                Ok(Place::Item)
            }
            _ => Err("cannot assign to that".into()),
        }
    }
    fn place_ct(p: Place) -> (Ct, u8) {
        match p {
            Place::Local(_, t) | Place::Static(_, t) => (t, 0),
            Place::Field(_, t) => (t, 1),
            Place::Dyn(_) => (Ct::Any, 1),
            Place::Item => (Ct::Any, 2),
        }
    }

    fn assign(&mut self, op: &str, l: &'a Expr, r: &'a Expr, want: bool) -> R<Ct> {
        let p = self.place(l)?;
        let (t, under) = Self::place_ct(p);
        if op == "=" {
            let from = self.expr(r)?;
            self.widen(t, from);
        } else {
            match under {
                1 => {
                    self.op(Op::Dup);
                }
                2 => {
                    self.op(Op::Dup2);
                }
                _ => {}
            }
            self.get(p);
            self.expr(r)?;
            self.op(match op {
                "+=" => Op::Add,
                "-=" => Op::Sub,
                "*=" => Op::Mul,
                "/=" => Op::Div,
                "%=" => Op::Rem,
                "&=" => Op::And,
                "|=" => Op::Or,
                _ => Op::Xor,
            });
            if t.plain() == Ct::Int {
                self.op(Op::ToInt);
            }
        }
        if want {
            self.op(Op::DupX(under));
        }
        self.put(p);
        Ok(t)
    }

    fn incdec(&mut self, op: &str, pre: bool, l: &'a Expr, want: bool) -> R<Ct> {
        let d = if op == "++" { 1 } else { -1 };
        let p = self.place(l)?;
        let (t, under) = Self::place_ct(p);
        if let (Place::Local(i, _), false) = (p, want) {
            self.op(Op::Inc(i, d));
            return Ok(t);
        }
        match under {
            1 => {
                self.op(Op::Dup);
            }
            2 => {
                self.op(Op::Dup2);
            }
            _ => {}
        }
        self.get(p);
        if want && !pre {
            self.op(Op::DupX(under));
        }
        self.op(Op::Int(d as i32));
        self.op(Op::Add);
        if want && pre {
            self.op(Op::DupX(under));
        }
        self.put(p);
        Ok(t)
    }

    fn bin(&mut self, e: &'a Expr, op: &'static str, a: &'a Expr, b: &'a Expr) -> R<Ct> {
        if op == "&&" || op == "||" {
            let no = self.jump_if(e, false)?;
            self.op(Op::True);
            let end = self.op(Op::Jmp(0));
            no.into_iter().for_each(|x| self.patch(x));
            self.op(Op::False);
            self.patch(end);
            return Ok(Ct::Bool);
        }
        let ta = self.expr(a)?;
        let tb = self.expr(b)?;
        self.op(match op {
            "+" => Op::Add,
            "-" => Op::Sub,
            "*" => Op::Mul,
            "/" => Op::Div,
            "%" => Op::Rem,
            "<<" => Op::Shl,
            ">>" => Op::Shr,
            ">>>" => Op::Ushr,
            "&" => Op::And,
            "|" => Op::Or,
            "^" => Op::Xor,
            "<" => Op::Lt,
            "<=" => Op::Le,
            ">" => Op::Gt,
            ">=" => Op::Ge,
            "==" => Op::Eq,
            _ => Op::Ne,
        });
        Ok(match op {
            "<" | "<=" | ">" | ">=" | "==" | "!=" => Ct::Bool,
            "+" if ta == self.string() || tb == self.string() => self.string(),
            _ if ta == Ct::Dbl || tb == Ct::Dbl => Ct::Dbl,
            _ if ta == Ct::Long || tb == Ct::Long => Ct::Long,
            _ if ta == Ct::Bool || tb == Ct::Bool => Ct::Bool,
            _ if ta == Ct::Any || tb == Ct::Any => Ct::Any,
            _ => Ct::Int,
        })
    }

    fn lambda(&mut self, ps: &'a [(Sym, Option<Ty>)], body: &'a LambdaBody) -> R<Ct> {
        let me: *mut Comp<'a> = self;
        let mut c = new_comp(self.p, self.cls, intern("lambda"), true);
        c.c.name = format!("{} lambda at {}", self.c.name, self.line);
        c.parent = Some(me);
        c.line = self.line;
        c.slot();
        for (n, t) in ps {
            let ct = t.as_ref().map_or(Ct::Any, |t| c.ty(t));
            c.declare(*n, ct);
        }
        c.c.nparams = ps.len() + 1;
        match body {
            LambdaBody::Expr(e) => {
                c.expr(e)?;
                c.op(Op::RetV);
            }
            LambdaBody::Block(b) => {
                c.block(b)?;
                c.op(Op::Ret);
            }
        }
        let caps = std::mem::take(&mut c.caps);
        for (_, _, v) in &caps {
            self.load(*v);
        }
        let mut code = c.done();
        tighten(&mut code);
        let code: &'static Code = Box::leak(Box::new(code));
        self.c.lambdas.push((code, caps.len()));
        let i = self.c.lambdas.len() as u32 - 1;
        self.op(Op::Lambda(i));
        Ok(Ct::Fun(ps.len() as u8))
    }

    // calls

    fn call(&mut self, t: Option<&'a Expr>, n: Sym, a: &'a [Expr]) -> R<Ct> {
        let line = self.line;
        let Some(t) = t else { return self.bare_call(n, a) };
        if let E::Super = t.k {
            self.this()?;
            let h = self.args(a)?;
            let c = self.cls.sup.unwrap_or(0);
            // An anonymous class made from an interface finds defaults there.
            let from = if self.p.class(c).vt.contains_key(&n) { c } else { self.cls.ifaces.iter().copied().find(|i| self.p.class(*i).vt.contains_key(&n)).unwrap_or(c) };
            self.line = line;
            self.site(Op::CallSuper, n, from, h);
            return Ok(self.returns(from, n, a.len()));
        }
        if let E::Field(o, s::super_) = &t.k {
            let c = self.as_type(o).ok_or("super of what?")?;
            self.this()?;
            let h = self.args(a)?;
            self.site(Op::CallSuper, n, c, h);
            return Ok(self.returns(c, n, a.len()));
        }
        if let Some(c) = self.as_type(t) {
            let h = self.args(a)?;
            self.line = line;
            self.site(Op::CallStatic, n, c, h);
            return Ok(self.returns(c, n, a.len()));
        }
        let ct = self.expr(t)?;
        let h = self.args(a)?;
        self.line = line;
        // `list.remove(x)` with an `Integer` takes out the number itself, not what is at that place. A class of
        // XMage's that has a `remove` of its own means that one. What comes out of a collection is not known
        // to be an `Integer` here, so `a.remove(b.get(0))` would go by the place. XMage has none like that.
        let own = matches!(ct, Ct::Cls(c) if self.p.class(c).vt.contains_key(&s::remove));
        let n = if n == s::remove && h[..] == [Ct::Integer] && !own { s::removeFirstOccurrence } else { n };
        self.site(Op::Call, n, 0, h);
        Ok(match ct {
            Ct::Cls(c) => self.returns(c, n, a.len()),
            _ => Ct::Any,
        })
    }

    /// The type a call gives, when every overload agrees.
    fn returns(&self, c: Cls, n: Sym, argc: usize) -> Ct {
        let k = self.p.class(c);
        let Some(ms) = k.vt.get(&n) else { return super::jdk::returns(self.p, c, n) };
        let mut r = None;
        for m in ms.iter().filter(|m| m.varargs || m.params.len() == argc) {
            match r {
                None => r = Some(m.ret),
                Some(x) if x == m.ret => {}
                // An override may return something narrower; the nearest is listed first.
                Some(Ct::Cls(a)) if matches!(m.ret, Ct::Cls(b) if self.p.is_a(a, b)) => {}
                _ => return Ct::Any,
            }
        }
        r.unwrap_or(Ct::Any)
    }

    fn bare_call(&mut self, n: Sym, a: &'a [Expr]) -> R<Ct> {
        let line = self.line;
        let mut c = self.cls;
        let mut depth = 0;
        loop {
            if let Some(ms) = c.vt.get(&n) {
                let all_static = ms.iter().filter(|m| m.varargs || m.params.len() == a.len()).all(|m| m.is_static);
                if all_static || !self.has_this() {
                    let h = self.args(a)?;
                    self.line = line;
                    self.site(Op::CallStatic, n, c.id, h);
                } else {
                    self.outward(depth)?;
                    let h = self.args(a)?;
                    self.line = line;
                    self.site(Op::Call, n, 0, h);
                }
                return Ok(self.returns(c.id, n, a.len()));
            }
            match c.outer {
                Some(o) => c = self.p.class(o),
                None => break,
            }
            depth += 1;
        }
        let imported = self.cls.file.statics.iter().filter(|(x, _)| *x == n || x.str() == "*").find_map(|(x, k)| {
            let k = self.p.resolve(&self.scope(), *k)?;
            (*x == n || self.p.class(k).vt.contains_key(&n) || super::jdk::imports(k, n.str())).then_some(k)
        });
        if let Some(k) = imported {
            let h = self.args(a)?;
            self.line = line;
            self.site(Op::CallStatic, n, k, h);
            return Ok(self.returns(k, n, a.len()));
        }
        if (n == s::values && a.is_empty()) || (n == s::valueOf && a.len() == 1) {
            let mut c = Some(self.cls);
            while let Some(k) = c {
                if k.kind == Kind::Enum {
                    let h = self.args(a)?;
                    self.site(Op::CallStatic, n, k.id, h);
                    return Ok(if n == s::values { Ct::Arr } else { Ct::Cls(k.id) });
                }
                c = k.outer.map(|o| self.p.class(o));
            }
        }
        // A library method: of the nearest class that extends a library type, or of any object.
        let mut c = self.cls;
        let mut depth = 0;
        while c.base == super::program::BaseKind::None {
            match c.outer {
                Some(o) if c.has_outer => c = self.p.class(o),
                _ => {
                    depth = 0;
                    break;
                }
            }
            depth += 1;
        }
        self.outward(depth)?;
        let h = self.args(a)?;
        self.line = line;
        self.site(Op::Call, n, 0, h);
        Ok(super::jdk::returns(self.p, self.cls.id, n))
    }

    /// Before the superclass constructor: give it its own enclosing object.
    fn outer_for_super(&mut self) -> R<()> {
        let Some(sup) = self.cls.sup.map(|c| self.p.class(c)) else { return Ok(()) };
        if !sup.has_outer {
            return Ok(());
        }
        let mine = self.cls.slot[&s::outer];
        let theirs = sup.slot[&s::outer];
        if mine == theirs {
            return Ok(());
        }
        let want = sup.outer.unwrap();
        let Some(d) = self.depth_of(want) else { return Ok(()) };
        self.op(Op::Load(0));
        self.outward(d.max(1))?;
        self.op(Op::PutF(theirs));
        Ok(())
    }
    /// `this` and the arguments are pushed; call the superclass constructor.
    fn up(&mut self, h: Vec<Ct>) {
        let sup = self.cls.sup.unwrap_or(0);
        if self.p.class(sup).decl.is_some() {
            self.site(Op::Ctor, s::init, sup, h);
        } else {
            self.op(Op::JdkInit(h.len() as u8));
        }
    }
    fn super_ctor(&mut self, a: &'a [Expr]) -> R<()> {
        self.outer_for_super()?;
        self.op(Op::Load(0));
        let h = self.args(a)?;
        self.up(h);
        Ok(())
    }

    /// Declares an anonymous or local class, working out which locals it uses.
    fn declare_class(&mut self, d: &Arc<ClassDecl>, name: Sym) -> R<Cls> {
        let mut names = vec![];
        names_in_class(d, &mut names);
        names.sort();
        names.dedup();
        let mut caps = vec![];
        for n in names {
            if n == s::this {
                continue;
            }
            if let Some(Var::Local(_, t) | Var::Cap(_, t)) = self.lookup(n) {
                caps.push((n, t));
            }
        }
        // Classes declared alongside keep their own captures reachable by name.
        self.anon += 1;
        let full = intern(&format!("{}${}.{}.{}{}", self.cls.full, self.c.name.rsplit('.').next().unwrap(), self.line, name, self.anon));
        let has = self.has_this();
        let own = self.cls.id;
        Ok(self.p.declare(d.clone(), self.cls.file.clone(), Some(own), has, caps, full))
    }

    fn new_(&mut self, outer: Option<&'a Expr>, t: &'a Ty, a: &'a [Expr], body: Option<&'a Arc<ClassDecl>>) -> R<Ct> {
        let line = self.line;
        let c = match body {
            Some(b) => self.declare_class(b, s::empty)?,
            None => match outer {
                Some(_) => {
                    // `outer.new Inner()`: the name is looked up in the outer object's class.
                    self.resolve(t.name).or_else(|| self.p.stray(self.cls.file.package, t.name)).ok_or_else(|| format!("unknown class {}", t.name))?
                }
                None => self.resolve(t.name).or_else(|| self.p.stray(self.cls.file.package, t.name)).ok_or_else(|| format!("unknown class {}, line {line}", t.name))?,
            },
        };
        let k = self.p.class(c);
        if k.decl.is_none() {
            let h = self.args(a)?;
            self.line = line;
            self.site(Op::CallStatic, s::new, c, h);
            return Ok(Ct::Cls(c));
        }
        self.op(Op::New(c));
        if k.has_outer {
            match outer {
                Some(o) => {
                    self.expr(o)?;
                }
                None => {
                    let d = if body.is_some() { 0 } else { self.depth_of(k.outer.unwrap()).ok_or_else(|| format!("no enclosing object for {}", k.full))? };
                    self.outward(d)?;
                }
            }
            self.op(Op::SetF(k.slot[&s::outer]));
        }
        for (n, _) in &k.caps {
            let slot = k.slot[&intern(&format!("val${n}"))];
            match self.lookup(*n) {
                Some(v) => {
                    self.load(v);
                }
                None => {
                    // A local class made from inside itself: hand on what it holds.
                    let p = self.bare_field(*n)?.ok_or_else(|| format!("lost {n}"))?;
                    self.get(p);
                }
            }
            self.op(Op::SetF(slot));
        }
        self.op(Op::Dup);
        let h = self.args(a)?;
        self.line = line;
        self.site(Op::Ctor, s::init, c, h);
        Ok(Ct::Cls(c))
    }
}

// Every bare name used in a class body, to find what it captures.

fn names_in_class(d: &ClassDecl, out: &mut Vec<Sym>) {
    for c in &d.consts {
        c.args.iter().for_each(|e| names_in(e, out));
    }
    for i in &d.inits {
        match i {
            Init::Field { value, .. } => names_in(value, out),
            Init::Block { body, .. } => names_in_stmts(body, out),
        }
    }
    for m in &d.methods {
        if let Some(Ok(b)) = m.body.as_ref().map(|b| b.stmts()) {
            names_in_stmts(&b, out);
        }
    }
    d.inners.iter().for_each(|c| names_in_class(c, out));
}
fn names_in_stmts(b: &[Stmt], out: &mut Vec<Sym>) {
    b.iter().for_each(|x| names_in_stmt(x, out));
}
fn names_in_stmt(st: &Stmt, out: &mut Vec<Sym>) {
    match st {
        Stmt::Local(_, v) => v.iter().filter_map(|x| x.1.as_ref()).for_each(|e| names_in(e, out)),
        Stmt::Expr(e) | Stmt::Throw(e) | Stmt::Return(Some(e)) => names_in(e, out),
        Stmt::If(c, a, b) => {
            names_in(c, out);
            names_in_stmt(a, out);
            if let Some(b) = b {
                names_in_stmt(b, out);
            }
        }
        Stmt::For(i, c, s, b) => {
            names_in_stmts(i, out);
            c.iter().chain(s).for_each(|e| names_in(e, out));
            names_in_stmt(b, out);
        }
        Stmt::Each(_, _, e, b) | Stmt::While(e, b) | Stmt::Do(b, e) => {
            names_in(e, out);
            names_in_stmt(b, out);
        }
        Stmt::Block(b) => names_in_stmts(b, out),
        Stmt::Switch(e, arms) => {
            names_in(e, out);
            for (l, b) in arms {
                l.iter().flatten().for_each(|e| names_in(e, out));
                names_in_stmts(b, out);
            }
        }
        Stmt::Try { res, body, catches, fin } => {
            names_in_stmts(res, out);
            names_in_stmts(body, out);
            catches.iter().for_each(|c| names_in_stmts(&c.2, out));
            fin.iter().for_each(|b| names_in_stmts(b, out));
        }
        Stmt::Label(_, b) => names_in_stmt(b, out),
        Stmt::Class(d) => names_in_class(d, out),
        Stmt::Return(None) | Stmt::Break(_) | Stmt::Continue(_) | Stmt::Empty => {}
    }
}
fn names_in(e: &Expr, out: &mut Vec<Sym>) {
    match &e.k {
        E::Name(n) => out.push(*n),
        E::Field(o, _) | E::Un(_, o) | E::IncDec(_, _, o) | E::Cast(_, o) | E::InstanceOf(o, _) | E::MethodRef(o, _) => names_in(o, out),
        E::Call(t, _, a) => {
            t.iter().for_each(|t| names_in(t, out));
            a.iter().for_each(|x| names_in(x, out));
        }
        E::New(o, _, a, b) => {
            o.iter().for_each(|t| names_in(t, out));
            a.iter().for_each(|x| names_in(x, out));
            b.iter().for_each(|b| names_in_class(b, out));
        }
        E::NewArray(_, a) | E::ArrayLit(_, a) => a.iter().for_each(|x| names_in(x, out)),
        E::Index(a, b) | E::Bin(_, a, b) | E::Assign(_, a, b) => {
            names_in(a, out);
            names_in(b, out);
        }
        E::Cond(a, b, c) => [a, b, c].iter().for_each(|x| names_in(x, out)),
        E::Lambda(_, b) => match &**b {
            LambdaBody::Expr(e) => names_in(e, out),
            LambdaBody::Block(b) => names_in_stmts(b, out),
        },
        _ => {}
    }
}

impl std::fmt::Debug for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.name)
    }
}


#[cfg(test)]
mod tests {
    use super::super::run::Vm;
    use super::*;

    /// What each of these methods of a class gives, as text.
    fn gives(class: &str, body: &str, methods: &[&str]) -> Vec<String> {
        let dir = std::env::temp_dir().join(format!("java-{class}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("t")).unwrap();
        std::fs::write(dir.join(format!("t/{class}.java")), format!("package t;\nimport java.util.*;\npublic class {class} {{\n{body}\n}}\n")).unwrap();
        let mut vm = Vm::new(Program::new(&[dir.clone()]));
        let c = vm.prog.find_str(&format!("t.{class}")).unwrap();
        let out = methods.iter().map(|m| match vm.call_static(c, intern(m), &[]) {
            Ok(V::Str(s)) => s.to_string(),
            _ => format!("{m} gives no text"),
        });
        let out = out.collect();
        std::fs::remove_dir_all(&dir).unwrap();
        out
    }

    #[test]
    fn a_list_takes_out_an_integer_itself_and_an_int_by_its_place() {
        let body = "
            static Integer kept = 3;
            static List<Integer> list() { return new ArrayList<>(Arrays.asList(3, 1, 0, 2)); }
            static Integer three() { return 3; }
            static String given(Integer n) { List<Integer> l = list(); l.remove(n); return l.toString(); }
            static String field() { List<Integer> l = list(); l.remove(kept); return l.toString(); }
            static String variable() { List<Integer> l = list(); Integer n = 3; l.remove(n); return l.toString(); }
            static String parameter() { return given(3); }
            static String method() { List<Integer> l = list(); l.remove(three()); return l.toString(); }
            static String each() { List<Integer> l = list(); for (Integer n : Arrays.asList(3)) { l.remove(n); } return l.toString(); }
            static String cast() { List<Integer> l = list(); int i = 3; l.remove((Integer) i); return l.toString(); }
            static String valueOf() { List<Integer> l = list(); l.remove(Integer.valueOf(3)); return l.toString(); }
            static String either() { List<Integer> l = list(); Integer n = 3; l.remove(l.isEmpty() ? kept : n); return l.toString(); }
            static String place() { List<Integer> l = list(); int i = 3; l.remove(i); return l.toString(); }
            static String sum() { List<Integer> l = list(); Integer n = 2; l.remove(n + 1); return l.toString(); }
            static String minus() { List<Integer> l = list(); Integer n = -3; l.remove(-n); return l.toString(); }
            static String mixed() { List<Integer> l = list(); Integer n = 3; l.remove(l.isEmpty() ? 0 : n); return l.toString(); }
            static String set() { Set<Integer> s = new LinkedHashSet<>(list()); Integer n = 3; s.remove(n); return s.toString(); }
            static class Own { String remove(Integer n) { return \"own \" + n; } }
            static String own() { Integer n = 3; return new Own().remove(n); }";
        let itself = ["field", "variable", "parameter", "method", "each", "cast", "valueOf", "either", "set"];
        assert_eq!(gives("Itself", body, &itself).iter().zip(itself).filter(|g| g.0 != "[1, 0, 2]").collect::<Vec<_>>(), []);
        let place = ["place", "sum", "minus", "mixed"];
        assert_eq!(gives("Places", body, &place).iter().zip(place).filter(|g| g.0 != "[3, 1, 0]").collect::<Vec<_>>(), []);
        assert_eq!(gives("Owns", body, &["own"]), ["own 3"]);
    }

    #[test]
    fn an_unknown_exception_is_not_caught() {
        let body = "
            static String first() {
                try {
                    try { throw new IllegalStateException(\"x\"); } catch (NobodyKnowsThis e) { return \"unknown\"; }
                } catch (IllegalStateException e) { return \"its own\"; }
            }";
        assert_eq!(gives("Catches", body, &["first"]), ["its own"]);
    }

    #[test]
    fn a_constant_can_be_named_through_a_value() {
        let body = "
            enum Kind { One, Two { public String toString() { return \"second\"; } }; static final String ALL = \"all\"; }
            static String one() { Kind k = Kind.One; return k.Two + \" \" + k.One + \" \" + k.ALL; }
            static String two() { Kind k = Kind.Two; return k.Two + \" \" + k.One + \" \" + k.ALL; }";
        assert_eq!(gives("Named", body, &["one", "two"]), ["second One all", "second One all"]);
    }

    #[test]
    fn a_text_is_taken_apart() {
        let body = "
            static String all(StringTokenizer t) { String s = \"\"; while (t.hasMoreTokens()) { s += \"[\" + t.nextToken() + \"]\"; } return s; }
            static String parts() { return all(new StringTokenizer(\";a;;b c;\", \";\")); }
            static String words() { return all(new StringTokenizer(\" a\\tb;c \")); }
            static String none() { try { return new StringTokenizer(\"\", \";\").nextToken(); } catch (NoSuchElementException e) { return \"none\"; } }";
        assert_eq!(gives("Apart", body, &["parts", "words", "none"]), ["[a][b c]", "[a][b;c]", "none"]);
    }
}
