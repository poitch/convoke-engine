use super::sym::Sym;
use std::sync::Arc;

pub type Mods = u16;
pub mod m {
    pub const STATIC: u16 = 1;
    pub const ABSTRACT: u16 = 2;
    pub const DEFAULT: u16 = 4;
    pub const PRIVATE: u16 = 8;
    pub const FINAL: u16 = 16;
    pub const TRANSIENT: u16 = 32;
    pub const PUBLIC: u16 = 64;
    pub const PROTECTED: u16 = 128;
}

/// A type name with its generic arguments dropped. `name` may be dotted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ty {
    pub name: Sym,
    pub dims: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Class,
    Interface,
    Enum,
}

#[derive(Clone, Debug)]
pub struct ClassDecl {
    pub name: Sym,
    pub kind: Kind,
    pub mods: Mods,
    pub tparams: Vec<Sym>,
    pub ext: Option<Ty>,
    pub imps: Vec<Ty>,
    pub consts: Vec<EnumConst>,
    pub fields: Vec<Field>,
    /// Field initializers and blocks, in source order.
    pub inits: Vec<Init>,
    pub methods: Vec<Method>,
    pub inners: Vec<Arc<ClassDecl>>,
    /// The names of its annotations.
    pub marks: Vec<Sym>,
}

#[derive(Clone, Debug)]
pub struct EnumConst {
    pub name: Sym,
    pub args: Vec<Expr>,
    pub body: Option<Arc<ClassDecl>>,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: Sym,
    pub mods: Mods,
    pub ty: Ty,
}

#[derive(Clone, Debug)]
pub enum Init {
    Field { idx: usize, value: Expr },
    Block { is_static: bool, body: Vec<Stmt> },
}

/// A file's text, and where each of its lines begins.
pub struct Text {
    pub src: String,
    pub lines: Vec<u32>,
}

/// What a method does. It is kept as text and read each time it is wanted, which is once, to compile
/// it: a game runs a small part of the classes it loads, and the text takes far less room.
#[derive(Clone)]
pub struct Body {
    pub text: Arc<Text>,
    pub at: (u32, u32),
}
impl Body {
    pub fn stmts(&self) -> Result<Vec<Stmt>, String> {
        super::parse::body(&self.text, self.at)
    }
}
impl std::fmt::Debug for Body {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.stmts())
    }
}

#[derive(Clone, Debug)]
pub struct Method {
    /// `<init>` for constructors.
    pub name: Sym,
    pub mods: Mods,
    pub tparams: Vec<Sym>,
    pub params: Vec<(Sym, Ty)>,
    pub varargs: bool,
    pub ret: Ty,
    pub body: Option<Body>,
    /// Where in its file it begins and ends, with its annotations.
    pub at: (u32, u32),
    /// Its annotations; for `@Test(expected = X.class)`, with the `X`.
    pub marks: Vec<(Sym, Option<Sym>)>,
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Local(Ty, Vec<(Sym, Option<Expr>)>),
    Expr(Expr),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    For(Vec<Stmt>, Option<Expr>, Vec<Expr>, Box<Stmt>),
    Each(Ty, Sym, Expr, Box<Stmt>),
    While(Expr, Box<Stmt>),
    Do(Box<Stmt>, Expr),
    Return(Option<Expr>),
    Break(Option<Sym>),
    Continue(Option<Sym>),
    Throw(Expr),
    Block(Vec<Stmt>),
    /// Each arm: its labels (empty for `default`) and its statements.
    Switch(Expr, Vec<(Vec<Option<Expr>>, Vec<Stmt>)>),
    Try { res: Vec<Stmt>, body: Vec<Stmt>, catches: Vec<(Vec<Ty>, Sym, Vec<Stmt>)>, fin: Option<Vec<Stmt>> },
    Label(Sym, Box<Stmt>),
    Class(Arc<ClassDecl>),
    Empty,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub k: E,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub enum E {
    Null,
    Bool(bool),
    Int(i32),
    Long(i64),
    Dbl(f64),
    Char(char),
    Str(Arc<String>),
    Name(Sym),
    Field(Box<Expr>, Sym),
    /// `target` is absent for a bare call.
    Call(Option<Box<Expr>>, Sym, Vec<Expr>),
    /// `outer.new Inner()` keeps `outer`.
    New(Option<Box<Expr>>, Ty, Vec<Expr>, Option<Arc<ClassDecl>>),
    NewArray(Ty, Vec<Expr>),
    ArrayLit(Ty, Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
    /// `-`, `!`, `~`, `+`
    Un(&'static str, Box<Expr>),
    /// `++` or `--`; true when the new value is the result.
    IncDec(&'static str, bool, Box<Expr>),
    Bin(&'static str, Box<Expr>, Box<Expr>),
    /// `=`, `+=`, ...
    Assign(&'static str, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Cast(Ty, Box<Expr>),
    InstanceOf(Box<Expr>, Ty),
    Lambda(Vec<(Sym, Option<Ty>)>, Arc<LambdaBody>),
    MethodRef(Box<Expr>, Sym),
    /// `Foo[]::new` or a type used where an expression is expected.
    TypeRef(Ty),
    ClassLit(Ty),
    This,
    Super,
}

#[derive(Clone, Debug)]
pub enum LambdaBody {
    Expr(Expr),
    Block(Vec<Stmt>),
}

#[derive(Clone, Debug)]
pub struct File {
    pub package: Sym,
    /// Simple name and full name.
    pub imports: Vec<(Sym, Sym)>,
    pub stars: Vec<Sym>,
    /// `import static a.B.c` as (c, a.B); `c` is `*` for all.
    pub statics: Vec<(Sym, Sym)>,
    pub classes: Vec<Arc<ClassDecl>>,
}
