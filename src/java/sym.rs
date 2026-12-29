//! Interned names. The first ones are fixed so that Rust code can match on them.
use std::hash::{BuildHasher, BuildHasherDefault};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Sym(pub u32);

/// Every game on every core asks for names all the time, so asking takes no lock and writes nothing:
/// even a lock taken only to read is a word that all of them write, and at ten games it was half the
/// server's time. Making a name takes one, and nothing made ever moves or goes.
struct Table {
    /// The names by number, in rows that double: 1024, 1024, 2048, 4096, …
    rows: [OnceLock<Box<[OnceLock<&'static str>]>>; 22],
    /// Finds a name's number: each place has none (0) or a number and one. The last one is in use, and
    /// each is twice the one before. Whoever looks in an old one and misses asks again under the lock.
    index: [OnceLock<Box<[AtomicU32]>>; 16],
    using: AtomicUsize,
    made: Mutex<u32>,
}
const ROW: u32 = 1024;
const INDEX: usize = 1 << 17;

fn row(i: u32) -> (usize, usize) {
    let r = (u32::BITS - (i / ROW).leading_zeros()) as usize;
    (r, (i - if r == 0 { 0 } else { ROW << (r - 1) }) as usize)
}
fn hash(s: &str) -> usize {
    let h = BuildHasherDefault::<rustc_hash::FxHasher>::default().hash_one(s);
    (h ^ (h >> 32)) as usize
}

impl Table {
    fn name(&self, i: u32) -> &'static str {
        let (r, at) = row(i);
        self.rows[r].get().and_then(|r| r[at].get()).expect("a name that was made")
    }
    /// The number of a name, or the place where it would go.
    fn look(&self, s: &str) -> Result<u32, (&[AtomicU32], usize)> {
        let index = self.index[self.using.load(Ordering::Acquire)].get().unwrap();
        let mut at = hash(s) & (index.len() - 1);
        loop {
            match index[at].load(Ordering::Acquire) {
                0 => return Err((index, at)),
                n if self.name(n - 1) == s => return Ok(n - 1),
                _ => at = (at + 1) & (index.len() - 1),
            }
        }
    }
    fn make(&self, s: &str) -> u32 {
        let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
        if let Ok(i) = self.look(s) {
            return i;
        }
        let u = self.using.load(Ordering::Relaxed);
        if *made as usize >= self.index[u].get().unwrap().len() / 2 {
            let next: Box<[AtomicU32]> = (0..INDEX << (u + 1)).map(|_| AtomicU32::new(0)).collect();
            for i in 0..*made {
                let mut at = hash(self.name(i)) & (next.len() - 1);
                while next[at].load(Ordering::Relaxed) != 0 {
                    at = (at + 1) & (next.len() - 1);
                }
                next[at].store(i + 1, Ordering::Relaxed);
            }
            let _ = self.index[u + 1].set(next);
            self.using.store(u + 1, Ordering::Release);
        }
        let i = *made;
        let (r, at) = row(i);
        let len = if r == 0 { ROW } else { ROW << (r - 1) };
        let names = self.rows[r].get_or_init(|| (0..len).map(|_| OnceLock::new()).collect());
        let _ = names[at].set(Box::leak(s.to_string().into_boxed_str()));
        *made += 1;
        let Err((index, at)) = self.look(s) else { unreachable!() };
        index[at].store(i + 1, Ordering::Release);
        i
    }
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let t = Table {
            rows: std::array::from_fn(|_| OnceLock::new()),
            index: std::array::from_fn(|_| OnceLock::new()),
            using: AtomicUsize::new(0),
            made: Mutex::new(0),
        };
        let _ = t.index[0].set((0..INDEX).map(|_| AtomicU32::new(0)).collect());
        for (i, n) in FIXED.iter().enumerate() {
            assert_eq!(t.make(n) as usize, i, "{n} is there twice");
        }
        t
    })
}

pub fn intern(s: &str) -> Sym {
    let t = table();
    Sym(t.look(s).unwrap_or_else(|_| t.make(s)))
}
/// Whether this has a name, which it then has for good.
#[cfg(test)]
pub fn is_known(s: &str) -> bool {
    table().look(s).is_ok()
}

impl Sym {
    pub fn str(self) -> &'static str {
        table().name(self.0)
    }
}
impl std::fmt::Debug for Sym {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.str())
    }
}
impl std::fmt::Display for Sym {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.str())
    }
}

macro_rules! syms {
    ($($id:ident = $s:expr),* $(,)?) => {
        /// Names Rust code matches on, as constants.
        #[allow(non_upper_case_globals, dead_code)]
        pub mod s {
            use super::Sym;
            #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
            enum N { $($id),* }
            $(pub const $id: Sym = Sym(N::$id as u32);)*
        }
        const FIXED: &[&str] = &[$($s),*];
    };
}

syms! {
    // language
    empty = "", init = "<init>", this = "this", super_ = "super", null = "null", true_ = "true", false_ = "false",
    class = "class", interface = "interface", enum_ = "enum", extends = "extends", implements = "implements",
    static_ = "static", final_ = "final", abstract_ = "abstract", public = "public", private = "private",
    protected = "protected", synchronized = "synchronized", transient = "transient", volatile = "volatile",
    native = "native", strictfp = "strictfp", default = "default", throws = "throws", new = "new",
    instanceof = "instanceof", return_ = "return", if_ = "if", else_ = "else", for_ = "for", while_ = "while",
    do_ = "do", switch = "switch", case = "case", break_ = "break", continue_ = "continue", throw = "throw",
    try_ = "try", catch = "catch", finally = "finally", assert = "assert", import = "import", package = "package",
    int = "int", long = "long", short = "short", byte = "byte", char_ = "char", boolean = "boolean",
    double = "double", float = "float", void = "void", length = "length", outer = "this$0",
    // library
    add = "add", addAll = "addAll", addFirst = "addFirst", addLast = "addLast", allMatch = "allMatch",
    and = "and", andThen = "andThen", anyMatch = "anyMatch", append = "append", apply = "apply",
    applyAsInt = "applyAsInt", asList = "asList", average = "average", boxed = "boxed", charAt = "charAt",
    clear = "clear", clone = "clone", collect = "collect", compare = "compare", compareTo = "compareTo",
    compareToIgnoreCase = "compareToIgnoreCase", comparing = "comparing", comparingInt = "comparingInt",
    compute = "compute", computeIfAbsent = "computeIfAbsent", computeIfPresent = "computeIfPresent",
    concat = "concat", contains = "contains", containsAll = "containsAll", containsKey = "containsKey",
    containsValue = "containsValue", copy = "copy", copyOf = "copyOf", count = "count", decrementAndGet = "decrementAndGet",
    descendingIterator = "descendingIterator", distinct = "distinct", element = "element", endsWith = "endsWith",
    entrySet = "entrySet", equals = "equals", equalsIgnoreCase = "equalsIgnoreCase", filter = "filter",
    findAny = "findAny", findFirst = "findFirst", flatMap = "flatMap", floatValue = "floatValue", forEach = "forEach", forEachOrdered = "forEachOrdered",
    format = "format", get = "get", getAndIncrement = "getAndIncrement", getAsInt = "getAsInt", getClass = "getClass",
    getFirst = "getFirst", getKey = "getKey", getLast = "getLast", getMessage = "getMessage", getName = "getName",
    getOrDefault = "getOrDefault", getSimpleName = "getSimpleName", getValue = "getValue",
    hasNext = "hasNext", hasPrevious = "hasPrevious", hashCode = "hashCode", identity = "identity", ifPresent = "ifPresent",
    incrementAndGet = "incrementAndGet", indexOf = "indexOf", insert = "insert", intValue = "intValue",
    isEmpty = "isEmpty", isInstance = "isInstance", isPresent = "isPresent", iterator = "iterator", join = "join",
    joining = "joining", keySet = "keySet", lastIndexOf = "lastIndexOf", limit = "limit", listIterator = "listIterator",
    map = "map", mapToInt = "mapToInt", mapToObj = "mapToObj", matches = "matches", max = "max", merge = "merge",
    min = "min", name = "name", negate = "negate", next = "next", nextInt = "nextInt", noneMatch = "noneMatch",
    of = "of", offer = "offer", offerFirst = "offerFirst", offerLast = "offerLast", or = "or", ordinal = "ordinal", orElse = "orElse", orElseGet = "orElseGet",
    orElseThrow = "orElseThrow", parallelStream = "parallelStream", peek = "peek", peekFirst = "peekFirst", peekLast = "peekLast", poll = "poll",
    pollFirst = "pollFirst", pollLast = "pollLast", pop = "pop", previous = "previous", push = "push", put = "put", putAll = "putAll",
    putIfAbsent = "putIfAbsent", reduce = "reduce", remove = "remove", removeAll = "removeAll", removeFirst = "removeFirst",
    removeIf = "removeIf", removeLast = "removeLast", removeFirstOccurrence = "removeFirstOccurrence", replace = "replace", replaceAll = "replaceAll",
    replaceFirst = "replaceFirst", retainAll = "retainAll", reverse = "reverse", reversed = "reversed", run = "run", sequential = "sequential",
    set = "set", setLength = "setLength", setCharAt = "setCharAt", size = "size", skip = "skip", sort = "sort", sorted = "sorted",
    split = "split", startsWith = "startsWith", stream = "stream", subList = "subList", substring = "substring",
    sum = "sum", test = "test", thenComparing = "thenComparing", thenComparingInt = "thenComparingInt", toArray = "toArray", toCharArray = "toCharArray",
    toList = "toList", toLowerCase = "toLowerCase", toMap = "toMap", toSet = "toSet", toString = "toString",
    toUpperCase = "toUpperCase", trim = "trim", unboxed = "unboxed", valueOf = "valueOf", values = "values", accept = "accept",
    applyAsLong = "applyAsLong", booleanValue = "booleanValue", longValue = "longValue", doubleValue = "doubleValue", initCause = "initCause",
    first = "first", last = "last", addAndGet = "addAndGet", getAndAdd = "getAndAdd", codePointAt = "codePointAt", chars = "chars",
    asIntStream = "asIntStream", mapToLong = "mapToLong", mapToDouble = "mapToDouble", getAsDouble = "getAsDouble", getAsLong = "getAsLong",
    filterNot = "filterNot", isAssignableFrom = "isAssignableFrom", getSuperclass = "getSuperclass", cast = "cast", getAndSet = "getAndSet",
    getAsBoolean = "getAsBoolean", isBlank = "isBlank", deleteCharAt = "deleteCharAt", delete = "delete", call = "call", nextBoolean = "nextBoolean",
    firstKey = "firstKey", lastKey = "lastKey", firstEntry = "firstEntry", lastEntry = "lastEntry", setValue = "setValue", replaceMethod = "replace$",
    // rules
    state = "state", battlefield = "battlefield", field = "field", permanentsEntering = "permanentsEntering", stack = "stack",
    command = "command", gameCards = "gameCards", cardState = "cardState", abilities = "abilities", lostAllAbilities = "lostAllAbilities",
    getId = "getId", getOriginalId = "getOriginalId", getSourceId = "getSourceId", getRule = "getRule", getAbilities = "getAbilities",
    getMainCard = "getMainCard", getState = "getState", getCardState = "getCardState", selectedModes = "selectedModes",
    selectedDuplicateToOriginalModeRefs = "selectedDuplicateToOriginalModeRefs",
    gameStatesRollBack = "gameStatesRollBack",
    bookmarkStates = "bookmarkStates",
    states = "states",
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_threads_make_the_same_names() {
        // Enough to outgrow the first index and several rows, made by all of them at once.
        let name = |i: usize| format!("name {i}");
        let all: Vec<Vec<Sym>> = std::thread::scope(|s| {
            let t: Vec<_> = (0..8).map(|k| s.spawn(move || {
                let mut v = vec![Sym(0); 90_000];
                (0..v.len()).for_each(|i| {
                    let i = (i * 7919 + k * 11_000) % v.len();
                    v[i] = intern(&name(i));
                    assert_eq!(v[i].str(), name(i));
                });
                v
            })).collect();
            t.into_iter().map(|t| t.join().unwrap()).collect()
        });
        assert!(all.iter().all(|v| *v == all[0]));
        assert!(all[0].iter().enumerate().all(|(i, n)| n.str() == name(i) && intern(&name(i)) == *n));
        assert_eq!(all[0].iter().collect::<std::collections::HashSet<_>>().len(), 90_000);
        assert_eq!(intern("class"), s::class);
    }
    #[test]
    fn rows_follow_one_another() {
        let mut last = (0, usize::MAX);
        for i in 0..70_000 {
            let (r, at) = row(i);
            assert!((r == last.0 && at == last.1.wrapping_add(1)) || (r == last.0 + 1 && at == 0), "{i}");
            last = (r, at);
        }
    }
}
