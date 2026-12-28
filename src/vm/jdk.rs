//! The part of the Java library XMage uses. Streams are evaluated at once; maps and sets keep the
//! order things were added, so a game replays the same way every time.
use super::program::{BaseKind, Class, Ct, FileCtx, Program};
use super::run::{same, uuid_named, uuid_parse, Exc, Vm, R};
use super::value::*;
use crate::java::ast::Kind;
use crate::java::sym::{intern, s, Sym};
use rustc_hash::FxHashMap;
use std::cmp::Ordering;
use std::sync::{Arc, OnceLock};

macro_rules! classes {
    ($($id:ident $name:literal $kind:ident $base:ident [$($up:ident)*];)*) => {
        /// Class numbers of library types, fixed.
        #[allow(non_upper_case_globals, dead_code)]
        pub mod c {
            #[allow(non_camel_case_types, clippy::upper_case_acronyms, clippy::enum_variant_names)]
            enum N { $($id),* }
            $(pub const $id: u32 = N::$id as u32;)*
        }
        const TABLE: &[(&str, Kind, BaseKind, &[u32])] = &[$(($name, Kind::$kind, BaseKind::$base, &[$(c::$up),*])),*];
    };
}

classes! {
    Object "Object" Class None [];
    Serializable "Serializable" Interface None [];
    Comparable "Comparable" Interface None [];
    Cloneable "Cloneable" Interface None [];
    CharSequence "CharSequence" Interface None [];
    AutoCloseable "AutoCloseable" Interface None [];
    Closeable "Closeable" Interface None [AutoCloseable];
    Number "Number" Class None [Serializable];
    Integer "Integer" Class None [Number Comparable];
    Long "Long" Class None [Number Comparable];
    Double "Double" Class None [Number Comparable];
    Float "Float" Class None [Number Comparable];
    Short "Short" Class None [Number Comparable];
    Byte "Byte" Class None [Number Comparable];
    Boolean "Boolean" Class None [Comparable Serializable];
    Character "Character" Class None [Comparable Serializable];
    String "String" Class None [CharSequence Comparable Serializable];
    UUID "UUID" Class None [Comparable Serializable];
    Class "Class" Class None [Serializable];
    Enum "Enum" Interface None [Comparable Serializable];
    Iterable "Iterable" Interface None [];
    Collection "Collection" Interface None [Iterable];
    List "List" Interface None [Collection];
    Set "Set" Interface None [Collection];
    SortedSet "SortedSet" Interface None [Set];
    Queue "Queue" Interface None [Collection];
    Deque "Deque" Interface None [Queue];
    Map "Map" Interface None [];
    SortedMap "SortedMap" Interface None [Map];
    AbstractMap "AbstractMap" Class Map [Map];
    AbstractList "AbstractList" Class List [List];
    AbstractCollection "AbstractCollection" Class List [Collection];
    ArrayList "ArrayList" Class List [AbstractList Serializable Cloneable];
    LinkedList "LinkedList" Class List [AbstractList Deque Serializable];
    ArrayDeque "ArrayDeque" Class List [Deque Serializable];
    PriorityQueue "PriorityQueue" Class List [Queue];
    CopyOnWriteArrayList "CopyOnWriteArrayList" Class List [List];
    ConcurrentLinkedQueue "ConcurrentLinkedQueue" Class List [Queue];
    Vector "Vector" Class List [List];
    Stack "Stack" Class List [Vector];
    HashSet "HashSet" Class Set [Set Serializable Cloneable];
    LinkedHashSet "LinkedHashSet" Class Set [HashSet];
    TreeSet "TreeSet" Class SortedSet [SortedSet];
    EnumSet "EnumSet" Class SortedSet [Set];
    HashMap "HashMap" Class Map [AbstractMap Serializable Cloneable];
    LinkedHashMap "LinkedHashMap" Class Map [HashMap];
    TreeMap "TreeMap" Class SortedMap [AbstractMap SortedMap];
    EnumMap "EnumMap" Class SortedMap [AbstractMap];
    ConcurrentHashMap "ConcurrentHashMap" Class Map [AbstractMap];
    WeakHashMap "WeakHashMap" Class Map [AbstractMap];
    IdentityHashMap "IdentityHashMap" Class Map [AbstractMap];
    ImmutableMap "ImmutableMap" Class Map [AbstractMap];
    Entry "Map.Entry" Interface None [];
    SimpleEntry "AbstractMap.SimpleEntry" Class None [Entry];
    SimpleImmutableEntry "AbstractMap.SimpleImmutableEntry" Class None [Entry];
    Optional "Optional" Class None [];
    OptionalInt "OptionalInt" Class None [];
    BaseStream "BaseStream" Interface None [];
    Stream "Stream" Class List [BaseStream];
    IntStream "IntStream" Class List [BaseStream];
    Iterator "Iterator" Interface None [];
    ListIterator "ListIterator" Interface None [Iterator];
    Array "Array" Class List [Serializable Cloneable];
    Arrays "Arrays" Class None [];
    Collections "Collections" Class None [];
    Collectors "Collectors" Class None [];
    Objects "Objects" Class None [];
    Math "Math" Class None [];
    System "System" Class None [];
    Thread "Thread" Class None [];
    ThreadLocal "ThreadLocal" Class None [];
    ThreadLocalRandom "ThreadLocalRandom" Class None [];
    Random "Random" Class None [];
    StringBuilder "StringBuilder" Class Sb [CharSequence Serializable];
    StringBuffer "StringBuffer" Class Sb [CharSequence Serializable];
    StringJoiner "StringJoiner" Class List [];
    AtomicInteger "AtomicInteger" Class None [Number];
    AtomicLong "AtomicLong" Class None [Number];
    AtomicBoolean "AtomicBoolean" Class None [];
    AtomicReference "AtomicReference" Class None [];
    ReentrantLock "ReentrantLock" Class None [];
    Locale "Locale" Class None [];
    Date "Date" Class None [Comparable];
    SimpleDateFormat "SimpleDateFormat" Class None [];
    Pattern "Pattern" Class None [];
    Matcher "Matcher" Class None [];
    Logger "Logger" Class None [];
    LogManager "LogManager" Class None [];
    // `java.awt.Color`, kept as a plain 0xRRGGBB number.
    Color "Color" Class None [];
    Iterables "Iterables" Class None [];
    Sets "Sets" Class None [];
    URLEncoder "URLEncoder" Class None [];
    URLDecoder "URLDecoder" Class None [];
    EventObject "EventObject" Class None [Serializable];
    Throwable "Throwable" Class None [Serializable];
    Exception "Exception" Class None [Throwable];
    Error "Error" Class None [Throwable];
    AssertionError "AssertionError" Class None [Error];
    RuntimeException "RuntimeException" Class None [Exception];
    IllegalArgumentException "IllegalArgumentException" Class None [RuntimeException];
    NumberFormatException "NumberFormatException" Class None [IllegalArgumentException];
    IllegalStateException "IllegalStateException" Class None [RuntimeException];
    UnsupportedOperationException "UnsupportedOperationException" Class None [RuntimeException];
    NullPointerException "NullPointerException" Class None [RuntimeException];
    ArithmeticException "ArithmeticException" Class None [RuntimeException];
    ClassCastException "ClassCastException" Class None [RuntimeException];
    IndexOutOfBoundsException "IndexOutOfBoundsException" Class None [RuntimeException];
    ConcurrentModificationException "ConcurrentModificationException" Class None [RuntimeException];
    NoSuchElementException "NoSuchElementException" Class None [RuntimeException];
    CancellationException "CancellationException" Class None [RuntimeException];
    CloneNotSupportedException "CloneNotSupportedException" Class None [Exception];
    InterruptedException "InterruptedException" Class None [Exception];
    TimeoutException "TimeoutException" Class None [Exception];
    ExecutionException "ExecutionException" Class None [Exception];
    IOException "IOException" Class None [Exception];
    FileNotFoundException "FileNotFoundException" Class None [IOException];
    ReflectiveOperationException "ReflectiveOperationException" Class None [Exception];
    ClassNotFoundException "ClassNotFoundException" Class None [ReflectiveOperationException];
    ObjectStreamException "ObjectStreamException" Class None [IOException];
    StackOverflowError "StackOverflowError" Class None [Error];
    Function "Function" Interface None [];
    // Guava's.
    Functions "Functions" Class None [];
    LocalTime "LocalTime" Class None [];
    BiFunction "BiFunction" Interface None [];
    UnaryOperator "UnaryOperator" Interface None [Function];
    BinaryOperator "BinaryOperator" Interface None [BiFunction];
    Predicate "Predicate" Interface None [];
    BiPredicate "BiPredicate" Interface None [];
    Supplier "Supplier" Interface None [];
    BooleanSupplier "BooleanSupplier" Interface None [];
    IntSupplier "IntSupplier" Interface None [];
    Consumer "Consumer" Interface None [];
    BiConsumer "BiConsumer" Interface None [];
    ToIntFunction "ToIntFunction" Interface None [];
    ToLongFunction "ToLongFunction" Interface None [];
    IntFunction "IntFunction" Interface None [];
    IntPredicate "IntPredicate" Interface None [];
    IntUnaryOperator "IntUnaryOperator" Interface None [];
    IntBinaryOperator "IntBinaryOperator" Interface None [];
    Comparator "Comparator" Interface None [];
    Runnable "Runnable" Interface None [];
    Callable "Callable" Interface None [];
    Collector "Collector" Interface None [];
    File "File" Class None [];
    Override "Override" Interface None [];
    TimeUnit "TimeUnit" Class None [];
    // Nothing runs beside a game: a pool does each task as it is handed over.
    Future "Future" Interface None [];
    FutureTask "FutureTask" Class None [Future Runnable];
    Calendar "Calendar" Class None [];
    GregorianCalendar "GregorianCalendar" Class None [Calendar];
    Runtime "Runtime" Class None [];
    ExecutorService "ExecutorService" Interface None [];
    ThreadPoolExecutor "ThreadPoolExecutor" Class None [ExecutorService];
    LinkedBlockingQueue "LinkedBlockingQueue" Class List [Queue];
    ListIteratorImpl "ListIteratorImpl" Class None [ListIterator];
    StringTokenizer "StringTokenizer" Class None [];
    Void "Void" Class None [];
    LongStream "LongStream" Class List [BaseStream];
    DoubleStream "DoubleStream" Class List [BaseStream];
    OptionalDouble "OptionalDouble" Class None [];
    IntSummaryStatistics "IntSummaryStatistics" Class None [];
    ImmutableList "ImmutableList" Class List [List];
    Charset "Charset" Class None [];
    Constructor "Constructor" Class None [];
    NoSuchMethodException "NoSuchMethodException" Class None [ReflectiveOperationException];
    InstantiationException "InstantiationException" Class None [ReflectiveOperationException];
    IllegalAccessException "IllegalAccessException" Class None [ReflectiveOperationException];
    InvocationTargetException "InvocationTargetException" Class None [ReflectiveOperationException];
    // JUnit, for XMage's own tests.
    Assert "Assert" Class None [];
    Assertions "Assertions" Class None [];
    TestCase "TestCase" Class None [];
    Preconditions "Preconditions" Class None [];
    ComparisonFailure "ComparisonFailure" Class None [AssertionError];
}

pub fn register(p: &mut Program) {
    let file = Arc::new(FileCtx { package: s::empty, imports: FxHashMap::default(), stars: vec![], statics: vec![], path: "library".into() });
    for (i, (name, ..)) in TABLE.iter().enumerate() {
        assert_eq!(p.id(intern(name)) as usize, i);
    }
    let mut anc: Vec<FxHashMap<Cls, u8>> = vec![];
    for (i, (name, kind, base, up)) in TABLE.iter().enumerate() {
        let mut a = FxHashMap::default();
        a.insert(i as u32, 0);
        a.insert(c::Object, 40);
        for u in *up {
            for (&k, &n) in &anc[*u as usize] {
                let e = a.entry(k).or_insert(99);
                *e = (*e).min(if k == c::Object { 40 } else { n + 1 });
            }
        }
        if i == 0 {
            a.insert(0, 0);
        }
        // Message, cause and where it was thrown.
        let fields: Vec<(Sym, Ct)> = if a.contains_key(&c::Throwable) {
            ["message", "cause", "trace"].iter().map(|n| (intern(n), Ct::Any)).collect()
        } else if i as u32 == c::ThreadLocal {
            vec![(intern("supplier"), Ct::Any)]
        } else {
            vec![]
        };
        p.put(Class {
            id: i as u32,
            name: intern(name),
            full: intern(name),
            decl: None,
            kind: *kind,
            is_abstract: *kind == Kind::Interface,
            file: file.clone(),
            outer: None,
            has_outer: false,
            sup: up.iter().copied().find(|u| TABLE[*u as usize].1 == Kind::Class).or((i != 0).then_some(c::Object)),
            ifaces: up.iter().copied().filter(|u| TABLE[*u as usize].1 == Kind::Interface).collect(),
            anc: a.clone(),
            slot: fields.iter().enumerate().map(|(i, f)| (f.0, i as u16)).collect(),
            defaults: vec![V::Null; fields.len()].into(),
            fields,
            consts: vec![],
            statics: FxHashMap::default(),
            static_defaults: vec![],
            place: 0,
            inners: FxHashMap::default(),
            vt: FxHashMap::default(),
            ctors: vec![],
            caps: vec![],
            base: *base,
            by_value: false,
            functional: match i as u32 {
                c::Supplier | c::BooleanSupplier | c::IntSupplier | c::Runnable | c::Callable => Some(0),
                c::BiFunction | c::BinaryOperator | c::BiPredicate | c::BiConsumer | c::IntBinaryOperator | c::Comparator => Some(2),
                c::Function | c::UnaryOperator | c::Predicate | c::Consumer | c::ToIntFunction | c::ToLongFunction | c::IntFunction | c::IntPredicate | c::IntUnaryOperator => Some(1),
                _ => None,
            },
            tparams: vec![],
            clinit: OnceLock::new(),
            init: OnceLock::new(),
            plain: OnceLock::new(),
        });
        anc.push(a);
    }
    for (alias, to) in [("Entry", c::Entry), ("SimpleEntry", c::SimpleEntry), ("Serial", c::Override)] {
        p.alias(intern(alias), to);
    }
}

pub fn new_base(k: BaseKind) -> Base {
    match k {
        BaseKind::None => Base::None,
        BaseKind::List => Base::List(Thin::new()),
        BaseKind::Map => Base::Map(Omap::default(), false),
        BaseKind::SortedMap => Base::Map(Omap::default(), true),
        BaseKind::Set => Base::Set(Omap::default(), false),
        BaseKind::SortedSet => Base::Set(Omap::default(), true),
        BaseKind::Sb => Base::Sb(Box::default()),
    }
}

/// Types of common library results, to choose overloads with.
pub fn returns(p: &Program, cls: Cls, n: Sym) -> Ct {
    match n {
        s::toString | s::getName | s::getSimpleName | s::substring | s::trim | s::toLowerCase | s::toUpperCase | s::replace | s::replaceAll | s::format | s::join | s::name => {
            if cls < TABLE.len() as u32 || n == s::toString || p.class(cls).kind == Kind::Enum {
                Ct::Cls(c::String)
            } else {
                Ct::Any
            }
        }
        s::size | s::length | s::ordinal | s::hashCode | s::indexOf | s::intValue | s::getAsInt => Ct::Int,
        s::isEmpty | s::contains | s::containsKey | s::equals | s::startsWith | s::endsWith | s::anyMatch | s::noneMatch | s::allMatch | s::isPresent => Ct::Bool,
        s::valueOf if cls == c::Integer => Ct::Integer,
        _ if cls == c::Math && matches!(n, s::max | s::min) => Ct::Any,
        _ => Ct::Any,
    }
}

pub fn static_field(_: &Program, cls: Cls, n: Sym) -> Option<V> {
    Some(match (cls, n.str()) {
        (c::Integer, "MAX_VALUE") => V::Int(i32::MAX),
        (c::Math, "PI") => V::Dbl(std::f64::consts::PI),
        (c::Calendar, n) => V::Int(match n {
            "YEAR" => 1,
            "MONTH" => 2,
            "DATE" | "DAY_OF_MONTH" => 5,
            _ => ["JANUARY", "FEBRUARY", "MARCH", "APRIL", "MAY", "JUNE", "JULY", "AUGUST", "SEPTEMBER", "OCTOBER", "NOVEMBER", "DECEMBER"].iter().position(|m| *m == n)? as i32,
        }),
        (c::Integer, "MIN_VALUE") => V::Int(i32::MIN),
        (c::Long, "MAX_VALUE") => V::Long(i64::MAX),
        (c::Long, "MIN_VALUE") => V::Long(i64::MIN),
        (c::Double, "MAX_VALUE") => V::Dbl(f64::MAX),
        (c::Boolean, "TRUE") => V::Bool(true),
        (c::Boolean, "FALSE") => V::Bool(false),
        (c::System, "out" | "err") => V::lib(intern("PrintStream"), vec![]),
        (c::Locale, _) | (c::System, _) | (c::TimeUnit, _) | (c::Pattern, _) | (c::File, _) => V::Null,
        (c::Color, n) => V::Int(match n {
            "RED" | "red" => 0xFF0000,
            "GREEN" | "green" => 0x00FF00,
            "BLUE" | "blue" => 0x0000FF,
            "YELLOW" | "yellow" => 0xFFFF00,
            "ORANGE" | "orange" => 0xFFC800,
            "WHITE" | "white" => 0xFFFFFF,
            "BLACK" | "black" => 0,
            "GRAY" | "gray" => 0x808080,
            _ => return None,
        }),
        (c::String, "CASE_INSENSITIVE_ORDER") => V::lib(intern("caseInsensitive"), vec![]),
        _ => return None,
    })
}

pub fn is_static(cls: Cls, n: Sym, argc: usize) -> bool {
    match cls {
        c::Objects | c::Math | c::Collections | c::Arrays | c::Collectors | c::System | c::Sets | c::Iterables | c::Assert | c::Assertions | c::TestCase | c::Preconditions => true,
        c::String => n == s::valueOf || n == s::format,
        c::Integer | c::Long | c::Double | c::Boolean => matches!(n.str(), "valueOf" | "parseInt" | "logicalAnd" | "logicalOr" | "sum" | "max" | "min" | "parseLong" | "toHexString") || (n == s::compare && argc == 2) || (n == s::toString && argc == 1 && cls != c::Integer),
        c::Character => argc == 1,
        c::UUID => matches!(n.str(), "fromString" | "randomUUID"),
        c::Optional => matches!(n, s::of) || n.str() == "ofNullable" || n.str() == "empty",
        c::Stream | c::IntStream => matches!(n, s::of | s::concat) || n.str() == "empty" || n.str() == "range",
        c::Entry => false,
        _ => false,
    }
}

// construction

/// Whether `import static` of all a library class has brings in this name.
pub fn imports(cls: Cls, n: &str) -> bool {
    match cls {
        c::Assert | c::Assertions | c::TestCase => n.starts_with("assert") || n == "fail",
        c::Calendar => n == "getInstance",
        c::Runtime => n == "getRuntime",
        c::Collectors => n.starts_with("to") || matches!(n, "joining" | "groupingBy" | "counting" | "mapping"),
        _ => false,
    }
}

pub fn construct(vm: &mut Vm, cls: Cls, a: &[V]) -> R<V> {
    let k = vm.class(cls);
    let v = vm.alloc(cls, k.defaults.to_vec(), new_base(k.base));
    match cls {
        c::Integer | c::Long | c::Boolean | c::Double => return Ok(a[0].clone()),
        c::Color => {
            let mut rgb = 0;
            for x in a.iter().take(3) {
                rgb = rgb << 8 | vm.int(x)?;
            }
            return Ok(V::Int(rgb));
        }
        c::String => return Ok(if a.is_empty() { V::str("") } else { V::str(vm.str(&a[0])?) }),
        c::SimpleEntry | c::SimpleImmutableEntry => return Ok(vm.alloc(cls, vec![a[0].clone(), a[1].clone()], Base::None)),
        c::AtomicInteger | c::AtomicLong => return Ok(vm.alloc(cls, vec![a.first().cloned().unwrap_or(V::Int(0))], Base::None)),
        c::AtomicBoolean => return Ok(vm.alloc(cls, vec![a.first().cloned().unwrap_or(V::Bool(false))], Base::None)),
        c::AtomicReference => return Ok(vm.alloc(cls, vec![a.first().cloned().unwrap_or(V::Null)], Base::None)),
        c::GregorianCalendar => {
            let when = match a {
                [y, m, d, ..] => date(vm.int(y)?, vm.int(m)? + 1, vm.int(d)?),
                _ => today(),
            };
            return Ok(vm.alloc(cls, vec![V::Long(when)], Base::None));
        }
        c::FutureTask => return Ok(vm.alloc(cls, vec![a[0].clone(), V::Null, V::Null], Base::None)),
        c::ThreadPoolExecutor | c::Date | c::SimpleDateFormat | c::Random | c::ReentrantLock | c::Thread | c::Object | c::File => return Ok(v),
        c::StringJoiner => return Ok(vm.alloc(cls, a.to_vec(), Base::List(Thin::new()))),
        c::StringTokenizer => {
            let (text, ends) = (vm.str(&a[0])?, a.get(1).map_or(Ok(" \t\n\r\x0C".into()), |x| vm.str(x))?);
            let parts = text.split(|x| ends.contains(x)).filter(|x| !x.is_empty()).map(V::str).collect();
            return Ok(vm.alloc(cls, vec![], Base::Iter(Box::new((parts, 0, V::Null, 0)))));
        }
        _ => {}
    }
    super_init(vm, &v, a)?;
    Ok(v)
}

/// The library superclass's constructor, on an object that extends it.
pub fn super_init(vm: &mut Vm, this: &V, a: &[V]) -> R<()> {
    let V::Obj(h) = this else { return Ok(()) };
    let cls = vm.heap.get(*h).cls;
    if vm.prog.is_a(cls, c::Throwable) {
        let trace = V::str(vm.trace(12));
        let mut msg = V::Null;
        let mut cause = V::Null;
        for x in a {
            match x {
                V::Obj(o) if vm.prog.is_a(vm.heap.get(*o).cls, c::Throwable) => cause = x.clone(),
                V::Bool(_) => {}
                x => msg = V::str(vm.str(x)?),
            }
        }
        let f = &mut vm.heap.get_mut(*h).f;
        f.set(0, msg);
        f.set(1, cause);
        f.set(2, trace);
        return Ok(());
    }
    if let Some(x @ (V::Obj(_) | V::Str(_))) = a.first() {
        match &vm.heap.get(*h).base {
            Base::List(_) | Base::Set(..) => {
                add_all(vm, *h, x)?;
            }
            Base::Map(..) => put_all(vm, *h, x)?,
            Base::Sb(_) => {
                let t = vm.str(x)?;
                vm.heap.get_mut(*h).base = Base::Sb(Box::new(t));
            }
            _ => {}
        }
    }
    Ok(())
}

// dates: only ever compared, so a day is any number that grows

pub fn date(y: i32, m: i32, d: i32) -> i64 {
    ((y as i64 * 12 + m as i64) * 31 + d as i64) * 86_400_000
}
fn undate(t: i64) -> [i32; 3] {
    let n = t / 86_400_000 - 1;
    let (d, r) = (n % 31 + 1, n / 31 - 1);
    [(r / 12) as i32, (r % 12 + 1) as i32, d as i32]
}
fn today() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (y, m, d) = crate::live::day(now);
    date(y as i32, m as i32, d as i32)
}

// sequences

/// What Java's `hashCode` gives for the few keys whose hash is the same in every run.
fn java_hash(k: &K) -> Option<u32> {
    match k {
        K::Str(x) => Some(x.encode_utf16().fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(c as u32))),
        K::Int(n) => Some((n ^ (n >> 32)) as u32),
        _ => None,
    }
}
/// Puts a `HashMap` or `HashSet` with such keys in the order Java would walk it. Players are asked
/// things in that order, kinds of counters among them.
pub fn settle(vm: &mut Vm, h: H) {
    let o = vm.heap.get(h);
    let (Base::Set(m, false) | Base::Map(m, false)) = &o.base else { return };
    if m.len() < 2 || !m.keys().take(2).all(|k| java_hash(k).is_some()) {
        return;
    }
    let is = |c| vm.prog.is_a(o.cls, c);
    if !(is(c::HashSet) && !is(c::LinkedHashSet) || is(c::HashMap) && !is(c::LinkedHashMap) || is(c::ConcurrentHashMap)) {
        return;
    }
    let mut room = 16;
    while m.len() * 4 > room * 3 {
        room *= 2;
    }
    let at = |k: &K| java_hash(k).map_or(0, |h| (h ^ (h >> 16)) as usize & (room - 1));
    if m.keys().map(at).is_sorted() {
        return;
    }
    let mut all: Vec<(K, (V, V))> = m.iter().map(|(k, e)| (k.clone(), e.clone())).collect();
    all.sort_by_cached_key(|(k, _)| at(k));
    let (Base::Set(m, _) | Base::Map(m, _)) = &mut vm.heap.get_mut(h).base else { unreachable!() };
    *m = all.into_iter().collect();
}

/// Everything in a collection, array, stream, view or iterator, in order.
pub fn items(vm: &mut Vm, v: &V) -> R<Vec<V>> {
    let V::Obj(h) = v else { return Err(vm.npe("collection")) };
    match vm.heap.get(*h).base {
        Base::Set(..) => settle(vm, *h),
        Base::View(m, _) => settle(vm, m),
        _ => {}
    }
    let o = vm.heap.get(*h);
    let own = vm.prog.class(o.cls).vt.get(&s::iterator).is_some_and(|m| m.iter().any(|m| !m.is_abstract));
    if own {
        let it = vm.call(v, s::iterator, &[])?;
        return drain(vm, &it);
    }
    let o = vm.heap.get(*h);
    Ok(match &o.base {
        Base::List(l) => l.to_vec(),
        Base::Set(m, _) => m.values().map(|x| x.0.clone()).collect(),
        Base::View(m, k) => {
            let (m, k) = (*m, *k);
            let Base::Map(x, _) = &vm.heap.get(m).base else { return Ok(vec![]) };
            match k {
                View::Keys => x.values().map(|x| x.0.clone()).collect(),
                View::Values => x.values().map(|x| x.1.clone()).collect(),
                View::Entries => {
                    let kv: Vec<(V, V)> = x.values().cloned().collect();
                    kv.into_iter().map(|(k, v)| vm.alloc(c::Entry, vec![k, v, V::Obj(m)], Base::None)).collect()
                }
            }
        }
        Base::Iter(_) => drain(vm, v)?,
        Base::Map(..) => return Err(vm.fatal("a map is not a collection")),
        _ => {
            if vm.prog.class(o.cls).vt.contains_key(&s::next) {
                return drain(vm, v);
            }
            return Err(vm.fatal(format!("cannot walk a {}", vm.prog.name(vm.heap.get(*h).cls))));
        }
    })
}
fn drain(vm: &mut Vm, it: &V) -> R<Vec<V>> {
    if let V::Obj(h) = it {
        if let Base::Iter(b) = &mut vm.heap.get_mut(*h).base {
            let v = b.0[b.1..].to_vec();
            b.1 = b.0.len();
            return Ok(v);
        }
    }
    let mut out = vec![];
    while vm.call(it, s::hasNext, &[])?.truthy() {
        out.push(vm.call(it, s::next, &[])?);
    }
    Ok(out)
}
fn stream(vm: &mut Vm, v: Vec<V>) -> V {
    vm.alloc(c::Stream, vec![], Base::List(v.into()))
}
fn optional(vm: &mut Vm, v: V) -> V {
    vm.alloc(c::Optional, vec![v], Base::None)
}
fn iterator(vm: &mut Vm, v: Vec<V>, from: V) -> V {
    vm.alloc(c::ListIteratorImpl, vec![], Base::Iter(Box::new((v, 0, from, 0))))
}
pub fn new_set(vm: &mut Vm, v: Vec<V>) -> R<V> {
    let mut m = Omap::default();
    for x in v {
        let k = vm.key(&x)?;
        if m.get(&k).is_none() {
            m.insert(k, (x, V::Null));
        }
    }
    Ok(vm.alloc(c::LinkedHashSet, vec![], Base::Set(m, false)))
}

pub fn sort(vm: &mut Vm, v: &mut [V], cmp: &V) -> R<()> {
    let mut err = None;
    v.sort_by(|a, b| {
        if err.is_some() {
            return Ordering::Equal;
        }
        compare(vm, cmp, a, b).unwrap_or_else(|e| {
            err = Some(e);
            Ordering::Equal
        })
    });
    err.map_or(Ok(()), Err)
}
fn compare(vm: &mut Vm, cmp: &V, a: &V, b: &V) -> R<Ordering> {
    if cmp.is_null() {
        return vm.cmp(a, b);
    }
    let v = vm.call(cmp, s::compare, &[a.clone(), b.clone()])?;
    Ok(vm.int(&v)?.cmp(&0))
}
fn ord(o: Ordering) -> V {
    V::Int(o as i32)
}

fn test(vm: &mut Vm, f: &V, x: &V) -> R<bool> {
    let v = vm.call(f, s::test, std::slice::from_ref(x))?;
    vm.bool(&v)
}
fn app(vm: &mut Vm, f: &V, x: &V) -> R<V> {
    vm.call(f, s::apply, std::slice::from_ref(x))
}

fn find(vm: &mut Vm, l: &[V], x: &V) -> R<Option<usize>> {
    for (i, y) in l.iter().enumerate() {
        if same(x, y) || (matches!((x, y), (V::Obj(_), V::Obj(_))) && vm.eq(x, y)?) {
            return Ok(Some(i));
        }
    }
    Ok(None)
}

fn resort(vm: &mut Vm, h: H) -> R<()> {
    let cmp = V::Null;
    let (m, set) = match &vm.heap.get(h).base {
        Base::Map(m, true) => (m.clone(), false),
        Base::Set(m, true) => (m.clone(), true),
        _ => return Ok(()),
    };
    let mut keys: Vec<V> = m.values().map(|x| x.0.clone()).collect();
    sort(vm, &mut keys, &cmp)?;
    let mut out = Omap::default();
    for k in keys {
        let key = vm.key(&k)?;
        let e = m.get(&key).or_else(|| m.values().find(|e| same(&e.0, &k))).unwrap().clone();
        out.insert(key, e);
    }
    vm.heap.get_mut(h).base = if set { Base::Set(out, true) } else { Base::Map(out, true) };
    Ok(())
}

pub fn map_put(vm: &mut Vm, h: H, k: V, v: V) -> R<V> {
    let key = vm.key(&k)?;
    let at = place(vm, h, &key)?;
    let Base::Map(m, sorted) = &mut vm.heap.get_mut(h).base else { return Err(vm.fatal("not a map")) };
    let sorted = *sorted;
    let old = match at {
        Some(i) => std::mem::replace(&mut m[i].1, v),
        None => {
            m.insert(key, (k, v));
            if sorted {
                resort(vm, h)?;
            }
            V::Null
        }
    };
    Ok(old)
}
pub fn map_get(vm: &mut Vm, h: H, k: &V) -> R<Option<V>> {
    let key = vm.key(k)?;
    let at = place(vm, h, &key)?;
    let Base::Map(m, _) = &vm.heap.get(h).base else { return Err(vm.fatal("not a map")) };
    Ok(at.map(|i| m[i].1.clone()))
}
/// Where a set or map keeps what goes by this key.
///
/// Java files a thing under what it held when it was added. If it has changed since, looking for
/// what it was finds the right place, but not an equal; `ManaOptions` depends on it, adding an
/// empty `Mana` and then filling it.
fn place(vm: &mut Vm, h: H, k: &K) -> R<Option<usize>> {
    let (Base::Set(m, _) | Base::Map(m, _)) = &vm.heap.get(h).base else { return Ok(None) };
    let Some(i) = m.find(k) else { return Ok(None) };
    let e = &m[i];
    let (K::Struct(_), x @ V::Obj(o)) = (k, &e.0) else { return Ok(Some(i)) };
    let (x, o) = (x.clone(), *o);
    if vm.key(&x)? == *k {
        return Ok(Some(i));
    }
    let (Base::Set(m, _) | Base::Map(m, _)) = &mut vm.heap.get_mut(h).base else { unreachable!() };
    m.refile(i, K::Struct([k.clone(), K::Obj(o.0)].into()));
    Ok(None)
}
fn put_all(vm: &mut Vm, h: H, from: &V) -> R<()> {
    let V::Obj(o) = from else { return Err(vm.npe("putAll")) };
    let Base::Map(m, _) = &vm.heap.get(*o).base else { return Ok(()) };
    let kv: Vec<(V, V)> = m.values().cloned().collect();
    for (k, v) in kv {
        map_put(vm, h, k, v)?;
    }
    Ok(())
}
fn add_one(vm: &mut Vm, h: H, x: V) -> R<bool> {
    if let Base::List(l) = &mut vm.heap.get_mut(h).base {
        l.push(x);
        return Ok(true);
    }
    let k = vm.key(&x)?;
    let new = place(vm, h, &k)?.is_none();
    let Base::Set(m, sorted) = &mut vm.heap.get_mut(h).base else { return Err(vm.fatal("cannot add to this")) };
    let sorted = *sorted;
    if new {
        m.insert(k, (x, V::Null));
        if sorted {
            resort(vm, h)?;
        }
    }
    Ok(new)
}
fn add_all(vm: &mut Vm, h: H, from: &V) -> R<bool> {
    let v = items(vm, from)?;
    let mut any = false;
    for x in v {
        any |= add_one(vm, h, x)?;
    }
    Ok(any)
}
/// Keeps the items for which `keep` holds, writing through views to their map.
fn retain(vm: &mut Vm, h: H, mut keep: impl FnMut(&mut Vm, &V) -> R<bool>) -> R<bool> {
    if let Base::View(m, k) = vm.heap.get(h).base {
        let xs = items(vm, &V::Obj(h))?;
        let mut kept = vec![];
        for x in &xs {
            kept.push(keep(vm, x)?);
        }
        let _ = k;
        let mut i = 0;
        let Base::Map(x, _) = &mut vm.heap.get_mut(m).base else { return Ok(false) };
        x.retain(|| {
            i += 1;
            kept[i - 1]
        });
        return Ok(kept.contains(&false));
    }
    let xs = match &vm.heap.get(h).base {
        Base::List(l) => l.to_vec(),
        Base::Set(m, _) => m.values().map(|x| x.0.clone()).collect(),
        _ => return Err(vm.fatal("cannot remove from this")),
    };
    let mut kept = vec![];
    for x in &xs {
        kept.push(keep(vm, x)?);
    }
    if !kept.contains(&false) {
        return Ok(false);
    }
    let mut i = 0;
    let mut next = || {
        i += 1;
        kept[i - 1]
    };
    match &mut vm.heap.get_mut(h).base {
        Base::List(l) => l.with(|v| v.retain(|_| next())),
        Base::Set(m, _) => m.retain(next),
        _ => {}
    }
    Ok(true)
}

// methods

pub fn call(vm: &mut Vm, recv: &V, name: Sym, a: &[V]) -> R<V> {
    match name {
        s::getClass if a.is_empty() => return Ok(V::Class(vm.class_of(recv)?)),
        s::equals if a.len() == 1 => {
            if let V::Obj(h) = recv {
                let o = vm.heap.get(*h);
                if vm.prog.class(o.cls).by_value {
                    // Reached through `super.equals(x)`.
                    if let (Base::List(_) | Base::Set(..) | Base::Map(..), V::Obj(_)) = (&o.base, &a[0]) {
                        return Ok(V::Bool(vm.key(recv)? == vm.key(&a[0])?));
                    }
                    return Ok(V::Bool(same(recv, &a[0])));
                }
            }
            return Ok(V::Bool(vm.eq(recv, &a[0])?));
        }
        s::hashCode if a.is_empty() => {
            use std::hash::BuildHasher;
            if let V::Int(n) = recv {
                return Ok(V::Int(*n));
            }
            let k = match recv {
                V::Obj(h) if vm.prog.class(vm.heap.get(*h).cls).by_value => K::Obj(h.0),
                v => vm.key(v)?,
            };
            return Ok(V::Int(rustc_hash::FxBuildHasher.hash_one(k) as i32));
        }
        // Nothing runs beside the game, so there is nobody to wake.
        _ if a.is_empty() && matches!(name.str(), "notify" | "notifyAll") => return Ok(V::Null),
        _ => {}
    }
    match recv {
        V::Str(x) => string(vm, x, name, a),
        V::Id(_) => match name {
            s::toString => Ok(V::str(vm.str(recv)?)),
            s::compareTo => Ok(ord(vm.cmp(recv, &a[0])?)),
            _ => missing(vm, recv, name),
        },
        V::Int(_) | V::Long(_) | V::Dbl(_) => match name {
            s::intValue => Ok(V::Int(vm.int(recv)?)),
            s::toString => Ok(V::str(vm.str(recv)?)),
            s::compareTo | s::compare => Ok(ord(vm.cmp(recv, &a[0])?)),
            s::longValue => Ok(V::Long(vm.int(recv)? as i64)),
            // Dates are kept as numbers.
            _ if matches!(name.str(), "after" | "before" | "getTime") => match (recv, a.first()) {
                (V::Long(x), Some(V::Long(y))) => Ok(V::Bool(if name.str() == "after" { x > y } else { x < y })),
                (V::Long(x), None) => Ok(V::Long(*x)),
                _ => Err(vm.npe("date")),
            },
            _ if matches!(name.str(), "getRed" | "getGreen" | "getBlue") => {
                let by = match name.str() {
                    "getRed" => 16,
                    "getGreen" => 8,
                    _ => 0,
                };
                Ok(V::Int(vm.int(recv)? >> by & 255))
            }
            s::doubleValue | s::floatValue => match recv {
                V::Int(n) => Ok(V::Dbl(*n as f64)),
                V::Long(n) => Ok(V::Dbl(*n as f64)),
                v => Ok(v.clone()),
            },
            _ => missing(vm, recv, name),
        },
        V::Bool(b) => match name {
            s::booleanValue => Ok(V::Bool(*b)),
            s::toString => Ok(V::str(b.to_string())),
            s::compareTo => Ok(ord(vm.cmp(recv, &a[0])?)),
            _ => missing(vm, recv, name),
        },
        V::Char(ch) => match name {
            s::toString => Ok(V::str(ch.to_string())),
            _ => missing(vm, recv, name),
        },
        V::Enum(k, i) => match name {
            s::name | s::toString => Ok(V::str(vm.class(*k).consts[*i as usize].str())),
            s::ordinal => Ok(V::Int(*i as i32)),
            s::compareTo => Ok(ord(vm.cmp(recv, &a[0])?)),
            _ if name.str() == "getDeclaringClass" => Ok(V::Class(*k)),
            _ => missing(vm, recv, name),
        },
        V::Class(k) => class_method(vm, *k, name, a),
        V::Obj(h) => object(vm, recv, *h, name, a),
        V::Fun(_) | V::Null => missing(vm, recv, name),
    }
}

fn missing(vm: &mut Vm, recv: &V, name: Sym) -> R<V> {
    let of = match recv {
        V::Class(k) => format!("class {}", vm.prog.name(*k)),
        v => {
            let k = vm.class_of(v)?;
            vm.prog.name(k).to_string()
        }
    };
    Err(vm.fatal(format!("no method {name} on {of}")))
}

fn class_method(vm: &mut Vm, k: Cls, name: Sym, a: &[V]) -> R<V> {
    let kl = vm.class(k);
    Ok(match name.str() {
        "getName" | "getCanonicalName" | "getTypeName" => V::str(kl.full.str()),
        "getSimpleName" => V::str(kl.name.str()),
        "toString" => V::str(format!("class {}", kl.full)),
        "isInstance" => V::Bool(vm.is_a(&a[0], k)?),
        "isAssignableFrom" => match a[0] {
            V::Class(o) => V::Bool(vm.prog.is_a(o, k)),
            _ => return Err(vm.npe("isAssignableFrom")),
        },
        "getSuperclass" => kl.sup.map_or(V::Null, V::Class),
        "cast" => a[0].clone(),
        "getEnumConstants" => return enum_static(vm, k, s::values, &[]),
        "isEnum" => V::Bool(kl.kind == Kind::Enum),
        "newInstance" => vm.construct(k, a)?,
        "getConstructor" | "getDeclaredConstructor" => {
            let want = match a {
                [V::Obj(_)] => items(vm, &a[0])?.len(),
                a => a.len(),
            };
            if !kl.ctors.is_empty() && !kl.ctors.iter().any(|m| m.params.len() == want) {
                return Err(vm.throw(c::NoSuchMethodException, kl.full.str()));
            }
            vm.alloc(c::Constructor, vec![V::Class(k)], Base::None)
        }
        "isInterface" => V::Bool(kl.kind == Kind::Interface),
        "getInterfaces" => {
            let v = kl.ifaces.iter().map(|c| V::Class(*c)).collect();
            vm.array(v)
        }
        _ => return missing(vm, &V::Class(k), name),
    })
}

/// `values()` and `valueOf()`, which every enum has without writing them.
pub fn enum_static(vm: &mut Vm, k: Cls, name: Sym, a: &[V]) -> R<V> {
    let kl = vm.class(k);
    if kl.kind == Kind::Enum {
        if name == s::values {
            let v = (0..kl.consts.len()).map(|i| V::Enum(k, i as u16)).collect();
            return Ok(vm.array(v));
        }
        if name == s::valueOf {
            if let Some(V::Str(x)) = a.last() {
                return match kl.consts.iter().position(|c| c.str() == x.as_str()) {
                    Some(i) => Ok(V::Enum(k, i as u16)),
                    None => Err(vm.throw(c::IllegalArgumentException, format!("No enum constant {}.{x}", kl.full))),
                };
            }
        }
    }
    let have: Vec<String> = a.iter().map(|v| format!("{v:?}")).collect();
    Err(vm.fatal(format!("no static method {}.{name}({})", kl.full, have.join(", "))))
}

fn object(vm: &mut Vm, recv: &V, h: H, name: Sym, a: &[V]) -> R<V> {
    let o = vm.heap.get(h);
    let cls = o.cls;
    match &o.base {
        Base::List(_) if vm.prog.is_a(cls, c::BaseStream) => return stream_method(vm, recv, h, name, a),
        Base::List(_) if cls == c::StringJoiner => {
            let f = o.f.to_vec();
            match name {
                s::add => {
                    add_one(vm, h, a[0].clone())?;
                    return Ok(recv.clone());
                }
                s::toString | s::length => {
                    let mut out = vec![];
                    let Base::List(l) = &vm.heap.get(h).base else { unreachable!() };
                    for x in l.to_vec() {
                        out.push(vm.str(&x)?);
                    }
                    let g = |i: usize| match f.get(i) {
                        Some(V::Str(x)) => x.to_string(),
                        _ => String::new(),
                    };
                    let t = format!("{}{}{}", g(1), out.join(&g(0)), g(2));
                    return Ok(if name == s::length { V::Int(t.len() as i32) } else { V::str(t) });
                }
                _ => {}
            }
        }
        Base::List(_) => return list(vm, recv, h, name, a),
        Base::Set(..) | Base::View(..) => return set(vm, recv, h, name, a),
        Base::Map(..) => return map(vm, recv, h, name, a),
        Base::Sb(_) => return builder(vm, recv, h, name, a),
        Base::Iter(_) if cls == c::StringTokenizer => {
            let name = match name.str() {
                "hasMoreTokens" => s::hasNext,
                "nextToken" => s::next,
                _ => name,
            };
            return iter(vm, h, name, a);
        }
        Base::Iter(_) => return iter(vm, h, name, a),
        Base::None | Base::Frozen(_) => {}
    }
    match (cls, name.str()) {
        (c::FutureTask, "run") => {
            let task = o.f.at(0);
            let (r, late) = vm.thinking(|vm| vm.safely(|vm| vm.call(&task, s::call, &[])));
            if late {
                let Exc::Throw(e) = vm.throw(c::TimeoutException, "") else { unreachable!() };
                vm.heap.get_mut(h).f.set(2, e);
                return Ok(V::Null);
            }
            match r {
                Ok(r) => vm.heap.get_mut(h).f.set(1, r),
                // Whoever asks for the result finds out.
                Err(Exc::Throw(e)) => vm.heap.get_mut(h).f.set(2, e),
                Err(e) => return Err(e),
            }
            return Ok(V::Null);
        }
        (c::FutureTask, "get") => {
            let (r, e) = (o.f.at(1), o.f.at(2));
            if matches!(e, V::Null) {
                return Ok(r);
            }
            if vm.is_a(&e, c::TimeoutException)? {
                return Err(Exc::Throw(e));
            }
            let Exc::Throw(x) = vm.throw(c::ExecutionException, "") else { unreachable!() };
            let V::Obj(h) = x else { unreachable!() };
            let said = vm.str(&e)?;
            vm.heap.get_mut(h).f.set(0, V::str(said));
            vm.heap.get_mut(h).f.set(1, e);
            return Err(Exc::Throw(x));
        }
        (c::FutureTask, "cancel" | "isDone") => return Ok(V::Bool(true)),
        (c::FutureTask, "isCancelled") => return Ok(V::Bool(false)),
        (c::GregorianCalendar, n) => {
            let V::Long(now) = o.f.at(0) else { unreachable!() };
            let mut ymd = undate(now);
            let part = |vm: &mut Vm, v: &V| Ok(match vm.int(v)? { 1 => 0, 2 => 1, _ => 2 });
            match n {
                "getTime" | "getTimeInMillis" => return Ok(V::Long(now)),
                "setTime" | "setTimeInMillis" => vm.heap.get_mut(h).f.set(0, a[0].clone()),
                "get" => {
                    let i = part(vm, &a[0])?;
                    return Ok(V::Int(ymd[i] - (i == 1) as i32));
                }
                "set" | "add" if a.len() == 2 => {
                    let (i, by) = (part(vm, &a[0])?, vm.int(&a[1])?);
                    ymd[i] = if n == "add" { ymd[i] + by } else { by + (i == 1) as i32 };
                    (ymd[0], ymd[1]) = (ymd[0] + (ymd[1] - 1).div_euclid(12), (ymd[1] - 1).rem_euclid(12) + 1);
                    vm.heap.get_mut(h).f.set(0, V::Long(date(ymd[0], ymd[1], ymd[2])));
                }
                "after" | "before" => {
                    let V::Long(x) = vm.call_str(&a[0], "getTime", &[])? else { return Err(vm.npe("date")) };
                    return Ok(V::Bool(if n == "after" { now > x } else { now < x }));
                }
                _ => return missing(vm, recv, name),
            }
            return Ok(V::Null);
        }
        (c::Runtime, _) => return Ok(V::Int(1)),
        (c::ThreadPoolExecutor, "execute") => return vm.call(&a[0], intern("run"), &[]),
        (c::ThreadPoolExecutor, "submit" | "invokeAll") => {
            let mut out = vec![];
            for t in if name.str() == "submit" { a[..1].to_vec() } else { items(vm, &a[0])? } {
                let task = vm.alloc(c::FutureTask, vec![t, V::Null, V::Null], Base::None);
                vm.call_str(&task, "run", &[])?;
                out.push(task);
            }
            return Ok(if name.str() == "submit" { out.remove(0) } else { vm.list(out) });
        }
        (c::ThreadPoolExecutor, _) => return Ok(V::Null),
        _ => {}
    }
    match cls {
        c::Optional | c::OptionalInt | c::OptionalDouble => return opt(vm, recv, h, name, a),
        c::IntSummaryStatistics => {
            let i = ["getCount", "getSum", "getMin", "getMax", "getAverage"].iter().position(|n| *n == name.str());
            return i.map(|i| o.f.at(i)).ok_or_else(|| vm.fatal(format!("no method {name} on IntSummaryStatistics")));
        }
        c::Entry | c::SimpleEntry | c::SimpleImmutableEntry => {
            return Ok(match name {
                s::getKey => o.f.at(0),
                s::getValue => o.f.at(1),
                s::setValue => {
                    let (k, old, of) = (o.f.at(0), o.f.at(1), o.f.get(2));
                    if let Some(V::Obj(m)) = of {
                        map_put(vm, m, k, a[0].clone())?;
                    }
                    vm.heap.get_mut(h).f.set(1, a[0].clone());
                    old
                }
                s::toString => {
                    let (k, v) = (o.f.at(0), o.f.at(1));
                    V::str(format!("{}={}", vm.str(&k)?, vm.str(&v)?))
                }
                _ => return missing(vm, recv, name),
            });
        }
        c::AtomicInteger | c::AtomicBoolean | c::AtomicReference | c::AtomicLong => {
            let v = o.f.at(0);
            let set = |vm: &mut Vm, x: V| vm.heap.get_mut(h).f.set(0, x);
            let bump = |vm: &mut Vm, d: i64| match &v {
                V::Int(n) => {
                    let x = V::Int(n + d as i32);
                    set(vm, x.clone());
                    x
                }
                V::Long(n) => {
                    let x = V::Long(n + d);
                    set(vm, x.clone());
                    x
                }
                _ => V::Null,
            };
            return Ok(match name.str() {
                "get" | "intValue" => v,
                "set" | "lazySet" => {
                    set(vm, a[0].clone());
                    V::Null
                }
                "incrementAndGet" => bump(vm, 1),
                "decrementAndGet" => bump(vm, -1),
                "getAndIncrement" => {
                    bump(vm, 1);
                    v
                }
                "getAndDecrement" => {
                    bump(vm, -1);
                    v
                }
                "addAndGet" => {
                    let d = vm.int(&a[0])? as i64;
                    bump(vm, d)
                }
                "getAndAdd" => {
                    let d = vm.int(&a[0])? as i64;
                    bump(vm, d);
                    v
                }
                "getAndSet" => {
                    set(vm, a[0].clone());
                    v
                }
                "compareAndSet" => {
                    let hit = same(&v, &a[0]);
                    if hit {
                        set(vm, a[1].clone());
                    }
                    V::Bool(hit)
                }
                "updateAndGet" => {
                    let x = app(vm, &a[0], &v)?;
                    set(vm, x.clone());
                    x
                }
                "toString" => V::str(vm.str(&v)?),
                _ => return missing(vm, recv, name),
            });
        }
        c::Logger => {
            return Ok(if name.str().starts_with("is") {
                V::Bool(false)
            } else {
                if matches!(name.str(), "error" | "fatal" | "warn") {
                    let mut t = vm.str(&a[0])?;
                    if let Some(x @ V::Obj(_)) = a.get(1) {
                        t = format!("{t}: {}", vm.describe(&Exc::Throw(x.clone())));
                    }
                    vm.emit(intern("log"), vec![V::str(name.str()), V::str(t)])?;
                }
                V::Null
            });
        }
        c::Random | c::ThreadLocalRandom => {
            let r = vm.heap.random();
            return Ok(match name.str() {
                "nextInt" if a.len() == 1 => V::Int((r % vm.int(&a[0])?.max(1) as u64) as i32),
                "nextInt" if a.len() == 2 => {
                    let (lo, hi) = (vm.int(&a[0])?, vm.int(&a[1])?);
                    V::Int(lo + (r % (hi - lo).max(1) as u64) as i32)
                }
                "nextInt" => V::Int(r as i32),
                "nextBoolean" => V::Bool(r & 1 == 1),
                "nextDouble" => V::Dbl((r >> 11) as f64 / (1u64 << 53) as f64),
                "setSeed" => {
                    let n = if let V::Long(n) = a[0] { n } else { vm.int(&a[0])? as i64 };
                    vm.heap.seed(n as u64);
                    V::Null
                }
                _ => return missing(vm, recv, name),
            });
        }
        c::Constructor => {
            let V::Class(k) = o.f.at(0) else { unreachable!() };
            let args = match a {
                [V::Obj(x)] if vm.heap.get(*x).cls == c::Array => items(vm, &a[0])?,
                a => a.to_vec(),
            };
            return if name.str() == "newInstance" { vm.construct(k, &args) } else { Ok(V::Null) };
        }
        c::LocalTime if name.str() == "getHour" => return Ok(o.f.at(0)),
        c::Pattern => return pattern(vm, h, name, a),
        c::Matcher => return matcher(vm, h, name, a),
        c::ReentrantLock | c::Thread | c::Date | c::SimpleDateFormat | c::File | c::Locale => {
            return Ok(match name.str() {
                "getTime" => V::Long(0),
                "format" | "getName" | "toString" => V::str(""),
                "isInterrupted" => V::Bool(vm.thought_enough()),
                "exists" | "isDirectory" => V::Bool(false),
                "tryLock" => V::Bool(true),
                _ => V::Null,
            });
        }
        _ => {}
    }
    if vm.prog.is_a(cls, c::Throwable) {
        let f = vm.heap.get(h).f.to_vec();
        return Ok(match name.str() {
            "getMessage" | "getLocalizedMessage" => f[0].clone(),
            "getCause" => f[1].clone(),
            "printStackTrace" | "addSuppressed" | "setStackTrace" => V::Null,
            "getStackTrace" => vm.array(vec![]),
            "initCause" => {
                vm.heap.get_mut(h).f.set(1, a[0].clone());
                recv.clone()
            }
            "toString" => V::str(format!("{}: {}", vm.prog.name(cls), vm.str(&f[0])?)),
            _ => return missing(vm, recv, name),
        });
    }
    if vm.prog.is_a(cls, c::Comparator) {
        if let Some(r) = comparator(vm, recv, name, a)? {
            return Ok(r);
        }
    }
    if vm.prog.is_a(cls, c::Iterable) {
        // What Java's interfaces add to a collection written in XMage.
        match name.str() {
            "removeIf" => {
                let mut any = false;
                for x in items(vm, recv)? {
                    if test(vm, &a[0], &x)? {
                        vm.call(recv, s::remove, &[x])?;
                        any = true;
                    }
                }
                return Ok(V::Bool(any));
            }
            "stream" | "parallelStream" | "forEach" | "toString" => {
                let v = items(vm, recv)?;
                let l = vm.list(v);
                return vm.call(&l, name, a);
            }
            _ => {}
        }
    }
    if vm.prog.is_a(cls, c::ThreadLocal) && name == s::get {
        // Only scratch space is kept this way, so a fresh one each time will do.
        let f = vm.heap.get(h).f.at(0);
        return if f.is_null() { vm.call_str(recv, "initialValue", &[]) } else { vm.call(&f, s::get, &[]) };
    }
    match name {
        s::toString => Ok(V::str(format!("{}@{}", vm.prog.name(cls), h.0))),
        s::clone => {
            let o = vm.heap.get(h).clone();
            Ok(V::Obj(vm.heap.alloc(o)))
        }
        // Default methods of functional interfaces on classes that implement them.
        _ => match lib_method(vm, recv, name, a)? {
            Some(v) => Ok(v),
            None => missing(vm, recv, name),
        },
    }
}

fn joined(vm: &mut Vm, l: &[V], sep: &str) -> R<String> {
    let mut out = String::new();
    for (i, x) in l.iter().enumerate() {
        if i > 0 {
            out += sep;
        }
        out += &vm.str(x)?;
    }
    Ok(out)
}

/// What lists and sets share.
fn collection(vm: &mut Vm, recv: &V, h: H, name: Sym, a: &[V]) -> R<Option<V>> {
    Ok(Some(match name {
        s::stream | s::parallelStream => {
            let v = items(vm, recv)?;
            stream(vm, v)
        }
        s::forEach => {
            for x in items(vm, recv)? {
                vm.call(&a[0], s::accept, &[x])?;
            }
            V::Null
        }
        s::iterator | s::listIterator => {
            let v = items(vm, recv)?;
            let it = iterator(vm, v, recv.clone());
            // `listIterator(n)` starts part-way.
            if let (Some(n), V::Obj(i)) = (a.first(), &it) {
                let n = vm.int(n)? as usize;
                if let Base::Iter(b) = &mut vm.heap.get_mut(*i).base {
                    b.1 = n;
                }
            }
            it
        }
        s::toArray => {
            let v = items(vm, recv)?;
            vm.array(v)
        }
        s::toString => {
            let v = items(vm, recv)?;
            V::str(format!("[{}]", joined(vm, &v, ", ")?))
        }
        s::addAll if a.len() == 1 => V::Bool(add_all(vm, h, &a[0])?),
        s::containsAll => {
            for x in items(vm, &a[0])? {
                if !vm.call(recv, s::contains, &[x])?.truthy() {
                    return Ok(Some(V::Bool(false)));
                }
            }
            V::Bool(true)
        }
        s::removeIf => V::Bool(retain(vm, h, |vm, x| Ok(!test(vm, &a[0], x)?))?),
        s::removeAll => {
            let v = items(vm, &a[0])?;
            V::Bool(retain(vm, h, |vm, x| Ok(find(vm, &v, x)?.is_none()))?)
        }
        s::retainAll => {
            let v = items(vm, &a[0])?;
            V::Bool(retain(vm, h, |vm, x| Ok(find(vm, &v, x)?.is_some()))?)
        }
        s::clone => {
            let o = vm.heap.get(h).clone();
            V::Obj(vm.heap.alloc(o))
        }
        _ => return Ok(None),
    }))
}

fn list(vm: &mut Vm, recv: &V, h: H, name: Sym, a: &[V]) -> R<V> {
    macro_rules! l {
        () => {
            match &mut vm.heap.get_mut(h).base {
                Base::List(l) => l,
                _ => unreachable!(),
            }
        };
    }
    macro_rules! r {
        () => {
            match &vm.heap.get(h).base {
                Base::List(l) => l,
                _ => unreachable!(),
            }
        };
    }
    let n = r!().len();
    let oob = |vm: &mut Vm, i: i32| vm.throw(c::IndexOutOfBoundsException, format!("Index: {i}, Size: {n}"));
    let none = |vm: &mut Vm| vm.throw(c::NoSuchElementException, "empty");
    Ok(match name {
        s::size => V::Int(n as i32),
        s::length => V::Int(n as i32),
        s::isEmpty => V::Bool(n == 0),
        s::get | s::set | s::element | s::getFirst | s::first | s::getLast | s::last => {
            let i = match name {
                s::get | s::set => vm.int(&a[0])?,
                s::getLast | s::last => n as i32 - 1,
                _ => 0,
            };
            if i < 0 || i as usize >= n {
                return Err(if a.is_empty() { none(vm) } else { oob(vm, i) });
            }
            if name == s::set {
                std::mem::replace(&mut l!()[i as usize], a[1].clone())
            } else {
                r!()[i as usize].clone()
            }
        }
        s::add if a.len() == 2 => {
            let i = vm.int(&a[0])?;
            if i < 0 || i as usize > n {
                return Err(oob(vm, i));
            }
            l!().insert(i as usize, a[1].clone());
            V::Null
        }
        s::add | s::addLast | s::offer | s::offerLast => {
            l!().push(a[0].clone());
            V::Bool(true)
        }
        s::push | s::addFirst | s::offerFirst => {
            let stack = vm.heap.get(h).cls == c::Stack;
            if stack {
                l!().push(a[0].clone());
            } else {
                l!().insert(0, a[0].clone());
            }
            a[0].clone()
        }
        s::addAll if a.len() == 2 => {
            let i = vm.int(&a[0])? as usize;
            let v = items(vm, &a[1])?;
            let any = !v.is_empty();
            l!().with(|l| l.splice(i..i, v).count());
            V::Bool(any)
        }
        s::pop if vm.heap.get(h).cls == c::Stack => l!().pop().unwrap_or(V::Null),
        s::peek if vm.heap.get(h).cls == c::Stack => r!().last().cloned().unwrap_or(V::Null),
        s::peek | s::peekFirst => r!().first().cloned().unwrap_or(V::Null),
        s::peekLast => r!().last().cloned().unwrap_or(V::Null),
        s::poll | s::pollFirst => {
            if n == 0 {
                V::Null
            } else {
                l!().remove(0)
            }
        }
        s::pollLast => l!().pop().unwrap_or(V::Null),
        s::pop | s::removeFirst if n == 0 => return Err(none(vm)),
        s::pop | s::removeFirst => l!().remove(0),
        s::remove if a.is_empty() => {
            if n == 0 {
                return Err(none(vm));
            }
            l!().remove(0)
        }
        s::removeLast => match l!().pop() {
            Some(v) => v,
            None => return Err(none(vm)),
        },
        s::remove | s::removeFirstOccurrence => match &a[0] {
            V::Int(i) if name == s::remove => {
                if *i < 0 || *i as usize >= n {
                    return Err(oob(vm, *i));
                }
                l!().remove(*i as usize)
            }
            x => {
                let v = r!().to_vec();
                match find(vm, &v, x)? {
                    Some(i) => {
                        l!().remove(i);
                        V::Bool(true)
                    }
                    None => V::Bool(false),
                }
            }
        },
        s::contains => {
            let v = r!().to_vec();
            V::Bool(find(vm, &v, &a[0])?.is_some())
        }
        s::indexOf => {
            let v = r!().to_vec();
            V::Int(find(vm, &v, &a[0])?.map_or(-1, |i| i as i32))
        }
        s::lastIndexOf => {
            let mut v = r!().to_vec();
            v.reverse();
            V::Int(find(vm, &v, &a[0])?.map_or(-1, |i| (n - 1 - i) as i32))
        }
        s::clear => {
            l!().clear();
            V::Null
        }
        s::sort => {
            let mut v = r!().to_vec();
            sort(vm, &mut v, &a[0])?;
            *l!() = v.into();
            V::Null
        }
        s::subList => {
            let (i, j) = (vm.int(&a[0])?, vm.int(&a[1])?);
            if i < 0 || j < i || j as usize > n {
                return Err(oob(vm, j));
            }
            let v = r!()[i as usize..j as usize].to_vec();
            vm.list(v)
        }
        s::replaceAll => {
            let mut v = r!().to_vec();
            for x in v.iter_mut() {
                *x = app(vm, &a[0], x)?;
            }
            *l!() = v.into();
            V::Null
        }
        s::descendingIterator => {
            let mut v = r!().to_vec();
            v.reverse();
            iterator(vm, v, recv.clone())
        }
        _ if name.str() == "ensureCapacity" || name.str() == "trimToSize" => V::Null,
        _ => match collection(vm, recv, h, name, a)? {
            Some(v) => v,
            None => return missing(vm, recv, name),
        },
    })
}

fn set(vm: &mut Vm, recv: &V, h: H, name: Sym, a: &[V]) -> R<V> {
    let view = match vm.heap.get(h).base {
        Base::View(m, k) => Some((m, k)),
        _ => None,
    };
    let len = |vm: &Vm| match &vm.heap.get(view.map_or(h, |v| v.0)).base {
        Base::Set(m, _) | Base::Map(m, _) => m.len(),
        _ => 0,
    };
    Ok(match name {
        s::size => V::Int(len(vm) as i32),
        s::isEmpty => V::Bool(len(vm) == 0),
        s::add => V::Bool(add_one(vm, h, a[0].clone())?),
        s::contains => {
            if let Some((_, View::Values | View::Entries)) = view {
                let v = items(vm, recv)?;
                return Ok(V::Bool(find(vm, &v, &a[0])?.is_some()));
            }
            let k = vm.key(&a[0])?;
            V::Bool(place(vm, view.map_or(h, |v| v.0), &k)?.is_some())
        }
        s::remove | s::removeFirstOccurrence if a.len() == 1 => {
            if let Some((_, View::Values | View::Entries)) = view {
                let mut done = false;
                let x = a[0].clone();
                retain(vm, h, |vm, y| {
                    let hit = !done && vm.eq(&x, y)?;
                    done |= hit;
                    Ok(!hit)
                })?;
                return Ok(V::Bool(done));
            }
            let k = vm.key(&a[0])?;
            let h = view.map_or(h, |v| v.0);
            match (place(vm, h, &k)?, &mut vm.heap.get_mut(h).base) {
                (Some(i), Base::Set(m, _) | Base::Map(m, _)) => {
                    m.remove(i);
                    V::Bool(true)
                }
                _ => V::Bool(false),
            }
        }
        s::clear => {
            match &mut vm.heap.get_mut(view.map_or(h, |v| v.0)).base {
                Base::Set(m, _) | Base::Map(m, _) => m.clear(),
                _ => {}
            }
            V::Null
        }
        s::first | s::last | s::pollFirst | s::pollLast => {
            let v = items(vm, recv)?;
            let x = if matches!(name, s::first | s::pollFirst) { v.first() } else { v.last() }.cloned();
            match x {
                Some(x) => {
                    if matches!(name, s::pollFirst | s::pollLast) {
                        set(vm, recv, h, s::remove, &[x.clone()])?;
                    }
                    x
                }
                None if matches!(name, s::pollFirst | s::pollLast) => V::Null,
                None => return Err(vm.throw(c::NoSuchElementException, "empty")),
            }
        }
        _ => match collection(vm, recv, h, name, a)? {
            Some(v) => v,
            None => return missing(vm, recv, name),
        },
    })
}

fn map(vm: &mut Vm, recv: &V, h: H, name: Sym, a: &[V]) -> R<V> {
    let len = match &vm.heap.get(h).base {
        Base::Map(m, _) => m.len(),
        _ => 0,
    };
    let view = |vm: &mut Vm, k: View| vm.alloc(c::LinkedHashSet, vec![], Base::View(h, k));
    Ok(match name {
        s::get => map_get(vm, h, &a[0])?.unwrap_or(V::Null),
        s::getOrDefault => map_get(vm, h, &a[0])?.unwrap_or_else(|| a[1].clone()),
        s::containsKey => V::Bool(map_get(vm, h, &a[0])?.is_some()),
        s::put => {
            let old = map_put(vm, h, a[0].clone(), a[1].clone())?;
            // A builder stands in for the map it is building, and hands itself back.
            if vm.heap.get(h).cls == c::ImmutableMap { recv.clone() } else { old }
        }
        _ if name.str() == "build" => recv.clone(),
        s::putIfAbsent => match map_get(vm, h, &a[0])? {
            Some(v) if !v.is_null() => v,
            _ => {
                map_put(vm, h, a[0].clone(), a[1].clone())?;
                V::Null
            }
        },
        s::computeIfAbsent => match map_get(vm, h, &a[0])? {
            Some(v) if !v.is_null() => v,
            _ => {
                let v = app(vm, &a[1], &a[0])?;
                if !v.is_null() {
                    map_put(vm, h, a[0].clone(), v.clone())?;
                }
                v
            }
        },
        s::computeIfPresent | s::compute => {
            let old = map_get(vm, h, &a[0])?.unwrap_or(V::Null);
            if old.is_null() && name == s::computeIfPresent {
                return Ok(V::Null);
            }
            let v = vm.call(&a[1], s::apply, &[a[0].clone(), old])?;
            if v.is_null() {
                map(vm, recv, h, s::remove, &a[..1])?;
            } else {
                map_put(vm, h, a[0].clone(), v.clone())?;
            }
            v
        }
        s::merge => {
            let old = map_get(vm, h, &a[0])?.unwrap_or(V::Null);
            let v = if old.is_null() { a[1].clone() } else { vm.call(&a[2], s::apply, &[old, a[1].clone()])? };
            if v.is_null() {
                map(vm, recv, h, s::remove, &a[..1])?;
            } else {
                map_put(vm, h, a[0].clone(), v.clone())?;
            }
            v
        }
        s::remove | s::removeFirstOccurrence => {
            let k = vm.key(&a[0])?;
            let at = place(vm, h, &k)?;
            let Base::Map(m, _) = &mut vm.heap.get_mut(h).base else { unreachable!() };
            at.map_or(V::Null, |i| m.remove(i).1)
        }
        s::size => V::Int(len as i32),
        s::isEmpty => V::Bool(len == 0),
        s::clear => {
            let Base::Map(m, _) = &mut vm.heap.get_mut(h).base else { unreachable!() };
            m.clear();
            V::Null
        }
        s::keySet => view(vm, View::Keys),
        s::values => view(vm, View::Values),
        s::entrySet => view(vm, View::Entries),
        s::putAll => {
            put_all(vm, h, &a[0])?;
            V::Null
        }
        s::containsValue => {
            let v = view(vm, View::Values);
            vm.call(&v, s::contains, a)?
        }
        s::forEach => {
            settle(vm, h);
            let Base::Map(m, _) = &vm.heap.get(h).base else { unreachable!() };
            let kv: Vec<(V, V)> = m.values().cloned().collect();
            for (k, v) in kv {
                vm.call(&a[0], s::accept, &[k, v])?;
            }
            V::Null
        }
        s::replaceAll => {
            let Base::Map(m, _) = &vm.heap.get(h).base else { unreachable!() };
            let kv: Vec<(V, V)> = m.values().cloned().collect();
            for (k, v) in kv {
                let v = vm.call(&a[0], s::apply, &[k.clone(), v])?;
                map_put(vm, h, k, v)?;
            }
            V::Null
        }
        s::replace => {
            if map_get(vm, h, &a[0])?.is_some() {
                map_put(vm, h, a[0].clone(), a[1].clone())?
            } else {
                V::Null
            }
        }
        s::firstKey | s::lastKey | s::firstEntry | s::lastEntry => {
            let Base::Map(m, _) = &vm.heap.get(h).base else { unreachable!() };
            let e = if matches!(name, s::firstKey | s::firstEntry) { m.first() } else { m.last() }.cloned();
            match e {
                Some((k, _)) if matches!(name, s::firstKey | s::lastKey) => k,
                Some((k, v)) => vm.alloc(c::Entry, vec![k, v], Base::None),
                None => V::Null,
            }
        }
        s::toString => {
            settle(vm, h);
            let Base::Map(m, _) = &vm.heap.get(h).base else { unreachable!() };
            let kv: Vec<(V, V)> = m.values().cloned().collect();
            let mut out = vec![];
            for (k, v) in kv {
                out.push(format!("{}={}", vm.str(&k)?, vm.str(&v)?));
            }
            V::str(format!("{{{}}}", out.join(", ")))
        }
        s::clone => {
            let o = vm.heap.get(h).clone();
            V::Obj(vm.heap.alloc(o))
        }
        _ => return missing(vm, recv, name),
    })
}

fn iter(vm: &mut Vm, h: H, name: Sym, a: &[V]) -> R<V> {
    let Base::Iter(b) = &mut vm.heap.get_mut(h).base else { unreachable!() };
    Ok(match name {
        s::hasNext => V::Bool(b.1 < b.0.len()),
        s::hasPrevious => V::Bool(b.1 > 0),
        s::next => {
            b.3 = b.1;
            b.1 += 1;
            match b.0.get(b.1 - 1).cloned() {
                Some(v) => v,
                None => return Err(vm.throw(c::NoSuchElementException, "no more")),
            }
        }
        s::previous => {
            b.1 -= 1;
            b.3 = b.1;
            b.0[b.1].clone()
        }
        s::remove => {
            let i = b.3;
            if i < b.1 {
                b.1 -= 1;
            }
            let x = b.0.remove(i);
            let V::Obj(src) = b.2 else { return Ok(V::Null) };
            if let Base::List(l) = &mut vm.heap.get_mut(src).base {
                l.remove(i);
            } else {
                let hit = V::Bool(true);
                let _ = hit;
                // An entry stands for its key.
                if let (V::Obj(e), Base::View(m, View::Entries)) = (&x, vm.heap.get(src).base.clone()) {
                    let k = vm.heap.get(*e).f.at(0);
                    vm.call(&V::Obj(m), s::remove, &[k])?;
                } else {
                    vm.call(&V::Obj(src), s::remove, &[x])?;
                }
            }
            V::Null
        }
        s::set => {
            let i = b.3;
            b.0[i] = a[0].clone();
            let src = b.2.clone();
            vm.call(&src, s::set, &[V::Int(i as i32), a[0].clone()])?;
            V::Null
        }
        s::add => {
            let i = b.1;
            b.0.insert(i, a[0].clone());
            b.1 += 1;
            let src = b.2.clone();
            vm.call(&src, s::add, &[V::Int(i as i32), a[0].clone()])?;
            V::Null
        }
        _ => return missing(vm, &V::Obj(h), name),
    })
}

fn opt(vm: &mut Vm, recv: &V, h: H, name: Sym, a: &[V]) -> R<V> {
    let v = vm.heap.get(h).f.at(0);
    let some = !v.is_null();
    Ok(match name {
        s::isPresent => V::Bool(some),
        s::isEmpty => V::Bool(!some),
        s::get | s::getAsInt | s::getAsLong | s::getAsDouble => {
            if !some {
                return Err(vm.throw(c::NoSuchElementException, "No value present"));
            }
            v
        }
        s::orElse => {
            if some {
                v
            } else {
                a[0].clone()
            }
        }
        s::orElseGet => {
            if some {
                v
            } else {
                vm.call(&a[0], s::get, &[])?
            }
        }
        s::orElseThrow => {
            if some {
                v
            } else if a.is_empty() {
                return Err(vm.throw(c::NoSuchElementException, "No value present"));
            } else {
                let e = vm.call(&a[0], s::get, &[])?;
                return Err(Exc::Throw(e));
            }
        }
        s::ifPresent => {
            if some {
                vm.call(&a[0], s::accept, &[v])?;
            }
            V::Null
        }
        s::map | s::flatMap | s::mapToObj => {
            if !some {
                return Ok(recv.clone());
            }
            let r = app(vm, &a[0], &v)?;
            if name == s::flatMap {
                r
            } else {
                optional(vm, r)
            }
        }
        s::filter => {
            if some && !test(vm, &a[0], &v)? {
                optional(vm, V::Null)
            } else {
                recv.clone()
            }
        }
        s::or => {
            if some {
                recv.clone()
            } else {
                vm.call(&a[0], s::get, &[])?
            }
        }
        s::stream => stream(vm, if some { vec![v] } else { vec![] }),
        s::toString => V::str(if some { format!("Optional[{}]", vm.str(&v)?) } else { "Optional.empty".into() }),
        _ if name.str() == "ifPresentOrElse" => {
            if some {
                vm.call(&a[0], s::accept, &[v])?
            } else {
                vm.call(&a[1], s::run, &[])?
            }
        }
        _ => return missing(vm, recv, name),
    })
}

fn total(vm: &mut Vm, l: &[V]) -> R<V> {
    let mut n = 0i64;
    let mut d = 0f64;
    let mut kind = 0;
    for x in l {
        match x {
            V::Int(x) => n += *x as i64,
            V::Long(x) => {
                n += x;
                kind = kind.max(1);
            }
            V::Dbl(x) => {
                d += x;
                kind = 2;
            }
            V::Char(x) => n += *x as i64,
            _ => return Err(vm.npe("sum")),
        }
    }
    Ok(match kind {
        0 => V::Int(n as i32),
        1 => V::Long(n),
        _ => V::Dbl(d + n as f64),
    })
}

fn stream_method(vm: &mut Vm, recv: &V, h: H, name: Sym, a: &[V]) -> R<V> {
    // `Stream.iterate` and `generate` have no end until `limit` gives one.
    if let [_, seed, f] = &vm.heap.get(h).f.to_vec()[..] {
        if name == s::limit {
            let n = vm.int(&a[0])?;
            let mut out = vec![];
            let mut x = seed.clone();
            for i in 0..n {
                if x.is_null() {
                    out.push(vm.call(f, s::get, &[])?);
                } else {
                    if i > 0 {
                        x = app(vm, f, &x)?;
                    }
                    out.push(x.clone());
                }
            }
            return Ok(stream(vm, out));
        }
        return Err(vm.fatal(format!("{name} on an endless stream")));
    }
    let Base::List(l) = &vm.heap.get(h).base else { unreachable!() };
    let l = l.to_vec();
    Ok(match name {
        s::filter | s::filterNot => {
            let mut out = vec![];
            for x in l {
                if test(vm, &a[0], &x)? {
                    out.push(x);
                }
            }
            stream(vm, out)
        }
        s::map | s::mapToInt | s::mapToObj | s::mapToLong | s::mapToDouble => {
            let mut out = Vec::with_capacity(l.len());
            for x in l {
                out.push(app(vm, &a[0], &x)?);
            }
            stream(vm, out)
        }
        s::flatMap => {
            let mut out = vec![];
            for x in l {
                let v = app(vm, &a[0], &x)?;
                if !v.is_null() {
                    out.extend(items(vm, &v)?);
                }
            }
            stream(vm, out)
        }
        s::boxed | s::sequential | s::unboxed | s::asIntStream | s::parallelStream => recv.clone(),
        _ if matches!(name.str(), "parallel" | "unordered" | "onClose") => recv.clone(),
        s::anyMatch | s::noneMatch => {
            for x in l {
                if test(vm, &a[0], &x)? {
                    return Ok(V::Bool(name == s::anyMatch));
                }
            }
            V::Bool(name == s::noneMatch)
        }
        s::allMatch => {
            for x in l {
                if !test(vm, &a[0], &x)? {
                    return Ok(V::Bool(false));
                }
            }
            V::Bool(true)
        }
        s::findFirst | s::findAny => optional(vm, l.into_iter().next().unwrap_or(V::Null)),
        s::count => V::Long(l.len() as i64),
        s::sum => total(vm, &l)?,
        s::max | s::min => {
            let cmp = a.first().cloned().unwrap_or(V::Null);
            let mut best: Option<V> = None;
            for x in l {
                best = Some(match best {
                    None => x,
                    Some(b) => {
                        let o = compare(vm, &cmp, &x, &b)?;
                        // Of equals, `max` gives the last and `min` the first.
                        if (name == s::max && o != Ordering::Less) || (name == s::min && o == Ordering::Less) {
                            x
                        } else {
                            b
                        }
                    }
                });
            }
            optional(vm, best.unwrap_or(V::Null))
        }
        s::average => {
            let v = if l.is_empty() {
                V::Null
            } else {
                let t = match total(vm, &l)? {
                    V::Int(n) => n as f64,
                    V::Long(n) => n as f64,
                    V::Dbl(n) => n,
                    _ => 0.0,
                };
                V::Dbl(t / l.len() as f64)
            };
            optional(vm, v)
        }
        _ if name.str() == "summaryStatistics" => {
            let n: Vec<i64> = l.iter().filter_map(|v| if let V::Int(n) = v { Some(*n as i64) } else { None }).collect();
            if n.len() < l.len() {
                return Err(vm.fatal("summaryStatistics of something other than ints"));
            }
            let sum: i64 = n.iter().sum();
            let least = n.iter().min().map_or(i32::MAX, |&n| n as i32);
            let most = n.iter().max().map_or(i32::MIN, |&n| n as i32);
            let mean = if n.is_empty() { 0.0 } else { sum as f64 / n.len() as f64 };
            vm.alloc(c::IntSummaryStatistics, vec![V::Long(n.len() as i64), V::Long(sum), V::Int(least), V::Int(most), V::Dbl(mean)], Base::None)
        }
        s::distinct => {
            let v = new_set(vm, l)?;
            let v = items(vm, &v)?;
            stream(vm, v)
        }
        s::sorted => {
            let mut l = l;
            sort(vm, &mut l, a.first().unwrap_or(&V::Null))?;
            stream(vm, l)
        }
        s::limit => {
            let n = vm.int(&a[0])?.max(0) as usize;
            stream(vm, l.into_iter().take(n).collect())
        }
        s::skip => {
            let n = vm.int(&a[0])?.max(0) as usize;
            stream(vm, l.into_iter().skip(n).collect())
        }
        s::peek => {
            for x in &l {
                vm.call(&a[0], s::accept, std::slice::from_ref(x))?;
            }
            recv.clone()
        }
        s::forEach | s::forEachOrdered => {
            for x in l {
                vm.call(&a[0], s::accept, &[x])?;
            }
            V::Null
        }
        s::reduce => {
            let mut it = l.into_iter();
            if a.len() == 1 {
                let Some(mut acc) = it.next() else { return Ok(optional(vm, V::Null)) };
                for x in it {
                    acc = vm.call(&a[0], s::apply, &[acc, x])?;
                }
                optional(vm, acc)
            } else {
                let mut acc = a[0].clone();
                for x in it {
                    acc = vm.call(&a[1], s::apply, &[acc, x])?;
                }
                acc
            }
        }
        s::toArray => vm.array(l),
        s::toList => vm.list(l),
        s::iterator => iterator(vm, l, V::Null),
        s::collect if a.len() == 3 => {
            let acc = vm.call(&a[0], s::get, &[])?;
            for x in l {
                vm.call(&a[1], s::accept, &[acc.clone(), x])?;
            }
            acc
        }
        s::collect => {
            let V::Fun(f) = &a[0] else { return Err(vm.fatal("not a collector")) };
            let FunK::Lib(k, held) = &f.k else { return Err(vm.fatal("not a collector")) };
            let (k, held) = (*k, held.clone());
            collect(vm, k, &held, l)?
        }
        _ if name.str() == "takeWhile" => {
            let mut out = vec![];
            for x in l {
                if !test(vm, &a[0], &x)? {
                    break;
                }
                out.push(x);
            }
            stream(vm, out)
        }
        _ if name.str() == "close" => V::Null,
        _ => return missing(vm, recv, name),
    })
}

fn collect_with(vm: &mut Vm, by: Option<&V>, l: Vec<V>) -> R<V> {
    match by {
        None => Ok(vm.list(l)),
        Some(V::Fun(f)) => {
            let FunK::Lib(k, held) = &f.k else { return Err(vm.fatal("not a collector")) };
            let (k, held) = (*k, held.clone());
            collect(vm, k, &held, l)
        }
        _ => Err(vm.fatal("not a collector")),
    }
}
fn collect(vm: &mut Vm, k: Sym, a: &[V], l: Vec<V>) -> R<V> {
    let text = |vm: &mut Vm, i: usize| a.get(i).map_or(Ok(String::new()), |v| vm.str(v));
    Ok(match k.str() {
        "toList" | "toUnmodifiableList" => vm.list(l),
        "toSet" | "toUnmodifiableSet" => {
            let v = new_set(vm, l)?;
            if let V::Obj(h) = v {
                vm.heap.get_mut(h).cls = c::HashSet;
            }
            v
        }
        "joining" => {
            let (sep, pre, post) = (text(vm, 0)?, text(vm, 1)?, text(vm, 2)?);
            V::str(format!("{pre}{}{post}", joined(vm, &l, &sep)?))
        }
        "toCollection" => {
            let v = vm.call(&a[0], s::get, &[])?;
            for x in l {
                vm.call(&v, s::add, &[x])?;
            }
            v
        }
        "toMap" => {
            let m = match a.get(3) {
                Some(f) => vm.call(f, s::get, &[])?,
                None => vm.alloc(c::HashMap, vec![], new_base(BaseKind::Map)),
            };
            let V::Obj(h) = m else { return Err(vm.fatal("not a map")) };
            for x in l {
                let key = app(vm, &a[0], &x)?;
                let mut v = app(vm, &a[1], &x)?;
                if let Some(old) = map_get(vm, h, &key)? {
                    match a.get(2) {
                        Some(f) => v = vm.call(f, s::apply, &[old, v])?,
                        None => return Err(vm.throw(c::IllegalStateException, "Duplicate key")),
                    }
                }
                map_put(vm, h, key, v)?;
            }
            m
        }
        "groupingBy" | "partitioningBy" => {
            let m = match a.len() {
                3 => vm.call(&a[1], s::get, &[])?,
                _ => vm.alloc(c::HashMap, vec![], new_base(BaseKind::Map)),
            };
            let V::Obj(h) = m else { return Err(vm.fatal("not a map")) };
            let mut groups: Vec<(V, Vec<V>)> = vec![];
            if k.str() == "partitioningBy" {
                groups = vec![(V::Bool(false), vec![]), (V::Bool(true), vec![])];
            }
            let mut at: FxHashMap<K, usize> = FxHashMap::default();
            for (i, g) in groups.iter().enumerate() {
                at.insert(vm.key(&g.0)?, i);
            }
            for x in l {
                let key = app(vm, &a[0], &x)?;
                let kk = vm.key(&key)?;
                let i = *at.entry(kk).or_insert_with(|| {
                    groups.push((key, vec![]));
                    groups.len() - 1
                });
                groups[i].1.push(x);
            }
            for (key, g) in groups {
                let v = collect_with(vm, if a.len() > 1 { a.last() } else { None }, g)?;
                map_put(vm, h, key, v)?;
            }
            m
        }
        "counting" => V::Long(l.len() as i64),
        "summingInt" | "summingLong" => {
            let mut out = vec![];
            for x in l {
                out.push(app(vm, &a[0], &x)?);
            }
            total(vm, &out)?
        }
        "mapping" | "filtering" | "flatMapping" => {
            let n = match k.str() {
                "mapping" => s::map,
                "filtering" => s::filter,
                _ => s::flatMap,
            };
            let st = stream(vm, l);
            let st = vm.call(&st, n, &a[..1])?;
            let v = items(vm, &st)?;
            collect_with(vm, a.get(1), v)?
        }
        "collectingAndThen" => {
            let v = collect_with(vm, a.first(), l)?;
            app(vm, &a[1], &v)?
        }
        "maxBy" | "minBy" => {
            let st = stream(vm, l);
            vm.call(&st, if k.str() == "maxBy" { s::max } else { s::min }, a)?
        }
        "reducing" => {
            let st = stream(vm, l);
            if a.len() == 3 {
                let st = vm.call(&st, s::map, &a[1..2])?;
                vm.call(&st, s::reduce, &[a[0].clone(), a[2].clone()])?
            } else {
                vm.call(&st, s::reduce, a)?
            }
        }
        _ => return Err(vm.fatal(format!("no collector {k}"))),
    })
}

// functions

/// Default methods of a lambda. `None` means the name is the lambda's own method.
pub fn fun_method(vm: &mut Vm, f: &Arc<Fun>, name: Sym, a: &[V]) -> R<Option<V>> {
    let me = V::Fun(f.clone());
    match name {
        s::equals => return Ok(Some(V::Bool(same(&me, &a[0])))),
        s::hashCode | s::toString | s::getClass if a.is_empty() => return Ok(Some(if name == s::toString { V::str("lambda") } else { V::Int(1) })),
        _ => {}
    }
    lib_method(vm, &me, name, a)
}
fn lib_method(vm: &mut Vm, me: &V, name: Sym, a: &[V]) -> R<Option<V>> {
    let mut held = vec![me.clone()];
    held.extend(a.iter().cloned());
    Ok(match name {
        s::negate | s::and | s::or | s::andThen => Some(V::lib(name, held)),
        _ if name.str() == "compose" => Some(V::lib(s::andThen, vec![a[0].clone(), me.clone()])),
        _ => comparator(vm, me, name, a)?,
    })
}
fn comparator(_: &mut Vm, me: &V, name: Sym, a: &[V]) -> R<Option<V>> {
    let mut held = vec![me.clone()];
    held.extend(a.iter().cloned());
    Ok(match name {
        s::reversed => Some(V::lib(name, held)),
        s::thenComparing | s::thenComparingInt => {
            if a.len() == 2 {
                return Ok(Some(V::lib(s::thenComparing, vec![me.clone(), V::lib(s::comparing, a.to_vec())])));
            }
            let two = match &a[0] {
                V::Fun(f) => match &f.k {
                    FunK::Lambda(code, _) => code.nparams == 3,
                    FunK::Lib(k, _) => !matches!(*k, s::identity),
                    FunK::Ref(_, n) | FunK::Bound(_, n) => n.str().starts_with("compare"),
                },
                _ => true,
            };
            let next = if two && name == s::thenComparing { a[0].clone() } else { V::lib(s::comparing, a.to_vec()) };
            Some(V::lib(s::thenComparing, vec![me.clone(), next]))
        }
        _ => None,
    })
}

/// Calls something the library made.
pub fn call_lib(vm: &mut Vm, k: Sym, h: &[V], a: &[V]) -> R<V> {
    Ok(match k {
        s::negate => {
            let v = vm.call(&h[0], s::test, a)?;
            V::Bool(!vm.bool(&v)?)
        }
        s::and => {
            let v = vm.call(&h[0], s::test, a)?;
            if vm.bool(&v)? {
                vm.call(&h[1], s::test, a)?
            } else {
                v
            }
        }
        s::or => {
            let v = vm.call(&h[0], s::test, a)?;
            if vm.bool(&v)? {
                v
            } else {
                vm.call(&h[1], s::test, a)?
            }
        }
        s::andThen => {
            let v = vm.call(&h[0], s::apply, a)?;
            // A consumer gives nothing, and the next one takes the same argument.
            if v.is_null() {
                vm.call(&h[1], s::apply, a)?
            } else {
                vm.call(&h[1], s::apply, &[v])?
            }
        }
        s::identity => a[0].clone(),
        s::comparing | s::comparingInt => {
            let (x, y) = (app(vm, &h[0], &a[0])?, app(vm, &h[0], &a[1])?);
            ord(compare(vm, h.get(1).unwrap_or(&V::Null), &x, &y)?)
        }
        s::reversed => ord(compare(vm, &h[0], &a[1], &a[0])?),
        s::thenComparing => match compare(vm, &h[0], &a[0], &a[1])? {
            Ordering::Equal => ord(compare(vm, &h[1], &a[0], &a[1])?),
            o => ord(o),
        },
        _ => match k.str() {
            "naturalOrder" => ord(vm.cmp(&a[0], &a[1])?),
            "reverseOrder" => ord(vm.cmp(&a[1], &a[0])?),
            "caseInsensitive" => ord(vm.str(&a[0])?.to_lowercase().cmp(&vm.str(&a[1])?.to_lowercase())),
            "nullsFirst" | "nullsLast" => {
                let last = k.str() == "nullsLast";
                match (a[0].is_null(), a[1].is_null()) {
                    (true, true) => V::Int(0),
                    (true, false) => V::Int(if last { 1 } else { -1 }),
                    (false, true) => V::Int(if last { -1 } else { 1 }),
                    _ => ord(compare(vm, &h[0], &a[0], &a[1])?),
                }
            }
            "comparingByKey" | "comparingByValue" => {
                let i = (k.str() == "comparingByValue") as usize;
                let g = |vm: &mut Vm, v: &V| vm.obj(v).map(|h| vm.heap.get(h).f.at(i));
                let (x, y) = (g(vm, &a[0])?, g(vm, &a[1])?);
                ord(compare(vm, h.first().unwrap_or(&V::Null), &x, &y)?)
            }
            "isEqual" => V::Bool(vm.eq(&h[0], &a[0])?),
            _ => return Err(vm.fatal(format!("cannot call {k}"))),
        },
    })
}

// text

fn builder(vm: &mut Vm, recv: &V, h: H, name: Sym, a: &[V]) -> R<V> {
    macro_rules! sb {
        () => {
            match &mut vm.heap.get_mut(h).base {
                Base::Sb(x) => x,
                _ => unreachable!(),
            }
        };
    }
    Ok(match name {
        s::append => {
            let t = match &a[0] {
                // `append(chars, from, to)`
                x if a.len() == 3 => {
                    let t: Vec<char> = vm.str(x)?.chars().collect();
                    t[vm.int(&a[1])? as usize..vm.int(&a[2])? as usize].iter().collect()
                }
                x => vm.str(x)?,
            };
            sb!().push_str(&t);
            recv.clone()
        }
        s::toString => V::str(sb!().to_string()),
        s::length => V::Int(sb!().chars().count() as i32),
        s::insert => {
            let i = vm.int(&a[0])? as usize;
            let t = vm.str(&a[1])?;
            let x = sb!();
            let at = x.char_indices().nth(i).map_or(x.len(), |c| c.0);
            x.insert_str(at, &t);
            recv.clone()
        }
        s::setLength => {
            let n = vm.int(&a[0])? as usize;
            let x = sb!();
            **x = x.chars().take(n).collect();
            V::Null
        }
        s::reverse => {
            let x = sb!();
            **x = x.chars().rev().collect();
            recv.clone()
        }
        s::deleteCharAt | s::delete | s::setCharAt | s::replace => {
            let mut t: Vec<char> = sb!().chars().collect();
            let i = vm.int(&a[0])? as usize;
            match name {
                s::deleteCharAt => {
                    t.remove(i);
                }
                s::setCharAt => {
                    let V::Char(ch) = a[1] else { return Err(vm.npe("setCharAt")) };
                    t[i] = ch;
                }
                _ => {
                    let j = (vm.int(&a[1])? as usize).min(t.len());
                    let with: Vec<char> = if name == s::replace { vm.str(&a[2])?.chars().collect() } else { vec![] };
                    t.splice(i..j, with);
                }
            }
            **sb!() = t.into_iter().collect();
            recv.clone()
        }
        _ => {
            let t = Arc::new(sb!().to_string());
            return string(vm, &t, name, a);
        }
    })
}

fn string(vm: &mut Vm, x: &Arc<String>, name: Sym, a: &[V]) -> R<V> {
    let arg = |vm: &mut Vm, i: usize| vm.str(&a[i]);
    let chars = |i: usize| x.char_indices().nth(i).map_or(x.len(), |c| c.0);
    let pos = |b: usize| x[..b].chars().count() as i32;
    Ok(match name {
        s::length => V::Int(if x.is_ascii() { x.len() } else { x.chars().count() } as i32),
        s::isEmpty => V::Bool(x.is_empty()),
        s::isBlank => V::Bool(x.trim().is_empty()),
        s::toString | s::trim | s::toLowerCase | s::toUpperCase => match name {
            s::toString => V::Str(x.clone()),
            s::trim => V::str(x.trim()),
            s::toLowerCase => V::str(x.to_lowercase()),
            _ => V::str(x.to_uppercase()),
        },
        s::equalsIgnoreCase => match &a[0] {
            V::Str(y) => V::Bool(x.to_lowercase() == y.to_lowercase()),
            _ => V::Bool(false),
        },
        s::contains => V::Bool(x.contains(&arg(vm, 0)?)),
        s::startsWith => {
            let t = arg(vm, 0)?;
            V::Bool(if a.len() == 2 { x[chars(vm.int(&a[1])? as usize)..].starts_with(&t) } else { x.starts_with(&t) })
        }
        s::endsWith => V::Bool(x.ends_with(&arg(vm, 0)?)),
        s::indexOf => {
            let t = arg(vm, 0)?;
            let from = if a.len() == 2 { chars(vm.int(&a[1])?.max(0) as usize) } else { 0 };
            V::Int(x[from..].find(&t).map_or(-1, |i| pos(from + i)))
        }
        s::lastIndexOf => {
            let t = arg(vm, 0)?;
            V::Int(x.rfind(&t).map_or(-1, pos))
        }
        s::charAt => {
            let i = vm.int(&a[0])?;
            match x.chars().nth(i.max(0) as usize) {
                Some(ch) => V::Char(ch),
                None => return Err(vm.throw(c::IndexOutOfBoundsException, format!("String index out of range: {i}"))),
            }
        }
        s::substring => {
            let n = x.chars().count() as i32;
            let i = vm.int(&a[0])?;
            let j = if a.len() == 2 { vm.int(&a[1])? } else { n };
            if i < 0 || j < i || j > n {
                return Err(vm.throw(c::IndexOutOfBoundsException, format!("begin {i}, end {j}, length {n}")));
            }
            V::str(&x[chars(i as usize)..chars(j as usize)])
        }
        s::replace => {
            let (f, t) = (arg(vm, 0)?, arg(vm, 1)?);
            V::str(x.replace(&f, &t))
        }
        s::replaceAll | s::replaceFirst => {
            let re = regex(vm, &a[0])?;
            let t = arg(vm, 1)?;
            let t = replacement(&t);
            V::str(if name == s::replaceAll { re.replace_all(x, t.as_str()) } else { re.replacen(x, 1, t.as_str()) })
        }
        s::matches => {
            let t = format!("^(?:{})$", arg(vm, 0)?);
            V::Bool(regex(vm, &V::str(t))?.is_match(x))
        }
        s::split => {
            let limit = if a.len() == 2 { vm.int(&a[1])? } else { 0 };
            split(vm, x, &a[0], limit)?
        }
        _ if name.str() == "contentEquals" => V::Bool(arg(vm, 0)? == **x),
        s::toCharArray => {
            let v = x.chars().map(V::Char).collect();
            vm.array(v)
        }
        s::chars => {
            let v = x.chars().map(|c| V::Int(c as i32)).collect();
            stream(vm, v)
        }
        s::concat => V::str(format!("{x}{}", arg(vm, 0)?)),
        s::compareTo => ord(vm.cmp(&V::Str(x.clone()), &a[0])?),
        s::compareToIgnoreCase => ord(x.to_lowercase().cmp(&arg(vm, 0)?.to_lowercase())),
        s::format => V::str(format(vm, x, a)?),
        _ => match name.str() {
            "intern" => V::Str(x.clone()),
            "codePointAt" => V::Int(x.chars().nth(vm.int(&a[0])? as usize).unwrap_or('\0') as i32),
            "getBytes" => {
                let v = x.bytes().map(|b| V::Int(b as i8 as i32)).collect();
                vm.array(v)
            }
            "repeat" => V::str(x.repeat(vm.int(&a[0])?.max(0) as usize)),
            "strip" => V::str(x.trim()),
            _ => return missing(vm, &V::Str(x.clone()), name),
        },
    })
}

fn replacement(t: &str) -> String {
    // Java writes $1 and escapes with a backslash; the regex crate wants ${1} and $$.
    let mut out = String::new();
    let mut it = t.chars().peekable();
    while let Some(ch) = it.next() {
        match ch {
            '\\' => {
                if let Some(n) = it.next() {
                    out.push(n);
                    if n == '$' {
                        out.push('$');
                    }
                }
            }
            '$' => {
                let mut d = String::new();
                while it.peek().is_some_and(|x| x.is_ascii_digit()) {
                    d.push(it.next().unwrap());
                }
                out += &format!("${{{d}}}");
            }
            ch => out.push(ch),
        }
    }
    out
}

fn regex(vm: &mut Vm, p: &V) -> R<regex::Regex> {
    thread_local!(static CACHE: std::cell::RefCell<FxHashMap<String, regex::Regex>> = Default::default());
    let t = vm.str(p)?;
    if let Some(r) = CACHE.with(|c| c.borrow().get(&t).cloned()) {
        return Ok(r);
    }
    match regex::Regex::new(&t) {
        Ok(r) => {
            CACHE.with(|c| c.borrow_mut().insert(t, r.clone()));
            Ok(r)
        }
        Err(e) => Err(vm.fatal(format!("pattern {t:?}: {e}"))),
    }
}
fn split(vm: &mut Vm, x: &str, by: &V, limit: i32) -> R<V> {
    let t = vm.str(by)?;
    let plain = t.chars().all(|ch| !"\\[](){}.*+?^$|".contains(ch));
    let mut v: Vec<String> = if t.is_empty() {
        x.chars().map(|c| c.to_string()).collect()
    } else if plain && limit <= 0 {
        x.split(t.as_str()).map(String::from).collect()
    } else {
        let re = regex(vm, by)?;
        if limit > 0 { re.splitn(x, limit as usize).map(String::from).collect() } else { re.split(x).map(String::from).collect() }
    };
    if limit == 0 {
        let whole = v.len() == 1;
        while !whole && v.last().is_some_and(|x| x.is_empty()) {
            v.pop();
        }
    }
    let v = v.into_iter().map(V::str).collect();
    Ok(vm.array(v))
}
fn pattern(vm: &mut Vm, h: H, name: Sym, a: &[V]) -> R<V> {
    let p = vm.heap.get(h).f.at(0);
    Ok(match name.str() {
        // Pattern, text, where the next search starts, and the groups of the last match.
        "matcher" => {
            let t = V::str(vm.str(&a[0])?);
            vm.alloc(c::Matcher, vec![p, t, V::Int(0), V::Null], Base::None)
        }
        "pattern" | "toString" => p,
        "split" => {
            let x = vm.str(&a[0])?;
            split(vm, &x, &p, 0)?
        }
        _ => return missing(vm, &V::Obj(h), name),
    })
}
fn matcher(vm: &mut Vm, h: H, name: Sym, a: &[V]) -> R<V> {
    let f = vm.heap.get(h).f.to_vec();
    let V::Str(t) = &f[1] else { unreachable!() };
    Ok(match name.str() {
        "find" | "matches" => {
            let whole = name.str() == "matches";
            let p = if whole { V::str(format!("^(?:{})$", vm.str(&f[0])?)) } else { f[0].clone() };
            let re = regex(vm, &p)?;
            let from = if whole { 0 } else { vm.int(&f[2])? as usize };
            if from > t.len() {
                return Ok(V::Bool(false));
            }
            let Some(m) = re.captures_at(t, from) else { return Ok(V::Bool(false)) };
            let g: Vec<V> = m.iter().map(|x| x.map_or(V::Null, |x| V::str(x.as_str()))).collect();
            let all = m.get(0).unwrap();
            let end = if all.end() == all.start() { all.end() + 1 } else { all.end() };
            let g = vm.list(g);
            let o = &mut vm.heap.get_mut(h).f;
            o.set(2, V::Int(end as i32));
            o.set(3, g);
            V::Bool(true)
        }
        "group" => {
            let i = if a.is_empty() { 0 } else { vm.int(&a[0])? };
            vm.call(&f[3], s::get, &[V::Int(i)])?
        }
        "groupCount" => {
            let n = vm.call(&f[3], s::size, &[])?;
            V::Int(vm.int(&n)? - 1)
        }
        "replaceAll" => {
            let args = [f[0].clone(), a[0].clone()];
            string(vm, t, s::replaceAll, &args)?
        }
        _ => return missing(vm, &V::Obj(h), name),
    })
}

/// `String.format`
fn format(vm: &mut Vm, f: &str, a: &[V]) -> R<String> {
    let mut out = String::new();
    let mut it = f.chars().peekable();
    let mut next = 0;
    while let Some(ch) = it.next() {
        if ch != '%' {
            out.push(ch);
            continue;
        }
        let mut spec = String::new();
        while it.peek().is_some_and(|x| !x.is_ascii_alphabetic() && *x != '%') {
            spec.push(it.next().unwrap());
        }
        let Some(k) = it.next() else { break };
        if k == '%' {
            out.push('%');
            continue;
        }
        if k == 'n' {
            out.push('\n');
            continue;
        }
        let i = match spec.split_once('$') {
            Some((n, rest)) => {
                let n: usize = n.parse().unwrap_or(1);
                spec = rest.to_string();
                n - 1
            }
            None => {
                next += 1;
                next - 1
            }
        };
        let v = a.get(i).cloned().unwrap_or(V::Null);
        let (left, zero, comma, plus) = (spec.contains('-'), spec.trim_start_matches(['-', ',', '+']).starts_with('0'), spec.contains(','), spec.contains('+'));
        let digits = spec.trim_start_matches(['-', ',', '+', '0']);
        let (w, p) = digits.split_once('.').unwrap_or((digits, ""));
        let width: usize = w.parse().unwrap_or(0);
        let mut t = match k {
            'd' => {
                let mut t = vm.str(&v)?;
                if comma {
                    let neg = t.starts_with('-');
                    let d: Vec<char> = t.trim_start_matches('-').chars().collect();
                    t = d.iter().enumerate().fold(String::new(), |mut s, (i, c)| {
                        if i > 0 && (d.len() - i) % 3 == 0 {
                            s.push(',');
                        }
                        s.push(*c);
                        s
                    });
                    if neg {
                        t.insert(0, '-');
                    }
                }
                if plus && !t.starts_with('-') {
                    t.insert(0, '+');
                }
                t
            }
            'f' => {
                let x = match v {
                    V::Dbl(x) => x,
                    V::Int(x) => x as f64,
                    V::Long(x) => x as f64,
                    _ => 0.0,
                };
                format!("{x:.*}", p.parse().unwrap_or(6))
            }
            'x' | 'X' => {
                let n = vm.int(&v)?;
                if k == 'x' { format!("{n:x}") } else { format!("{n:X}") }
            }
            _ => vm.str(&v)?,
        };
        let n = t.chars().count();
        if n < width {
            let pad = if zero && !left { "0" } else { " " }.repeat(width - n);
            t = if left { t + &pad } else { pad + &t };
        }
        out += &t;
    }
    Ok(out)
}

// static methods

/// JUnit's assertions. A message comes first in version 4 and last in version 5.
/// JUnit 4 puts the message first and JUnit 5 last.
fn junit(vm: &mut Vm, five: bool, n: &str, a: &[V]) -> R<V> {
    let num = |v: &V| match v {
        V::Int(n) => Some(*n as f64),
        V::Long(n) => Some(*n as f64),
        V::Dbl(n) => Some(*n),
        _ => None,
    };
    let takes = match n {
        "fail" => 0,
        "assertTrue" | "assertFalse" | "assertNull" | "assertNotNull" => 1,
        "assertEquals" | "assertNotEquals" | "assertSame" | "assertNotSame" | "assertThrows" | "assertArrayEquals" => 2,
        _ => return Err(vm.fatal(format!("no assertion {n}"))),
    };
    // `assertEquals(1.0, x, 0.01)`
    let near = takes == 2 && a.len() > 2 && a[a.len() - 3..].iter().all(|x| num(x).is_some());
    let extra = a.len() - takes - near as usize;
    let first = extra > 0 && !five && (takes == 0 || takes == 1 && matches!(a[1], V::Bool(_)) || takes == 1 && n.contains("Null") || takes == 2 && matches!(a[0], V::Str(_)));
    let (msg, x) = if extra == 0 { (None, a) } else if first { (Some(&a[0]), &a[1..]) } else { (a.last(), &a[..a.len() - 1]) };
    let eq = |vm: &mut Vm| -> R<bool> {
        Ok(match (num(&x[0]), num(&x[1])) {
            (Some(p), Some(q)) => (p - q).abs() <= if near { num(&x[2]).unwrap() } else { 0.0 },
            _ if n == "assertArrayEquals" => {
                let (p, q) = (items(vm, &x[0])?, items(vm, &x[1])?);
                let mut ok = p.len() == q.len();
                for (p, q) in p.iter().zip(&q) {
                    ok = ok && vm.eq(p, q)?;
                }
                ok
            }
            _ => vm.eq(&x[0], &x[1])?,
        })
    };
    let ok = match n {
        "fail" => false,
        "assertTrue" => x[0].truthy(),
        "assertFalse" => !x[0].truthy(),
        "assertNull" => x[0].is_null(),
        "assertNotNull" => !x[0].is_null(),
        "assertSame" => same(&x[0], &x[1]),
        "assertNotSame" => !same(&x[0], &x[1]),
        "assertNotEquals" => !eq(vm)?,
        "assertThrows" => match vm.call_str(&x[1], "execute", &[]) {
            Ok(_) => false,
            Err(Exc::Throw(e)) => {
                let V::Class(c) = x[0] else { return Err(vm.fatal("assertThrows")) };
                if vm.is_a(&e, c)? {
                    return Ok(e);
                }
                return Err(Exc::Throw(e));
            }
            Err(e) => return Err(e),
        },
        _ => eq(vm)?,
    };
    if ok {
        return Ok(V::Null);
    }
    let mut out = match msg {
        Some(m) => vm.str(m)?,
        None => String::new(),
    };
    if takes == 2 && n != "assertThrows" {
        out += &format!(" expected:<{}> but was:<{}>", vm.str(&x[0])?, vm.str(&x[1])?);
    } else if out.is_empty() {
        out = n.into();
    }
    let text = matches!((x.first(), x.get(1)), (Some(V::Str(_)), Some(V::Str(_)))) && n == "assertEquals";
    Err(vm.throw(if text { c::ComparisonFailure } else { c::AssertionError }, out))
}

pub fn call_static(vm: &mut Vm, cls: Cls, name: Sym, a: &[V]) -> R<V> {
    let n = name.str();
    let spread = |vm: &mut Vm, a: &[V]| -> R<Vec<V>> {
        // `of(array)` hands over the array's items.
        if let [V::Obj(h)] = a {
            if vm.heap.get(*h).cls == c::Array {
                return items(vm, &a[0]);
            }
        }
        Ok(a.to_vec())
    };
    Ok(match (cls, n) {
        (c::Assert | c::Assertions | c::TestCase, _) => return junit(vm, cls == c::Assertions, n, a),
        (c::Math, _) => {
            let int = a.iter().all(|x| matches!(x, V::Int(_)));
            let long = a.iter().all(|x| matches!(x, V::Int(_) | V::Long(_)));
            let w = |v: &V| match v {
                V::Int(n) => *n as f64,
                V::Long(n) => *n as f64,
                V::Dbl(n) => *n,
                _ => 0.0,
            };
            let i = |v: &V| match v {
                V::Int(n) => *n as i64,
                V::Long(n) => *n,
                _ => 0,
            };
            if a.iter().any(|x| x.is_null()) {
                return Err(vm.npe("Math"));
            }
            match n {
                "max" | "min" | "abs" | "addExact" | "multiplyExact" | "subtractExact" | "floorDiv" | "floorMod" if long => {
                    let (x, y) = (i(&a[0]), a.get(1).map_or(0, i));
                    let r = match n {
                        "max" => x.max(y),
                        "min" => x.min(y),
                        "abs" => x.abs(),
                        "floorDiv" => x.div_euclid(y),
                        "floorMod" => x.rem_euclid(y),
                        _ => {
                            let r = match n {
                                "addExact" => x.checked_add(y),
                                "subtractExact" => x.checked_sub(y),
                                _ => x.checked_mul(y),
                            };
                            match r.filter(|r| !int || i32::try_from(*r).is_ok()) {
                                Some(r) => r,
                                None => return Err(vm.throw(c::ArithmeticException, "overflow")),
                            }
                        }
                    };
                    if int { V::Int(r as i32) } else { V::Long(r) }
                }
                "max" => V::Dbl(w(&a[0]).max(w(&a[1]))),
                "min" => V::Dbl(w(&a[0]).min(w(&a[1]))),
                "abs" => V::Dbl(w(&a[0]).abs()),
                "ceil" => V::Dbl(w(&a[0]).ceil()),
                "floor" => V::Dbl(w(&a[0]).floor()),
                "sqrt" => V::Dbl(w(&a[0]).sqrt()),
                "pow" => V::Dbl(w(&a[0]).powf(w(&a[1]))),
                "round" => V::Long((w(&a[0]) + 0.5).floor() as i64),
                "log" => V::Dbl(w(&a[0]).ln()),
                "random" => V::Dbl((vm.heap.random() >> 11) as f64 / (1u64 << 53) as f64),
                "toIntExact" => V::Int(i(&a[0]) as i32),
                "signum" => V::Dbl(w(&a[0]).signum()),
                _ => return Err(vm.fatal(format!("no Math.{n}"))),
            }
        }
        (c::Objects, "equals" | "equal") => V::Bool(vm.eq(&a[0], &a[1])?),
        (c::Objects, "isNull") => V::Bool(a[0].is_null()),
        (c::Objects, "nonNull") => V::Bool(!a[0].is_null()),
        (c::Objects, "requireNonNull") => {
            if a[0].is_null() {
                return Err(vm.npe("requireNonNull"));
            }
            a[0].clone()
        }
        (c::Objects, "requireNonNullElse") => if a[0].is_null() { a[1].clone() } else { a[0].clone() },
        (c::Objects, "hash" | "hashCode") | (c::Arrays, "hashCode") => {
            let v = spread(vm, a)?;
            let l = vm.list(v);
            vm.call(&l, s::hashCode, &[])?
        }
        (c::Objects | c::String, "toString" | "valueOf") if !a.is_empty() => {
            if let (true, V::Obj(h)) = (a.len() == 1, &a[0]) {
                if vm.heap.get(*h).cls == c::Array {
                    let v = items(vm, &a[0])?;
                    return Ok(V::str(joined(vm, &v, "")?));
                }
            }
            V::str(vm.str(&a[0])?)
        }
        (c::String, "format") => {
            let skip = !matches!(a[0], V::Str(_)) as usize;
            let f = vm.str(&a[skip])?;
            let rest = spread(vm, &a[skip + 1..])?;
            V::str(format(vm, &f, &rest)?)
        }
        (c::String, "join") => {
            let sep = vm.str(&a[0])?;
            let v = match &a[1..] {
                [x @ V::Obj(_)] => items(vm, x)?,
                v => v.to_vec(),
            };
            V::str(joined(vm, &v, &sep)?)
        }
        (c::Integer | c::Long, "parseInt" | "valueOf" | "parseLong") => match &a[0] {
            V::Str(x) => match x.trim().parse::<i64>() {
                Ok(v) if cls == c::Integer => V::Int(v as i32),
                Ok(v) => V::Long(v),
                Err(_) => return Err(vm.throw(c::NumberFormatException, format!("For input string: \"{x}\""))),
            },
            V::Null => return Err(vm.throw(c::NumberFormatException, "null")),
            v => v.clone(),
        },
        (c::Integer | c::Long | c::Double | c::Boolean, "compare") => ord(vm.cmp(&a[0], &a[1])?),
        (c::Integer | c::Long | c::Double, "sum") => total(vm, a)?,
        (c::Long | c::Integer | c::Double | c::Boolean | c::String, "hashCode") => vm.call(&a[0], s::hashCode, &[])?,
        (c::Integer | c::Long | c::Double, "max" | "min") => return call_static(vm, c::Math, name, a),
        (c::Integer | c::Long | c::Double | c::Boolean | c::Character, "toString") => V::str(vm.str(&a[0])?),
        (c::Integer, "toHexString") => V::str(format!("{:x}", vm.int(&a[0])?)),
        (c::Integer, "signum") => V::Int(vm.int(&a[0])?.signum()),
        (c::Integer, "bitCount") => V::Int(vm.int(&a[0])?.count_ones() as i32),
        (c::Double | c::Float, "parseDouble" | "valueOf" | "parseFloat") => match &a[0] {
            V::Str(x) => V::Dbl(x.trim().parse().unwrap_or(0.0)),
            V::Int(n) => V::Dbl(*n as f64),
            v => v.clone(),
        },
        (c::Boolean, "parseBoolean" | "valueOf") => match &a[0] {
            V::Str(x) => V::Bool(x.eq_ignore_ascii_case("true")),
            v => v.clone(),
        },
        (c::Boolean, "logicalAnd") => V::Bool(a[0].truthy() && a[1].truthy()),
        (c::Boolean, "logicalOr") => V::Bool(a[0].truthy() || a[1].truthy()),
        (c::Character, _) => {
            let ch = match a[0] {
                V::Char(x) => x,
                V::Int(x) => char::from_u32(x as u32).unwrap_or('\0'),
                _ => return Err(vm.npe("Character")),
            };
            match n {
                "isDigit" => V::Bool(ch.is_numeric()),
                "isLetter" | "isAlphabetic" => V::Bool(ch.is_alphabetic()),
                "isLetterOrDigit" => V::Bool(ch.is_alphanumeric()),
                "isWhitespace" | "isSpaceChar" => V::Bool(ch.is_whitespace()),
                "isUpperCase" => V::Bool(ch.is_uppercase()),
                "isLowerCase" => V::Bool(ch.is_lowercase()),
                "toUpperCase" => V::Char(ch.to_uppercase().next().unwrap()),
                "toLowerCase" => V::Char(ch.to_lowercase().next().unwrap()),
                "getNumericValue" => V::Int(ch.to_digit(36).map_or(-1, |d| d as i32)),
                "valueOf" => V::Char(ch),
                "toString" => V::str(ch.to_string()),
                _ => return Err(vm.fatal(format!("no Character.{n}"))),
            }
        }
        (c::UUID, "randomUUID") => vm.uuid(),
        (c::UUID, "fromString") => {
            let t = vm.str(&a[0])?;
            match vm.id_parse(&t).or_else(|| uuid_parse(&t)) {
                Some(x) => V::Id(x),
                None => return Err(vm.throw(c::IllegalArgumentException, format!("Invalid UUID string: {t}"))),
            }
        }
        (c::UUID, "nameUUIDFromBytes") => {
            let mut b = vec![];
            for x in items(vm, &a[0])? {
                b.push(vm.int(&x)? as u8);
            }
            V::Id(uuid_named(&b))
        }
        (c::Optional | c::OptionalInt, "of" | "ofNullable") => optional(vm, a[0].clone()),
        (c::Optional | c::OptionalInt, "empty") => optional(vm, V::Null),
        (c::Stream | c::IntStream | c::Arrays, "of" | "stream") => {
            let v = spread(vm, &a[..if cls == c::Arrays { 1 } else { a.len() }])?;
            let v = if cls == c::Arrays && a.len() == 3 { v[vm.int(&a[1])? as usize..vm.int(&a[2])? as usize].to_vec() } else { v };
            stream(vm, v)
        }
        (c::Stream | c::IntStream, "empty") => stream(vm, vec![]),
        (c::Stream, "concat") => {
            let mut v = items(vm, &a[0])?;
            v.extend(items(vm, &a[1])?);
            stream(vm, v)
        }
        (c::Stream | c::IntStream, "iterate") => vm.alloc(c::Stream, vec![V::Bool(true), a[0].clone(), a[1].clone()], Base::List(Thin::new())),
        (c::Stream | c::IntStream, "generate") => vm.alloc(c::Stream, vec![V::Bool(true), V::Null, a[0].clone()], Base::List(Thin::new())),
        (c::IntStream, "range" | "rangeClosed") => {
            let (x, y) = (vm.int(&a[0])?, vm.int(&a[1])? + (n == "rangeClosed") as i32);
            stream(vm, (x..y).map(V::Int).collect())
        }
        (c::Function | c::UnaryOperator | c::Functions, "identity") => V::lib(name, vec![]),
        (c::Predicate, "isEqual") => V::lib(name, a.to_vec()),
        (c::Predicate, "not") => V::lib(s::negate, a.to_vec()),
        (c::Comparator, "comparing" | "comparingInt" | "comparingLong" | "comparingDouble") => V::lib(s::comparing, a.to_vec()),
        (c::Comparator, _) => V::lib(name, a.to_vec()),
        (c::Entry, _) => V::lib(name, a.to_vec()),
        (c::Collectors, _) => V::lib(name, a.to_vec()),
        (c::Collections, _) => return collections(vm, n, a),
        (c::Arrays, "asList") => {
            let v = spread(vm, a)?;
            vm.list(v)
        }
        (c::Arrays, "sort") => {
            let V::Obj(h) = a[0] else { return Err(vm.npe("sort")) };
            let mut v = items(vm, &a[0])?;
            sort(vm, &mut v, a.get(1).unwrap_or(&V::Null))?;
            vm.heap.get_mut(h).base = Base::List(v.into());
            V::Null
        }
        (c::Arrays, "copyOf" | "copyOfRange") => {
            let v = items(vm, &a[0])?;
            let (i, j) = if n == "copyOf" { (0, vm.int(&a[1])?) } else { (vm.int(&a[1])?, vm.int(&a[2])?) };
            let v = (i..j).map(|i| v.get(i as usize).cloned().unwrap_or(V::Null)).collect();
            vm.array(v)
        }
        (c::Arrays, "fill") => {
            let V::Obj(h) = a[0] else { return Err(vm.npe("fill")) };
            if let Base::List(l) = &mut vm.heap.get_mut(h).base {
                l.iter_mut().for_each(|x| *x = a[1].clone());
            }
            V::Null
        }
        (c::Arrays, "binarySearch") => {
            let v = items(vm, &a[0])?;
            let mut at = -(v.len() as i32) - 1;
            for (i, x) in v.iter().enumerate() {
                match vm.cmp(x, &a[1])? {
                    Ordering::Less => {}
                    Ordering::Equal => at = i as i32,
                    Ordering::Greater => at = -(i as i32) - 1,
                }
                if at != -(v.len() as i32) - 1 {
                    break;
                }
            }
            V::Int(at)
        }
        (c::Arrays, "toString") => {
            let v = items(vm, &a[0])?;
            V::str(format!("[{}]", joined(vm, &v, ", ")?))
        }
        (c::Arrays, "equals") => {
            let (x, y) = (items(vm, &a[0])?, items(vm, &a[1])?);
            let (x, y) = (vm.list(x), vm.list(y));
            V::Bool(vm.eq(&x, &y)?)
        }
        (c::EnumSet, _) => {
            let v = match n {
                "noneOf" => vec![],
                "copyOf" => items(vm, &a[0])?,
                "allOf" => {
                    let V::Class(k) = a[0] else { return Err(vm.npe("allOf")) };
                    (0..vm.class(k).consts.len()).map(|i| V::Enum(k, i as u16)).collect()
                }
                "range" => {
                    let (V::Enum(k, i), V::Enum(_, j)) = (&a[0], &a[1]) else { return Err(vm.npe("range")) };
                    (*i..=*j).map(|x| V::Enum(*k, x)).collect()
                }
                "complementOf" => {
                    let v = items(vm, &a[0])?;
                    let Some(V::Enum(k, _)) = v.first() else { return Err(vm.fatal("complementOf an empty set")) };
                    (0..vm.class(*k).consts.len()).map(|i| V::Enum(*k, i as u16)).filter(|x| !v.iter().any(|y| same(x, y))).collect()
                }
                _ => {
                    let mut out = vec![];
                    for x in a {
                        match x {
                            V::Obj(_) => out.extend(items(vm, x)?),
                            x => out.push(x.clone()),
                        }
                    }
                    out
                }
            };
            let set = vm.alloc(c::EnumSet, vec![], new_base(BaseKind::SortedSet));
            for x in v {
                vm.call(&set, s::add, &[x])?;
            }
            set
        }
        (c::List | c::ImmutableList, "of" | "copyOf") => {
            let v = if n == "copyOf" { items(vm, &a[0])? } else { spread(vm, a)? };
            vm.list(v)
        }
        (c::Set, "of" | "copyOf") => {
            let v = if n == "copyOf" { items(vm, &a[0])? } else { spread(vm, a)? };
            new_set(vm, v)?
        }
        (c::ImmutableMap, "builder") => vm.alloc(c::ImmutableMap, vec![], new_base(BaseKind::Map)),
        (c::Map | c::ImmutableMap, "of" | "copyOf") => {
            let m = vm.alloc(c::LinkedHashMap, vec![], new_base(BaseKind::Map));
            let V::Obj(h) = m else { unreachable!() };
            if n == "copyOf" {
                put_all(vm, h, &a[0])?;
            } else {
                for kv in a.chunks(2) {
                    map_put(vm, h, kv[0].clone(), kv[1].clone())?;
                }
            }
            m
        }
        (c::System, "currentTimeMillis" | "nanoTime") => V::Long(0),
        (c::LocalTime, "now") => vm.alloc(c::LocalTime, vec![V::Int(vm.hour)], Base::None),
        (c::System, "identityHashCode") => match &a[0] {
            V::Obj(h) => V::Int(h.0 as i32),
            v => vm.call(v, s::hashCode, &[])?,
        },
        (c::System, "arraycopy") => {
            let src = items(vm, &a[0])?;
            let (i, j, n) = (vm.int(&a[1])? as usize, vm.int(&a[3])? as usize, vm.int(&a[4])? as usize);
            let V::Obj(h) = a[2] else { return Err(vm.npe("arraycopy")) };
            if let Base::List(l) = &mut vm.heap.get_mut(h).base {
                l[j..j + n].clone_from_slice(&src[i..i + n]);
            }
            V::Null
        }
        (c::System, "getProperty" | "getenv" | "gc" | "lineSeparator" | "setProperty") => if n == "lineSeparator" { V::str("\n") } else { a.get(1).cloned().unwrap_or(V::Null) },
        (c::Logger | c::LogManager, _) => vm.alloc(c::Logger, vec![], Base::None),
        (c::Thread, "currentThread") => vm.alloc(c::Thread, vec![], Base::None),
        (c::Thread, _) => V::Null,
        (c::Runtime, "getRuntime") => vm.alloc(c::Runtime, vec![], Base::None),
        (c::Calendar | c::GregorianCalendar, "getInstance") => vm.alloc(c::GregorianCalendar, vec![V::Long(today())], Base::None),
        (c::ThreadLocalRandom, "current") => vm.alloc(c::Random, vec![], Base::None),
        (c::ThreadLocal, "withInitial") => vm.alloc(c::ThreadLocal, vec![a[0].clone()], Base::None),
        (c::Pattern, "compile") => {
            let t = vm.str(&a[0])?;
            let t = if a.len() > 1 { format!("(?i){t}") } else { t };
            vm.alloc(c::Pattern, vec![V::str(t)], Base::None)
        }
        (c::Pattern, "matches") => {
            let t = Arc::new(vm.str(&a[1])?);
            string(vm, &t, s::matches, &a[..1])?
        }
        (c::Pattern, "quote") => V::str(regex::escape(&vm.str(&a[0])?)),
        (c::URLEncoder, _) => {
            let mut out = String::new();
            for b in vm.str(&a[0])?.bytes() {
                match b {
                    b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'*' | b'_' => out.push(b as char),
                    b' ' => out.push('+'),
                    b => out.push_str(&format!("%{b:02X}")),
                }
            }
            V::str(out)
        }
        (c::URLDecoder, _) => {
            let t = vm.str(&a[0])?.into_bytes();
            let (mut out, mut i) = (vec![], 0);
            while i < t.len() {
                let hex = (t[i] == b'%').then(|| t.get(i + 1..i + 3)).flatten().and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
                match hex {
                    Some(b) => {
                        out.push(b);
                        i += 2;
                    }
                    None => out.push(if t[i] == b'+' { b' ' } else { t[i] }),
                }
                i += 1;
            }
            V::str(String::from_utf8_lossy(&out).into_owned())
        }
        (c::Sets, "union") => {
            let mut v = items(vm, &a[0])?;
            v.extend(items(vm, &a[1])?);
            new_set(vm, v)?
        }
        (c::Sets, "difference" | "intersection") => {
            let mut v = vec![];
            for x in items(vm, &a[0])? {
                if vm.call(&a[1], s::contains, &[x.clone()])?.truthy() == (n == "intersection") {
                    v.push(x);
                }
            }
            new_set(vm, v)?
        }
        (c::Preconditions, "checkState" | "checkArgument") => {
            if !a[0].truthy() {
                let what = match a.get(1) {
                    Some(x) => vm.str(x)?,
                    None => String::new(),
                };
                return Err(vm.throw(if n == "checkState" { c::IllegalStateException } else { c::IllegalArgumentException }, &what));
            }
            V::Null
        }
        (c::Preconditions, "checkNotNull") => a[0].clone(),
        (c::Iterables, "getOnlyElement") => items(vm, &a[0])?.first().cloned().unwrap_or(V::Null),
        (c::Class, "forName") => {
            let t = vm.str(&a[0])?;
            match vm.prog.find(intern(&t)) {
                Some(k) => V::Class(k),
                None => return Err(vm.throw(c::ClassNotFoundException, t)),
            }
        }
        _ => {
            let k = vm.prog.name(cls);
            return Err(vm.fatal(format!("no static method {k}.{n}")));
        }
    })
}

fn collections(vm: &mut Vm, n: &str, a: &[V]) -> R<V> {
    Ok(match n {
        "emptyList" => vm.list(vec![]),
        "emptySet" => new_set(vm, vec![])?,
        "emptyMap" => vm.alloc(c::LinkedHashMap, vec![], new_base(BaseKind::Map)),
        "emptyIterator" => iterator(vm, vec![], V::Null),
        "singletonList" => vm.list(vec![a[0].clone()]),
        "singleton" => new_set(vm, vec![a[0].clone()])?,
        "singletonMap" => {
            let m = vm.alloc(c::LinkedHashMap, vec![], new_base(BaseKind::Map));
            vm.call(&m, s::put, a)?;
            m
        }
        // The originals: a view of them is all these promise.
        _ if n.starts_with("unmodifiable") || n.starts_with("synchronized") => a[0].clone(),
        "sort" => vm.call(&a[0], s::sort, &[a.get(1).cloned().unwrap_or(V::Null)])?,
        "reverse" | "shuffle" => {
            let V::Obj(h) = a[0] else { return Err(vm.npe(n)) };
            let mut v = items(vm, &a[0])?;
            if n == "reverse" {
                v.reverse();
            } else {
                for i in (1..v.len()).rev() {
                    let j = (vm.heap.random() % (i as u64 + 1)) as usize;
                    v.swap(i, j);
                }
            }
            vm.heap.get_mut(h).base = Base::List(v.into());
            V::Null
        }
        "swap" => {
            let V::Obj(h) = a[0] else { return Err(vm.npe(n)) };
            let (i, j) = (vm.int(&a[1])? as usize, vm.int(&a[2])? as usize);
            if let Base::List(l) = &mut vm.heap.get_mut(h).base {
                l.swap(i, j);
            }
            V::Null
        }
        "max" | "min" => {
            let v = items(vm, &a[0])?;
            let st = stream(vm, v);
            let o = vm.call(&st, if n == "max" { s::max } else { s::min }, &a[1..])?;
            vm.call(&o, s::get, &[])?
        }
        "frequency" => {
            let mut k = 0;
            for x in items(vm, &a[0])? {
                k += vm.eq(&a[1], &x)? as i32;
            }
            V::Int(k)
        }
        "addAll" => {
            let mut any = false;
            let rest = match &a[1..] {
                [V::Obj(h)] if vm.heap.get(*h).cls == c::Array => items(vm, &a[1])?,
                r => r.to_vec(),
            };
            for x in rest {
                any |= vm.call(&a[0], s::add, &[x])?.truthy();
            }
            V::Bool(any)
        }
        "disjoint" => {
            let v = items(vm, &a[0])?;
            for x in items(vm, &a[1])? {
                if find(vm, &v, &x)?.is_some() {
                    return Ok(V::Bool(false));
                }
            }
            V::Bool(true)
        }
        "nCopies" => {
            let k = vm.int(&a[0])?.max(0) as usize;
            vm.list(vec![a[1].clone(); k])
        }
        "reverseOrder" => {
            if a.is_empty() {
                V::lib(intern("reverseOrder"), vec![])
            } else {
                V::lib(s::reversed, a.to_vec())
            }
        }
        "newSetFromMap" => new_set(vm, vec![])?,
        _ => return Err(vm.fatal(format!("no Collections.{n}"))),
    })
}
