//! XMage's card database, answered from an index of its sources instead of SQL.
use super::host::{constant, make, Data};
use super::program::Native;
use super::run::{Vm, R};
use super::value::*;
use crate::disk;
use crate::java::ast::{Expr, Stmt, E};
use crate::java::parse::parse;
use crate::java::sym::{intern, Sym};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// What a card is, as its constructor says: its front or left side, and what it says of the other.
#[derive(Default, Clone)]
pub struct Fact {
    /// Both halves of a split card, and otherwise the one it has in front.
    pub names: Vec<Arc<String>>,
    /// The back, the adventure or what it is when flipped.
    pub other: Option<Side>,
    /// The kind of double-faced card it is, if it is one.
    pub faces: Option<Faces>,
    pub types: Vec<Sym>,
    pub supers: Vec<Sym>,
    pub subs: Vec<Sym>,
    pub cost: String,
}
#[derive(Default, Clone)]
pub struct Side {
    pub name: Arc<String>,
    pub types: Vec<Sym>,
    pub supers: Vec<Sym>,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Faces {
    Transforming,
    Modal,
}
impl Fact {
    pub fn is(&self, t: &str) -> bool {
        self.types.iter().any(|x| x.str() == t)
    }
    pub fn mana_value(&self) -> i32 {
        self.cost.split(['{', '}']).filter(|x| !x.is_empty()).map(|x| x.parse().unwrap_or(match x {
            "X" => 0,
            x if x.starts_with("2/") => 2,
            _ => 1,
        })).sum()
    }
    /// Whether the cost has a colour (`W`, `U`, …).
    pub fn has(&self, color: char) -> bool {
        self.cost.contains(color)
    }
}
pub struct Facts {
    pub by_class: FxHashMap<Sym, Fact>,
    /// Every name any side has, sorted, with the cards it is on, and whether it is that of their other side.
    pub names: Vec<(Arc<String>, Vec<(Sym, bool)>)>,
    /// Where each is, by its name in small letters.
    folded: FxHashMap<String, usize>,
}

fn supers(body: &[Stmt]) -> Option<&[Expr]> {
    match body.first()? {
        Stmt::Expr(Expr { k: E::Call(None, n, a), .. }) if n.str() == "super" => Some(a),
        _ => None,
    }
}
fn listed(e: &Expr) -> Option<(&'static str, Vec<Sym>)> {
    let E::ArrayLit(t, v) = &e.k else { return None };
    Some((t.name.str(), v.iter().filter_map(|x| if let E::Field(_, n) = &x.k { Some(*n) } else { None }).collect()))
}

fn read(src: &str) -> Option<Fact> {
    let f = parse(src).ok()?;
    let c = f.classes.first()?;
    let body = c.methods.iter().find(|m| m.name.str() == "<init>" && m.params.len() > 1).and_then(|m| m.body.as_ref())?.stmts().ok()?;
    let args = supers(&body)?;
    let mut out = Fact::default();
    out.faces = match c.ext.as_ref().map(|t| t.name.str()) {
        Some("TransformingDoubleFacedCard") => Some(Faces::Transforming),
        Some("ModalDoubleFacedCard") => Some(Faces::Modal),
        _ => None,
    };
    let mut other = Side::default();
    let (mut cost, mut typed) = (false, false);
    for a in args {
        if let Some((t, v)) = listed(a) {
            match t {
                "CardType" if !typed => (out.types, typed) = (v, true),
                "CardType" => other.types = v,
                "SuperType" if !typed => out.supers = v,
                "SuperType" => other.supers = v,
                "SubType" if out.subs.is_empty() && !cost => out.subs = v,
                _ => {}
            }
        } else if let E::Str(x) = &a.k {
            if !cost {
                out.cost = x.to_string();
                cost = true;
            } else if !x.is_empty() && !x.starts_with('{') && !x.chars().all(|c| "WUBRG".contains(c)) {
                other.name = x.clone();
            }
        }
    }
    // `this.subtype.add(SubType.GIANT)` and the like.
    let mut flips = false;
    for s in &body {
        if let Stmt::Expr(Expr { k: E::Call(Some(on), add, a), .. }) = s {
            let E::Field(_, on) = &on.k else { continue };
            if !matches!(add.str(), "add") {
                continue;
            }
            let v = a.iter().filter_map(|x| if let E::Field(_, n) = &x.k { Some(*n) } else { None });
            match on.str() {
                "subtype" => out.subs.extend(v),
                "supertype" => out.supers.extend(v),
                "flipCardTypes" => other.types.extend(v),
                _ => {}
            }
        } else if let Stmt::Expr(Expr { k: E::Assign("=", on, v), .. }) = s {
            if let (E::Field(_, on), E::Str(x)) = (&on.k, &v.k) {
                if on.str() == "flipCardName" {
                    other.name = x.clone();
                    flips = true;
                }
            }
        }
    }
    if flips {
        // It stays what it is, but for what is said of it.
        other.supers = out.supers.clone();
        if other.types.is_empty() {
            other.types = out.types.clone();
        }
    }
    out.other = Some(other).filter(|o| !o.name.is_empty());
    Some(out)
}

impl Facts {
    pub fn new(data: &Data) -> Facts {
        let cards = data.cards();
        let classes: Vec<Sym> = cards.by_class.keys().copied().collect();
        let next = AtomicUsize::new(0);
        let found = Mutex::new(Vec::with_capacity(classes.len()));
        std::thread::scope(|s| {
            for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).min(8) {
                s.spawn(|| {
                    let mut mine = vec![];
                    while let Some(&c) = classes.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let path = format!("{}.java", c.str().replace('.', "/"));
                        let ours = || super::ours::java(c.str()).map(str::to_string);
                        let src = data.roots.iter().find_map(|r| disk::text(&r.join(&path))).or_else(ours);
                        let mut f = src.and_then(|s| read(&s)).unwrap_or_default();
                        if c.str().contains(".basiclands.") {
                            f.types = vec![intern("LAND")];
                            f.supers.push(intern("BASIC"));
                        }
                        let name = &cards.cards[cards.by_class[&c][0] as usize].name;
                        f.names.extend(name.split(" // ").map(|x| Arc::new(x.to_string())));
                        mine.push((c, f));
                    }
                    found.lock().unwrap().extend(mine);
                });
            }
        });
        let by_class: FxHashMap<Sym, Fact> = found.into_inner().unwrap().into_iter().collect();
        let mut names: FxHashMap<Arc<String>, Vec<(Sym, bool)>> = FxHashMap::default();
        for (c, f) in &by_class {
            f.names.iter().for_each(|n| names.entry(n.clone()).or_default().push((*c, false)));
            f.other.iter().for_each(|o| names.entry(o.name.clone()).or_default().push((*c, true)));
        }
        let mut names: Vec<_> = names.into_iter().collect();
        names.sort();
        let folded = names.iter().enumerate().map(|(i, n)| (n.0.to_lowercase(), i)).collect();
        Facts { by_class, names, folded }
    }
}

/// The names of those sides that are to be kept, going by what each is.
fn names(vm: &mut Vm, keep: impl Fn(&dyn Fn(&str) -> bool) -> bool) -> R<V> {
    let p = vm.prog.clone();
    let f = p.data.facts();
    let fits = |(c, other): &(Sym, bool)| {
        let f = &f.by_class[c];
        let (types, supers) = f.other.as_ref().filter(|_| *other).map_or((&f.types, &f.supers), |o| (&o.types, &o.supers));
        keep(&|t| types.iter().chain(supers).any(|x| x.str() == t))
    };
    let v = f.names.iter().filter(|(_, c)| c.iter().any(fits)).map(|(n, _)| V::Str(n.clone())).collect();
    super::jdk::new_set(vm, v)
}

/// XMage's description of a printing, made from the card itself.
fn info(vm: &mut Vm, i: u32) -> R<V> {
    let owner = V::Null;
    let c = card(vm, i, &owner)?;
    make(vm, "mage.cards.repository.CardInfo", &[c])
}
pub fn card(vm: &mut Vm, i: u32, owner: &V) -> R<V> {
    let p = vm.prog.clone();
    let all = p.data.cards();
    let c = &all.cards[i as usize];
    let rarity = constant(vm, "mage.constants.Rarity", c.rarity.str())?;
    let info = make(vm, "mage.cards.CardSetInfo", &[V::str(&c.name), V::str(&all.sets[c.set as usize].code), V::str(&c.number), rarity])?;
    let Some(cls) = p.find(c.class) else { return Err(vm.fatal(format!("no class {}", c.class))) };
    vm.construct(cls, &[owner.clone(), info])
}
/// The same with only what a search looks at, for answers with thousands of cards in them.
fn brief(vm: &mut Vm, i: u32) -> R<V> {
    let p = vm.prog.clone();
    let all = p.data.cards();
    let c = &all.cards[i as usize];
    let f = &p.data.facts().by_class[&c.class];
    let out = make(vm, "mage.cards.repository.CardInfo", &[])?;
    let rarity = constant(vm, "mage.constants.Rarity", c.rarity.str())?;
    let digits: String = c.number.chars().filter(|c| c.is_ascii_digit()).collect();
    let join = |v: &[Sym]| V::str(v.iter().map(|x| format!("{x}@@@")).collect::<String>());
    for (k, v) in [
        ("name", V::str(&c.name)),
        ("setCode", V::str(&all.sets[c.set as usize].code)),
        ("cardNumber", V::str(&c.number)),
        ("cardNumberAsInt", V::Int(digits.parse().unwrap_or(0))),
        ("className", V::str(c.class.str())),
        ("rarity", rarity),
        ("types", join(&f.types)),
        ("supertypes", join(&f.supers)),
        ("manaValue", V::Int(f.mana_value())),
        ("frameStyle", V::str("M15_NORMAL")),
    ] {
        vm.set_field(&out, intern(k), v)?;
    }
    Ok(out)
}

/// Printings of a card by any of its names, first by its own.
fn named(vm: &mut Vm, name: &str) -> Vec<u32> {
    let p = vm.prog.clone();
    let all = p.data.cards();
    let get = |n: &str| all.by_name.get(&n.to_lowercase()).cloned();
    if let Some(v) = get(name).or_else(|| get(name.split(" // ").next().unwrap())) {
        return v;
    }
    let f = p.data.facts();
    match f.folded.get(&name.to_lowercase()) {
        Some(&i) => f.names[i].1.iter().flat_map(|(c, _)| all.by_class[c].iter().copied()).collect(),
        None => vec![],
    }
}

fn strs(vm: &mut Vm, of: &V, field: &str) -> R<Vec<String>> {
    let l = vm.field_str(of, field)?;
    let mut out = vec![];
    for x in super::jdk::items(vm, &l)? {
        out.push(match x {
            V::Enum(c, i) => vm.class(c).consts[i as usize].str().to_string(),
            x => vm.str(&x)?,
        });
    }
    Ok(out)
}

fn search(vm: &mut Vm, q: &V) -> R<V> {
    let (sets, not_sets) = (strs(vm, q, "setCodes")?, strs(vm, q, "ignoreSetCodes")?);
    let (types, not_types) = (strs(vm, q, "types")?, strs(vm, q, "notTypes")?);
    let (supers, not_supers) = (strs(vm, q, "supertypes")?, strs(vm, q, "notSupertypes")?);
    let (subs, rarities) = (strs(vm, q, "subtypes")?, strs(vm, q, "rarities")?);
    let mut text = |f: &str| -> R<Option<String>> {
        match vm.field_str(q, f)? {
            V::Null => Ok(None),
            v => Ok(Some(vm.str(&v)?)),
        }
    };
    let (name, part, value, count, rules) = (text("name")?, text("nameContains")?, text("manaValue")?, text("count")?, text("rules")?);
    if rules.is_some() {
        return Err(vm.fatal("a card search by rules text"));
    }
    let mut whether = |f: &str| -> R<Option<bool>> {
        match vm.field_str(q, f)? {
            V::Null => Ok(None),
            v => Ok(Some(v.truthy())),
        }
    };
    let (faces, modal) = (whether("doubleFaced")?, whether("modalDoubleFaced")?);
    let mut colors = vec![];
    for (f, c) in [("white", 'W'), ("blue", 'U'), ("black", 'B'), ("red", 'R'), ("green", 'G')] {
        if vm.field_str(q, f)?.truthy() {
            colors.push(c);
        }
    }
    let colorless = vm.field_str(q, "colorless")?.truthy();
    let any_color = colors.is_empty() && !colorless || colors.len() == 5 && colorless;
    let p = vm.prog.clone();
    let (all, facts) = (p.data.cards(), p.data.facts());
    let has = |v: &[Sym], w: &str| v.iter().any(|x| x.str() == w);
    let mut fits: FxHashSet<Sym> = FxHashSet::default();
    for (c, f) in &facts.by_class {
        let colored = || colors.iter().any(|x| f.has(*x)) || (colorless && !"WUBRG".chars().any(|x| f.has(x)));
        if (types.is_empty() || types.len() == 7 || types.iter().any(|t| has(&f.types, t)))
            && !not_types.iter().any(|t| has(&f.types, t))
            && supers.iter().all(|t| has(&f.supers, t))
            && !not_supers.iter().any(|t| has(&f.supers, t))
            && subs.iter().all(|t| has(&f.subs, t))
            && value.as_ref().is_none_or(|v| *v == f.mana_value().to_string())
            && (any_color || colored())
            && faces.is_none_or(|w| w == f.faces.is_some())
            && modal.is_none_or(|w| w == (f.faces == Some(Faces::Modal)))
        {
            fits.insert(*c);
        }
    }
    let most = count.and_then(|c| c.parse().ok()).unwrap_or(usize::MAX);
    let found: Vec<u32> = (0..all.cards.len() as u32)
        .filter(|i| {
            let c = &all.cards[*i as usize];
            let set = &all.sets[c.set as usize].code;
            fits.contains(&c.class)
                && (sets.is_empty() || sets.contains(set))
                && !not_sets.contains(set)
                && (rarities.is_empty() || rarities.iter().any(|r| c.rarity.str() == r))
                && name.as_ref().is_none_or(|n| *n == c.name)
                && part.as_ref().is_none_or(|n| c.name.contains(n.as_str()))
        })
        .take(most)
        .collect();
    let mut out = vec![];
    for i in found {
        out.push(brief(vm, i)?);
    }
    Ok(vm.list(out))
}

fn set_info(vm: &mut Vm, code: &str) -> R<V> {
    match set(vm, code)? {
        V::Null => Ok(V::Null),
        s => make(vm, "mage.cards.repository.ExpansionInfo", &[s]),
    }
}
fn set(vm: &mut Vm, code: &str) -> R<V> {
    let p = vm.prog.clone();
    match p.data.cards().sets.iter().find(|s| s.code == code) {
        Some(s) => super::host::call_static(vm, s.class.str(), "getInstance", &[]),
        None => Ok(V::Null),
    }
}

const REPO: &str = "mage.cards.repository.CardRepository";
const SETS: &str = "mage.cards.repository.ExpansionRepository";
pub const NATIVES: &[(&str, &str, Native)] = &[
    (REPO, "<init>", |_, _, _| Ok(V::Null)),
    (REPO, "getNames", |vm, _, _| names(vm, |_| true)),
    (REPO, "getLandNames", |vm, _, _| names(vm, |is| is("LAND"))),
    (REPO, "getNonLandNames", |vm, _, _| names(vm, |is| !is("LAND"))),
    (REPO, "getNonbasicLandNames", |vm, _, _| names(vm, |is| is("LAND") && !is("BASIC"))),
    (REPO, "getNotBasicLandNames", |vm, _, _| names(vm, |is| !(is("LAND") && is("BASIC")))),
    (REPO, "getCreatureNames", |vm, _, _| names(vm, |is| is("CREATURE"))),
    (REPO, "getArtifactNames", |vm, _, _| names(vm, |is| is("ARTIFACT"))),
    (REPO, "getNonLandAndNonCreatureNames", |vm, _, _| names(vm, |is| !is("LAND") && !is("CREATURE"))),
    (REPO, "getNonArtifactAndNonLandNames", |vm, _, _| names(vm, |is| !is("LAND") && !is("ARTIFACT"))),
    (REPO, "findCards", |vm, _, a| {
        let V::Str(name) = &a[0] else { return search(vm, &a[0]) };
        let mut found = named(vm, name);
        if let Some(V::Int(n)) = a.get(1) {
            if *n > 0 {
                found.truncate(*n as usize);
            }
        }
        let mut out = vec![];
        for i in found {
            out.push(info(vm, i)?);
        }
        Ok(vm.list(out))
    }),
    (REPO, "findCardsByClass", |vm, _, a| {
        let name = intern(&vm.str(&a[0])?);
        let p = vm.prog.clone();
        let mut out = vec![];
        for i in p.data.cards().by_class.get(&name).into_iter().flatten() {
            out.push(info(vm, *i)?);
        }
        Ok(vm.list(out))
    }),
    (REPO, "findCard", |vm, _, a| {
        let p = vm.prog.clone();
        let all = p.data.cards();
        let first = vm.str(&a[0])?;
        let found = match a.get(1) {
            Some(V::Str(number)) => all.cards.iter().position(|c| c.number == **number && all.sets[c.set as usize].code == first).map(|i| i as u32),
            _ => named(vm, &first).first().copied(),
        };
        match found {
            Some(i) => info(vm, i),
            None => Ok(V::Null),
        }
    }),
    (SETS, "<init>", |_, _, _| Ok(V::Null)),
    (SETS, "getSetByCode", |vm, _, a| {
        let code = vm.str(&a[0])?;
        set_info(vm, &code)
    }),
    (SETS, "getSetByName", |vm, _, a| {
        let name = vm.str(&a[0])?;
        let p = vm.prog.clone();
        match p.data.cards().sets.iter().find(|s| s.name == name) {
            Some(s) => set_info(vm, &s.code),
            None => Ok(V::Null),
        }
    }),
    (SETS, "getAll", |vm, _, _| {
        let p = vm.prog.clone();
        let mut out = vec![];
        for s in &p.data.cards().sets {
            out.push(set_info(vm, &s.code)?);
        }
        Ok(vm.list(out))
    }),
    ("mage.cards.Sets", "<init>", |_, _, _| Ok(V::Null)),
    // Every set there is, made only for those who ask for the whole list.
    ("mage.cards.Sets", "getInstance", |vm, _, _| {
        let k = vm.prog.id(intern("mage.cards.Sets"));
        let i = vm.class(k).statics[&intern("instance")].0;
        let all = vm.get_static(k, i)?;
        if !vm.call(&all, intern("isEmpty"), &[])?.truthy() {
            return Ok(all);
        }
        // All of them are made before the first is put there. If that is broken off, the list is still empty.
        let p = vm.prog.clone();
        let mut sets = vec![];
        for s in &p.data.cards().sets {
            sets.push((V::str(&s.code), super::host::call_static(vm, s.class.str(), "getInstance", &[])?));
        }
        for (code, set) in sets {
            vm.call(&all, intern("put"), &[code, set])?;
        }
        Ok(all)
    }),
    ("mage.cards.Sets", "findSet", |vm, _, a| {
        let code = vm.str(&a[0])?;
        set(vm, &code)
    }),
    ("mage.cards.Sets", "findCardByClass", |vm, _, a| {
        let V::Class(c) = a[0] else { return Err(vm.npe("card class")) };
        let (code, number) = (vm.str(&a[1])?, vm.str(&a[2])?);
        let p = vm.prog.clone();
        let all = p.data.cards();
        let Some(found) = all.by_class.get(&p.name(c)) else { return Ok(V::Null) };
        // What two cards meld into has the number of one of them, and a `b` behind its digits.
        let digits = number.len() - number.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let backs = [format!("{number}b"), format!("{}b{}", &number[..digits], &number[digits..])];
        let score = |i: &&u32| {
            let c = &all.cards[**i as usize];
            (all.sets[c.set as usize].code == code, (c.number == number) as u8 * 2 + backs.contains(&c.number) as u8)
        };
        let c = &all.cards[*found.iter().max_by_key(score).unwrap() as usize];
        let rarity = constant(vm, "mage.constants.Rarity", c.rarity.str())?;
        make(vm, "mage.cards.ExpansionSet.SetCardInfo", &[V::str(&c.name), V::str(&c.number), rarity, a[0].clone()])
    }),
];
