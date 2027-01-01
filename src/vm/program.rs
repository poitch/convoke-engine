//! Classes, found by name in the XMage sources and linked when first needed. Shared by every game.
use super::compile::Code;
use super::jdk;
use super::run::{Exc, Vm};
use super::value::{Cls, Fields, V};
use crate::disk;
use crate::java::ast::*;
use crate::java::parse::parse;
use crate::java::sym::{intern, s, Sym};
use crate::own::lib::Lib;
use crate::own::Definitions;
use rustc_hash::{FxHashMap, FxHashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

/// A static type as far as it is known. Used to pick between overloads.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Ct {
    /// Unknown, `Object`, or a type variable.
    Any,
    Null,
    Bool,
    Int,
    /// An `Integer`. Its values are those of an `int`, and it only matters to what `List.remove` takes out.
    Integer,
    Long,
    Dbl,
    Char,
    Arr,
    /// A lambda taking so many arguments; 255 for a method reference.
    Fun(u8),
    Cls(Cls),
}
impl Ct {
    /// What it is to everything else.
    pub fn plain(self) -> Ct {
        if self == Ct::Integer { Ct::Int } else { self }
    }
}

/// What an instance carries besides its fields.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BaseKind {
    None,
    List,
    Map,
    SortedMap,
    Set,
    SortedSet,
    Sb,
}

pub type Native = fn(&mut Vm, &V, &[V]) -> Result<V, Exc>;

/// Aligned so that a call site can pack its address beside a class number.
#[repr(align(16))]
pub struct Method {
    pub cls: Cls,
    pub name: Sym,
    pub decl: Option<(Arc<ClassDecl>, usize)>,
    pub native: Option<Native>,
    pub params: Vec<Ct>,
    pub varargs: bool,
    /// The parameters that are one of the class's type variables, as bits.
    pub open: u32,
    /// What each trailing argument must be, for a varargs method.
    pub elem: Ct,
    pub ret: Ct,
    pub is_static: bool,
    pub is_abstract: bool,
    /// Has a `long` or `double` parameter an `int` argument must be widened to.
    pub widen: bool,
    /// Stands in for Java that is still there, only to be quicker.
    pub fast: bool,
    /// Called on an object, with its arguments as they are and Java to run.
    pub plain: bool,
    pub code: OnceLock<&'static Code>,
}

pub struct FileCtx {
    pub package: Sym,
    pub imports: FxHashMap<Sym, Sym>,
    pub stars: Vec<Sym>,
    pub statics: Vec<(Sym, Sym)>,
    pub path: String,
}

pub struct Class {
    pub id: Cls,
    pub name: Sym,
    pub full: Sym,
    pub decl: Option<Arc<ClassDecl>>,
    pub kind: Kind,
    pub file: Arc<FileCtx>,
    pub outer: Option<Cls>,
    /// Instances know the object they were made inside.
    pub has_outer: bool,
    pub sup: Option<Cls>,
    pub ifaces: Vec<Cls>,
    /// Every ancestor and how far up it is.
    pub anc: FxHashMap<Cls, u8>,
    pub fields: Vec<(Sym, Ct)>,
    pub slot: FxHashMap<Sym, u16>,
    pub defaults: Fields,
    /// Enum constants come first, then static fields.
    pub consts: Vec<Sym>,
    pub statics: FxHashMap<Sym, (u16, Ct)>,
    pub static_defaults: Vec<V>,
    /// Where a game keeps what is static here. Zero for the many classes with nothing to set up.
    pub place: u32,
    pub inners: FxHashMap<Sym, Cls>,
    pub vt: FxHashMap<Sym, Box<[&'static Method]>>,
    pub ctors: Vec<&'static Method>,
    /// Locals an anonymous or local class uses from around it, kept as fields `val$x`.
    pub caps: Vec<(Sym, Ct)>,
    pub base: BaseKind,
    /// Compares by content rather than identity.
    pub by_value: bool,
    pub tparams: Vec<Sym>,
    /// How many arguments the one abstract method of a functional interface takes.
    pub functional: Option<u8>,
    pub clinit: OnceLock<&'static Code>,
    pub init: OnceLock<&'static Code>,
    /// What to run where it declares no constructor, by how many arguments there are.
    pub plain: OnceLock<Box<[OnceLock<&'static Code>; MOST_ARGS + 1]>>,
}
/// More than anything of XMage's that has no constructor of its own passes on.
pub const MOST_ARGS: usize = 15;

#[derive(Clone)]
struct Pending {
    decl: Arc<ClassDecl>,
    file: Arc<FileCtx>,
    outer: Option<Cls>,
    has_outer: bool,
    caps: Vec<(Sym, Ct)>,
    full: Sym,
}

pub struct Program {
    classes: Box<[OnceLock<&'static Class>]>,
    names: RwLock<(FxHashMap<Sym, Cls>, Vec<Sym>)>,
    /// Those of them that were asked for and are linked, to find without a lock.
    found: Found,
    /// The same names by class, to read without a lock. A number and one.
    called: Box<[AtomicU32]>,
    pending: Mutex<FxHashMap<Cls, Pending>>,
    files: FxHashMap<Sym, PathBuf>,
    /// Cards that are played from our definitions, and what it takes to read those.
    own: Definitions,
    lib: OnceLock<Lib>,
    packages: FxHashSet<Sym>,
    read: Mutex<FxHashSet<PathBuf>>,
    /// The files of a package that classes with another name are in, by name. Only of those that were
    /// asked for such a class.
    strays: Mutex<FxHashMap<Sym, FxHashMap<Box<str>, Sym>>>,
    pub natives: FxHashMap<(Sym, Sym), Native>,
    pub data: super::host::Data,

    lock: Mutex<()>,
    player: OnceLock<Cls>,
    /// Problems found while linking or compiling, for whoever makes a list of them. Without one they
    /// are said as they are found.
    notes: OnceLock<Mutex<Vec<String>>>,
    /// The next `Class::place`.
    pub places: AtomicU32,
}

thread_local!(static HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

const MAX_CLASSES: usize = 1 << 18;

/// Classes by name, for every game on every core to ask at once. Taking a lock only to read is a word
/// that all of them write. A place holds a name's number and one, and below that its class's; each name
/// is in the first that was free from where it belongs. Nothing in here changes or goes.
struct Found(Box<[AtomicU64]>, AtomicUsize);
impl Default for Found {
    fn default() -> Found {
        Found((0..Found::SIZE).map(|_| AtomicU64::new(0)).collect(), AtomicUsize::new(0))
    }
}
impl Found {
    const SIZE: usize = 1 << 16;
    fn places(&self, n: Sym) -> impl Iterator<Item = &AtomicU64> {
        let at = (n.0.wrapping_mul(0x9E37_79B1) >> 16) as usize;
        (at..at + Found::SIZE).map(|i| &self.0[i % Found::SIZE])
    }
    fn get(&self, n: Sym) -> Option<Cls> {
        self.places(n).map(|p| p.load(Ordering::Acquire)).take_while(|x| *x != 0).find(|x| (x >> 32) as u32 == n.0 + 1).map(|x| x as Cls)
    }
    /// Any it has no room for have to be looked up as before.
    fn add(&self, n: Sym, c: Cls) {
        if self.1.load(Ordering::Relaxed) < Found::SIZE / 2 {
            self.1.fetch_add(1, Ordering::Relaxed);
            let x = ((n.0 as u64 + 1) << 32) | c as u64;
            self.places(n).find(|p| p.compare_exchange(0, x, Ordering::AcqRel, Ordering::Acquire).map_or_else(|was| was == x, |_| true));
        }
    }
}

impl Program {
    /// Each root is a directory laid out by package, as in `src/main/java`.
    pub fn new(roots: &[PathBuf]) -> Arc<Program> {
        Program::with(roots, crate::own::definitions())
    }
    /// The same with these definitions of cards, whose classes are then not read from XMage's.
    pub fn with(roots: &[PathBuf], own: Definitions) -> Arc<Program> {
        let mut files = FxHashMap::default();
        let mut packages = FxHashSet::default();
        for r in roots {
            index(r, r, &mut files, &mut packages);
        }
        for class in super::ours::classes() {
            files.insert(intern(class), PathBuf::from(class));
            packages.insert(intern(class.rsplit_once('.').unwrap().0));
        }
        for class in own.keys() {
            files.insert(*class, PathBuf::from(class.str()));
            packages.insert(intern(class.str().rsplit_once('.').unwrap().0));
        }
        let mut p = Program {
            own,
            lib: OnceLock::new(),
            classes: (0..MAX_CLASSES).map(|_| OnceLock::new()).collect(),
            names: Default::default(),
            found: Found::default(),
            called: (0..MAX_CLASSES).map(|_| AtomicU32::new(0)).collect(),
            pending: Default::default(),
            places: AtomicU32::new(1),
            files,
            packages,
            read: Default::default(),
            strays: Default::default(),
            natives: super::host::natives(),
            data: super::host::Data::new(roots),

            lock: Mutex::new(()),
            player: OnceLock::new(),
            notes: Default::default(),
        };
        jdk::register(&mut p);
        Arc::new(p)
    }

    /// Reads what every game needs, while there is nothing else to do.
    pub fn warm(&self) {
        self.data.facts();
        if !self.own.is_empty() {
            crate::own::words::table();
            self.lib();
        }
    }
    fn lib(&self) -> &Lib {
        self.lib.get_or_init(|| Lib::new(self))
    }

    /// Runs `f` as the only thread linking or compiling. Calls may nest.
    pub fn locked<T>(&self, f: impl FnOnce() -> T) -> T {
        if HELD.get() {
            return f();
        }
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        HELD.set(true);
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                HELD.set(false);
            }
        }
        let _r = Reset;
        f()
    }

    /// Compiles everything under a package that has not been yet, and what it declares on the way.
    /// Returns how many methods there were.
    pub fn compile_all(self: &Arc<Program>, wanted: impl Fn(&str) -> bool) -> usize {
        let files: Vec<Sym> = self.files.keys().copied().filter(|f| wanted(f.str())).collect();
        for f in files {
            self.find(f);
        }
        let mut n = 0;
        let mut i = 0;
        while i < self.names.read().unwrap().1.len() {
            let full = self.name(i as Cls);
            if wanted(full.str()) && self.known(full).is_some() {
                let k = self.class(i as Cls);
                if k.decl.is_some() {
                    self.locked(|| {
                        for m in k.vt.values().flat_map(|v| v.iter()).chain(k.ctors.iter()).filter(|m| m.cls == k.id && m.decl.is_some() && m.native.is_none() && !m.is_abstract) {
                            m.code.get_or_init(|| super::compile::method(self, m));
                            n += 1;
                        }
                        k.clinit.get_or_init(|| super::compile::class_init(self, k));
                        k.init.get_or_init(|| super::compile::instance_init(self, k));
                    });
                }
            }
            i += 1;
        }
        n
    }

    pub fn note(&self, s: String) {
        match self.notes.get() {
            Some(n) => n.lock().unwrap().push(s),
            None => eprintln!("[engine] {s}"),
        }
    }
    /// Makes a list of the problems found from here on, for `noted`.
    pub fn take_notes(&self) {
        self.notes.get_or_init(Default::default);
    }
    pub fn noted(&self) -> Vec<String> {
        self.notes.get().map(|n| n.lock().unwrap().clone()).unwrap_or_default()
    }

    /// The number a class name goes by, linked or not.
    pub fn id(&self, full: Sym) -> Cls {
        if let Some(&c) = self.names.read().unwrap().0.get(&full) {
            return c;
        }
        let mut n = self.names.write().unwrap();
        if let Some(&c) = n.0.get(&full) {
            return c;
        }
        let c = n.1.len() as Cls;
        assert!((c as usize) < MAX_CLASSES, "too many classes");
        self.called[c as usize].store(full.0 + 1, Ordering::Release);
        n.1.push(full);
        n.0.insert(full, c);
        c
    }
    /// A second name for a class.
    pub fn alias(&self, n: Sym, c: Cls) {
        self.names.write().unwrap().0.insert(n, c);
    }
    pub fn name(&self, c: Cls) -> Sym {
        Sym(self.called[c as usize].load(Ordering::Acquire) - 1)
    }
    pub fn put(&self, c: Class) {
        let id = c.id as usize;
        let _ = self.classes[id].set(Box::leak(Box::new(c)));
    }

    #[inline]
    /// The class of a file with this full name, without reading it yet. The set lists name every card
    /// there is, and a game wants a few hundred of them.
    pub fn named(&self, full: Sym) -> Option<Cls> {
        self.files.contains_key(&full).then(|| self.id(full))
    }
    pub fn class(&self, c: Cls) -> &'static Class {
        match self.classes[c as usize].get() {
            Some(x) => x,
            None => self.link(c),
        }
    }
    pub fn known(&self, full: Sym) -> Option<Cls> {
        if let Some(c) = self.found.get(full) {
            return Some(c);
        }
        let c = self.names.read().unwrap().0.get(&full).copied()?;
        if self.classes[c as usize].get().is_some() {
            self.found.add(full, c);
            return Some(c);
        }
        self.pending.lock().unwrap().contains_key(&c).then_some(c)
    }

    /// The class with this full name, reading its file if there is one.
    pub fn find(&self, full: Sym) -> Option<Cls> {
        if let Some(c) = self.known(full) {
            return Some(c);
        }
        let path = self.files.get(&full)?;
        // Asked again before letting go: a class being linked is briefly in neither place.
        self.locked(|| {
            self.read_file(path);
            self.known(full)
        })
    }
    pub fn find_str(&self, full: &str) -> Option<Cls> {
        self.find(intern(full))
    }
    /// A second class of some other file in the package, which nothing but its text gives away.
    pub fn stray(&self, package: Sym, n: Sym) -> Option<Cls> {
        self.locked(|| {
            let known = self.strays.lock().unwrap().contains_key(&package);
            if !known {
                let all = self.seconds(package);
                self.strays.lock().unwrap().insert(package, all);
            }
            let file = *self.strays.lock().unwrap()[&package].get(n.str())?;
            self.read_file(&self.files[&file]);
            self.known(intern(&format!("{package}.{n}")))
        })
    }
    /// Which file of a package each such class is in: the first, if there are several.
    fn seconds(&self, package: Sym) -> FxHashMap<Box<str>, Sym> {
        // A definition has no class that another file could speak of.
        let mut near: Vec<_> = self.files.iter().filter(|(f, _)| !self.own.contains_key(f)).filter(|(f, _)| f.str().rsplit_once('.').is_some_and(|(p, _)| p == package.str())).collect();
        near.sort_by_key(|(_, p)| *p);
        let mut all = FxHashMap::default();
        for (f, path) in near {
            for (name, _) in self.text(path).unwrap_or_default().split("\nclass ").skip(1).filter_map(|t| t.split_once(' ')) {
                all.entry(name.into()).or_insert(*f);
            }
        }
        all
    }
    pub fn source(&self, class: &str) -> Option<&PathBuf> {
        self.files.get(&intern(class))
    }
    pub fn source_files(&self) -> impl Iterator<Item = (&Sym, &PathBuf)> {
        self.files.iter()
    }

    pub fn read_files(&self) -> Vec<PathBuf> {
        self.read.lock().unwrap().iter().cloned().collect()
    }
    /// How much of the source is loaded: files read, classes in them, those linked, and their methods.
    pub fn loaded(&self) -> [usize; 5] {
        let linked: Vec<&Class> = self.classes.iter().filter_map(|c| c.get().copied()).collect();
        let methods = |c: &&Class| c.vt.values().flat_map(|m| m.iter()).filter(|m| m.cls == c.id).count();
        let run = |c: &&Class| c.vt.values().flat_map(|m| m.iter()).filter(|m| m.cls == c.id && m.code.get().is_some()).count();
        [self.read.lock().unwrap().len(), self.names.read().unwrap().1.len(), linked.len(), linked.iter().map(methods).sum(), linked.iter().map(run).sum()]
    }

    /// The Java of a class: ours if we have it, and else what is in the file.
    fn text(&self, path: &Path) -> Result<String, String> {
        let name = path.to_str().unwrap_or_default();
        if let Some(java) = super::ours::java(name) {
            return Ok(java.into());
        }
        // What has a definition goes by its class. The path of a file need not be kept as a name.
        if let Some(def) = Some(name).filter(|n| !n.contains('/')).and_then(|n| self.own.get(&intern(n))) {
            return crate::own::java(self.lib(), name, def);
        }
        Ok(disk::there(path))
    }

    fn read_file(&self, path: &Path) {
        if self.read.lock().unwrap().contains(path) {
            return;
        }
        let src = self.text(path);
        self.read.lock().unwrap().insert(path.to_path_buf());
        let stem = path.file_stem().map_or(String::new(), |s| format!(".{}", s.to_string_lossy()));
        let class = super::ours::PATCHES.iter().map(|p| p.class).find(|c| c.ends_with(&stem) && path.ends_with(format!("{}.java", c.replace('.', "/"))));
        let src = match class {
            Some(c) => src.map(|src| {
                let (src, lost) = super::ours::patched(c, src);
                lost.into_iter().for_each(|l| self.note(l));
                src
            }),
            None => src,
        };
        let f = match src.and_then(|src| parse(&src).map_err(|e| e.to_string())) {
            Ok(f) => f,
            Err(e) => return self.note(format!("{}: {e}", path.display())),
        };
        // What is ours has the name of its class for a path.
        let name = path.file_name().unwrap().to_string_lossy();
        let name = if name.ends_with(".java") { name.into_owned() } else { format!("{}.java", name.rsplit('.').next().unwrap()) };
        let ctx = Arc::new(FileCtx {
            package: f.package,
            imports: f.imports.into_iter().collect(),
            stars: f.stars,
            statics: f.statics,
            path: name,
        });
        for c in f.classes {
            let full = intern(&format!("{}.{}", f.package, c.name));
            if self.known(full).is_none() {
                self.declare(c, ctx.clone(), None, false, vec![], full);
            }
        }
    }

    /// Makes a class (and the ones inside it) known without linking it.
    pub fn declare(&self, decl: Arc<ClassDecl>, file: Arc<FileCtx>, outer: Option<Cls>, has_outer: bool, caps: Vec<(Sym, Ct)>, full: Sym) -> Cls {
        let id = self.id(full);
        for i in &decl.inners {
            let f = intern(&format!("{full}.{}", i.name));
            let inner_static = i.mods & m::STATIC != 0 || decl.kind == Kind::Interface;
            self.declare(i.clone(), file.clone(), Some(id), !inner_static, vec![], f);
        }
        self.pending.lock().unwrap().insert(id, Pending { decl, file, outer, has_outer, caps, full });
        id
    }

    fn link(&self, c: Cls) -> &'static Class {
        self.locked(|| {
            if let Some(x) = self.classes[c as usize].get() {
                return *x;
            }
            let mut p = self.pending.lock().unwrap().remove(&c);
            if p.is_none() {
                self.files.get(&self.name(c)).into_iter().for_each(|f| self.read_file(f));
                p = self.pending.lock().unwrap().remove(&c);
            }
            let Some(p) = p else { panic!("class {} is not known", self.name(c)) };
            /// Has the class there to be linked again if a file that it needs cannot be read now.
            struct Back<'a>(&'a Program, Cls, Option<Pending>);
            impl Drop for Back<'_> {
                fn drop(&mut self) {
                    self.2.take().into_iter().for_each(|p| drop(self.0.pending.lock().unwrap().insert(self.1, p)));
                }
            }
            let mut back = Back(self, c, Some(p.clone()));
            let cls = self.build(c, p);
            back.2 = None;
            self.put(cls);
            self.classes[c as usize].get().unwrap()
        })
    }

    fn build(&self, id: Cls, p: Pending) -> Class {
        let d = p.decl.clone();
        let object = self.id(intern("Object"));
        let scope = Scope { file: &p.file, outer: p.outer, own: Some((id, &d)) };
        let get = |t: &Ty| match self.resolve(&scope, t.name) {
            Some(c) => Some(c),
            None => {
                self.note(format!("{}: unknown type {}", p.full, t.name));
                None
            }
        };
        let mut sup = None;
        let mut ifaces: Vec<Cls> = d.imps.iter().filter_map(get).collect();
        if let Some(c) = d.ext.as_ref().and_then(get) {
            // An anonymous class names either a class or an interface.
            if self.class(c).kind == Kind::Interface {
                ifaces.push(c);
            } else {
                sup = Some(c);
            }
        }
        if d.kind != Kind::Interface && sup.is_none() {
            sup = Some(object);
        }
        if d.kind == Kind::Enum {
            ifaces.push(self.id(intern("Enum")));
        }
        let mut anc = FxHashMap::default();
        anc.insert(id, 0u8);
        anc.insert(object, 40);
        for &a in sup.iter().chain(&ifaces) {
            for (&k, &n) in &self.class(a).anc {
                let e = anc.entry(k).or_insert(99);
                *e = (*e).min(if k == object { 40 } else { n + 1 });
            }
        }
        let parent = sup.map(|s| self.class(s));
        let mut fields = parent.map(|s| s.fields.clone()).unwrap_or_default();
        let mut slot = parent.map(|s| s.slot.clone()).unwrap_or_default();
        let mut defaults: Vec<V> = parent.map(|s| s.defaults.to_vec()).unwrap_or_default();
        let mut add = |n: Sym, t: Ct, v: V| {
            slot.insert(n, fields.len() as u16);
            fields.push((n, t));
            defaults.push(v);
        };
        if p.has_outer {
            add(s::outer, p.outer.map_or(Ct::Any, Ct::Cls), V::Null);
        }
        for (n, t) in &p.caps {
            add(intern(&format!("val${n}")), *t, V::Null);
        }
        let consts: Vec<Sym> = d.consts.iter().map(|c| c.name).collect();
        let mut statics = FxHashMap::default();
        let mut static_defaults = vec![V::Null; consts.len()];
        for f in &d.fields {
            let t = self.ct(&scope, &f.ty, &[]);
            let v = if primitive(&f.ty) { zero(t) } else { V::Null };
            if f.mods & m::STATIC != 0 {
                statics.insert(f.name, (static_defaults.len() as u16, t));
                static_defaults.push(v);
            } else {
                add(f.name, t, v);
            }
        }
        let mut own: Vec<&'static Method> = vec![];
        let mut ctors = vec![];
        for (i, mt) in d.methods.iter().enumerate() {
            let params: Vec<Ct> = mt.params.iter().map(|(_, t)| self.ct(&scope, t, &mt.tparams).plain()).collect();
            let native = self.natives.get(&(p.full, mt.name)).copied();
            let widen = params.iter().any(|p| matches!(p, Ct::Long | Ct::Dbl));
            let x: &'static Method = Box::leak(Box::new(Method {
                cls: id,
                name: mt.name,
                decl: Some((d.clone(), i)),
                native,
                widen,
                fast: super::fast::NATIVES.iter().any(|f| f.0 == p.full.str() && f.1 == mt.name.str()),
                plain: native.is_none() && !widen && !mt.varargs && mt.mods & m::STATIC == 0 && mt.body.is_some(),
                varargs: mt.varargs,
                open: mt.params.iter().enumerate().filter(|(_, (_, t))| t.dims == 0 && d.tparams.contains(&t.name)).map(|(i, _)| 1 << i).sum(),
                elem: match mt.params.last() {
                    Some((_, t)) if t.dims == 1 => self.ct(&scope, &Ty { dims: 0, ..t.clone() }, &mt.tparams).plain(),
                    _ => Ct::Any,
                },
                ret: self.ct(&scope, &mt.ret, &mt.tparams),
                is_static: mt.mods & m::STATIC != 0,
                is_abstract: mt.body.is_none() && native.is_none(),
                params,
                code: OnceLock::new(),
            }));
            if mt.name == s::init {
                ctors.push(x);
            } else {
                own.push(x);
            }
        }
        // Nearest first; a method that a nearer one overrides is dropped.
        let mut vt: FxHashMap<Sym, Vec<&'static Method>> = FxHashMap::default();
        for x in own {
            vt.entry(x.name).or_default().push(x);
        }
        for a in sup.iter().chain(&ifaces) {
            for (n, ms) in &self.class(*a).vt {
                let e = vt.entry(*n).or_default();
                for x in ms.iter() {
                    let hidden = e.iter().any(|y| {
                        std::ptr::eq(*x, *y)
                            || (y.params.len() == x.params.len()
                                && (y.params == x.params || (x.is_abstract && !y.is_abstract))
                                && (!y.is_abstract || x.is_abstract))
                    });
                    if !hidden {
                        if !x.is_abstract {
                            e.retain(|y| !(y.is_abstract && y.params.len() == x.params.len() && y.params == x.params));
                        }
                        e.push(x);
                    }
                }
            }
        }
        let mut left = vt.iter().filter(|(n, _)| !matches!(**n, s::equals | s::hashCode | s::toString)).flat_map(|(_, v)| v).filter(|m| m.is_abstract);
        let functional = match (left.next(), left.next()) {
            (Some(m), None) if d.kind == Kind::Interface => Some(m.params.len() as u8),
            (None, None) if d.kind == Kind::Interface => ifaces.iter().find_map(|i| self.class(*i).functional),
            _ => None,
        };
        let by_value = vt.get(&s::equals).is_some_and(|v| v.iter().any(|m| !m.is_abstract));
        let base = parent.map_or(BaseKind::None, |s| s.base);
        let inners = d.inners.iter().map(|i| (i.name, self.id(intern(&format!("{}.{}", p.full, i.name))))).collect();
        let still = static_defaults.is_empty() && parent.is_none_or(|s| s.place == 0) && !d.inits.iter().any(|i| matches!(i, Init::Block { is_static: true, .. }));
        Class {
            id,
            name: d.name,
            full: p.full,
            kind: d.kind,
            tparams: d.tparams.clone(),
            decl: Some(d),
            file: p.file,
            outer: p.outer,
            has_outer: p.has_outer,
            sup,
            ifaces,
            anc,
            fields,
            slot,
            defaults: defaults.into(),
            consts,
            statics,
            place: if still { 0 } else { self.places.fetch_add(1, Ordering::Relaxed) },
            static_defaults,
            inners,
            vt: vt.into_iter().map(|(k, v)| (k, v.into_boxed_slice())).collect(),
            ctors,
            caps: p.caps,
            base,
            by_value,
            functional,
            clinit: OnceLock::new(),
            init: OnceLock::new(),
            plain: OnceLock::new(),
        }
    }

    pub fn ct(&self, sc: &Scope, t: &Ty, tparams: &[Sym]) -> Ct {
        if t.dims > 0 {
            return Ct::Arr;
        }
        match t.name {
            s::int | s::short | s::byte => Ct::Int,
            s::long => Ct::Long,
            s::double | s::float => Ct::Dbl,
            s::boolean => Ct::Bool,
            s::char_ => Ct::Char,
            s::void => Ct::Any,
            n if tparams.contains(&n) || sc.is_tparam(self, n) => Ct::Any,
            n => match self.resolve(sc, n) {
                Some(c) => self.boxed(c),
                None => Ct::Any,
            },
        }
    }
    /// A `Long` and a `long` hold the same values here, so they are one type, and so are all of these but `Integer`.
    fn boxed(&self, c: Cls) -> Ct {
        match self.name(c).str() {
            "Object" => Ct::Any,
            "Integer" => Ct::Integer,
            "Boolean" => Ct::Bool,
            "Long" => Ct::Long,
            "Double" | "Float" => Ct::Dbl,
            "Character" => Ct::Char,
            _ => Ct::Cls(c),
        }
    }

    /// What a type name means where it is written.
    pub fn resolve(&self, sc: &Scope, n: Sym) -> Option<Cls> {
        let text = n.str();
        if let Some((head, rest)) = text.split_once('.') {
            if head.starts_with(|c: char| c.is_lowercase()) {
                // A full name, perhaps with inner classes at the end.
                if let Some(c) = self.find(n) {
                    return Some(c);
                }
                let (pre, last) = text.rsplit_once('.').unwrap();
                return match self.resolve(sc, intern(pre)) {
                    Some(c) => self.class(c).inners.get(&intern(last)).copied(),
                    None => self.known(intern(last)),
                };
            }
            if let Some(c) = self.known(n) {
                return Some(c);
            }
            let mut c = self.resolve(sc, intern(head))?;
            for part in rest.split('.') {
                c = self.inner(c, intern(part))?;
            }
            return Some(c);
        }
        if let Some((id, d)) = sc.own {
            if d.name == n {
                return Some(id);
            }
            if d.inners.iter().any(|i| i.name == n) {
                return Some(self.id(intern(&format!("{}.{n}", self.name(id)))));
            }
            // Types an ancestor declares are in scope too, except while naming the ancestors.
            if self.classes[id as usize].get().is_some() {
                if let Some(i) = self.inner(id, n) {
                    return Some(i);
                }
            } else if !d.ext.iter().chain(&d.imps).any(|x| x.name.str().split('.').next() == Some(text)) {
                for x in d.ext.iter().chain(&d.imps) {
                    if let Some(i) = self.resolve(sc, x.name).and_then(|c| self.inner(c, n)) {
                        return Some(i);
                    }
                }
            }
        }
        let mut o = sc.outer;
        while let Some(c) = o {
            // The enclosing class may still be linking, so ask for its declared classes by name.
            if let Some(k) = self.known(intern(&format!("{}.{n}", self.name(c)))) {
                return Some(k);
            }
            match self.classes[c as usize].get() {
                Some(k) => {
                    if let Some(i) = self.inner(c, n) {
                        return Some(i);
                    }
                    o = k.outer;
                }
                None => {
                    let g = self.pending.lock().unwrap();
                    let Some(p) = g.get(&c) else { break };
                    if p.decl.name == n {
                        return Some(c);
                    }
                    o = p.outer;
                }
            }
        }
        let f = sc.file;
        if let Some(&full) = f.imports.get(&n) {
            if let Some(c) = self.find(full) {
                return Some(c);
            }
            if let Some(c) = self.known(n) {
                return Some(c);
            }
            // `import a.B.Inner`
            let (pre, last) = full.str().rsplit_once('.')?;
            let c = self.find(intern(pre))?;
            return self.inner(c, intern(last));
        }
        if let Some(c) = self.find(intern(&format!("{}.{n}", f.package))) {
            return Some(c);
        }
        for st in &f.stars {
            if self.packages.contains(st) {
                if let Some(c) = self.find(intern(&format!("{st}.{n}"))) {
                    return Some(c);
                }
            } else if let Some(c) = self.find(*st).and_then(|c| self.inner(c, n)) {
                return Some(c);
            }
        }
        self.known(n)
    }
    /// A class declared inside `c` or an ancestor of it.
    pub fn inner(&self, c: Cls, n: Sym) -> Option<Cls> {
        let k = self.class(c);
        k.inners.get(&n).copied().or_else(|| k.sup.iter().chain(&k.ifaces).find_map(|a| self.inner(*a, n)))
    }

    pub fn player(&self) -> Cls {
        *self.player.get_or_init(|| self.id(intern("mage.players.Player")))
    }
    pub fn is_a(&self, c: Cls, of: Cls) -> bool {
        self.class(c).anc.contains_key(&of)
    }
}

/// Where a name is being read: its file and the classes around it.
pub struct Scope<'a> {
    pub file: &'a FileCtx,
    pub outer: Option<Cls>,
    pub own: Option<(Cls, &'a ClassDecl)>,
}
impl Scope<'_> {
    fn is_tparam(&self, p: &Program, n: Sym) -> bool {
        if self.own.is_some_and(|(_, d)| d.tparams.contains(&n)) {
            return true;
        }
        let mut o = self.outer;
        while let Some(c) = o {
            match p.classes[c as usize].get() {
                Some(k) => {
                    if k.tparams.contains(&n) {
                        return true;
                    }
                    o = k.outer;
                }
                None => return false,
            }
        }
        false
    }
}

/// `int`, and not `Integer`, which starts out as null.
pub fn primitive(t: &Ty) -> bool {
    t.dims == 0 && matches!(t.name, s::int | s::short | s::byte | s::long | s::double | s::float | s::boolean | s::char_)
}
pub fn zero(t: Ct) -> V {
    match t {
        Ct::Bool => V::Bool(false),
        Ct::Int => V::Int(0),
        Ct::Long => V::Long(0),
        Ct::Dbl => V::Dbl(0.0),
        Ct::Char => V::Char('\0'),
        _ => V::Null,
    }
}

fn index(root: &Path, d: &Path, files: &mut FxHashMap<Sym, PathBuf>, packages: &mut FxHashSet<Sym>) {
    let mut any = false;
    for p in disk::list(d) {
        if disk::is_dir(&p) {
            index(root, &p, files, packages);
        } else if p.extension().is_some_and(|x| x == "java") {
            let rel = p.strip_prefix(root).unwrap().with_extension("");
            files.insert(intern(&rel.to_string_lossy().replace('/', ".")), p);
            any = true;
        }
    }
    if any {
        let rel = d.strip_prefix(root).unwrap();
        packages.insert(intern(&rel.to_string_lossy().replace('/', ".")));
    }
}
