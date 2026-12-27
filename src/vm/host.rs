//! What XMage gets from outside its rules code (its card and token databases, reflection), and the
//! methods this engine answers itself instead of running their Java.
use super::program::{Native, Program};
use super::run::{Answer, Exc, Vm, R};
use super::value::*;
use crate::java::sym::{intern, Sym};
use regex::Regex;
use rustc_hash::FxHashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

pub struct SetCard {
    pub name: String,
    pub number: String,
    pub rarity: Sym,
    pub class: Sym,
    /// Index into `Cards::sets`.
    pub set: u16,
}
pub struct SetInfo {
    pub code: String,
    pub name: String,
    pub class: Sym,
}
#[derive(Default)]
pub struct Cards {
    pub sets: Vec<SetInfo>,
    pub cards: Vec<SetCard>,
    pub by_name: FxHashMap<String, Vec<u32>>,
    pub by_class: FxHashMap<Sym, Vec<u32>>,
}
pub struct Token {
    /// A constant of XMage's `TokenType`.
    pub kind: Sym,
    pub name: String,
    pub set: String,
    pub image: i32,
    pub class: String,
}
#[derive(Default)]
pub struct Tokens {
    pub all: Vec<Token>,
    pub by_class: FxHashMap<String, Vec<u32>>,
}

#[derive(Default)]
pub struct Data {
    pub roots: Vec<PathBuf>,
    cards: OnceLock<Cards>,
    tokens: OnceLock<Tokens>,
    facts: OnceLock<super::db::Facts>,
}

impl Data {
    pub fn new(roots: &[PathBuf]) -> Data {
        Data { roots: roots.to_vec(), ..Default::default() }
    }
    /// What each card is, read from its constructor.
    pub fn facts(&self) -> &super::db::Facts {
        self.facts.get_or_init(|| super::db::Facts::new(self))
    }
    /// Every printing XMage has, read from its set lists.
    pub fn cards(&self) -> &Cards {
        self.cards.get_or_init(|| {
            let set_re = Regex::new(r#"super\("((?:[^"\\]|\\.)*)",\s*"([^"]*)""#).unwrap();
            let card_re = Regex::new(r#"new (?:ExpansionSet\.)?SetCardInfo\("((?:[^"\\]|\\.)*)",\s*"?([^",]+)"?,\s*Rarity\.(\w+),\s*([\w.]+)\.class"#).unwrap();
            let mut out = Cards::default();
            for r in &self.roots {
                let Ok(rd) = std::fs::read_dir(r.join("mage/sets")) else { continue };
                let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
                files.sort();
                for f in files {
                    let src = std::fs::read_to_string(&f).unwrap_or_default();
                    // Cards that are switched off are lines with `//` before them.
                    let src: String = src.lines().filter(|l| !l.trim_start().starts_with("//")).flat_map(|l| [l, "\n"]).collect();
                    let Some(m) = set_re.captures(&src) else { continue };
                    let class = intern(&format!("mage.sets.{}", f.file_stem().unwrap().to_string_lossy()));
                    let set = out.sets.len() as u16;
                    out.sets.push(SetInfo { code: m[2].into(), name: m[1].replace("\\\"", "\""), class });
                    for c in card_re.captures_iter(&src) {
                        let i = out.cards.len() as u32;
                        let name = c[1].replace("\\\"", "\"");
                        let class = intern(&c[4]);
                        out.by_name.entry(name.to_lowercase()).or_default().push(i);
                        out.by_class.entry(class).or_default().push(i);
                        out.cards.push(SetCard { name, number: c[2].into(), rarity: intern(&c[3]), class, set });
                    }
                }
            }
            // Ours, until XMage has them.
            let theirs = out.cards.len();
            for c in super::ours::printings() {
                let Some(set) = out.sets.iter().position(|s| s.code == c.set) else { continue };
                let i = out.cards.len() as u32;
                let same = out.by_name.entry(c.name.to_lowercase()).or_default();
                if same.first().is_some_and(|&i| (i as usize) < theirs) {
                    continue;
                }
                same.push(i);
                out.by_class.entry(intern(c.class)).or_default().push(i);
                out.cards.push(SetCard { name: c.name.into(), number: c.number.into(), rarity: intern(c.rarity), class: intern(c.class), set: set as u16 });
            }
            out
        })
    }
    pub fn tokens(&self) -> &Tokens {
        self.tokens.get_or_init(|| {
            let mut out = Tokens::default();
            for r in &self.roots {
                let text = std::fs::read_to_string(r.join("../resources/tokens-database.txt")).unwrap_or_default();
                for l in text.lines().filter(|l| l.starts_with('|')) {
                    let p: Vec<&str> = l.split('|').map(str::trim).collect();
                    let [_, kind, name, image, class, _] = p[..] else { continue };
                    let Some((kind, set)) = kind.split_once(':') else { continue };
                    let (kind, package) = match kind {
                        "TOK" => ("TOKEN", "permanent.token"),
                        "EMBLEM" => (kind, "command.emblems"),
                        "PLANE" => (kind, "command.planes"),
                        _ => (kind, "command.dungeons"),
                    };
                    out.by_class.entry(format!("mage.game.{package}.{class}")).or_default().push(out.all.len() as u32);
                    out.all.push(Token { kind: intern(kind), name: name.into(), set: set.into(), image: image.parse().unwrap_or(0), class: class.into() });
                }
                // The helper cards (Copy, Morph, The Monarch) are written out in code.
                let src = std::fs::read_to_string(r.join("mage/cards/repository/TokenRepository.java")).unwrap_or_default();
                let names: FxHashMap<String, String> =
                    Regex::new(r#"String (XMAGE_IMAGE_NAME_\w+) = "([^"]*)""#).unwrap().captures_iter(&src).map(|m| (m[1].to_string(), m[2].to_string())).collect();
                for m in Regex::new(r"createXmageToken\((XMAGE_IMAGE_NAME_\w+), (\d+),").unwrap().captures_iter(&src) {
                    out.all.push(Token { kind: intern("XMAGE"), name: names[&m[1]].clone(), set: "XMAGE".into(), image: m[2].parse().unwrap(), class: String::new() });
                }
            }
            out
        })
    }
}

/// The value of an enum constant by name.
pub fn constant(vm: &mut Vm, class: &str, name: &str) -> R<V> {
    let Some(c) = vm.prog.find_str(class) else { return Err(vm.fatal(format!("no class {class}"))) };
    match vm.class(c).consts.iter().position(|x| x.str() == name) {
        Some(i) => Ok(V::Enum(c, i as u16)),
        None => Err(vm.fatal(format!("no constant {class}.{name}"))),
    }
}
pub fn make(vm: &mut Vm, class: &str, args: &[V]) -> R<V> {
    let Some(c) = vm.prog.find_str(class) else { return Err(vm.fatal(format!("no class {class}"))) };
    vm.construct(c, args)
}

pub fn call_static(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> R<V> {
    let Some(c) = vm.prog.find_str(class) else { return Err(vm.fatal(format!("no class {class}"))) };
    vm.call_static(c, intern(name), args)
}

fn token(vm: &mut Vm, i: u32) -> R<V> {
    let p = vm.prog.clone();
    let t = &p.data.tokens().all[i as usize];
    let kind = constant(vm, "mage.cards.repository.TokenType", t.kind.str())?;
    make(vm, "mage.cards.repository.TokenInfo", &[kind, V::str(&t.name), V::str(&t.set), V::Int(t.image), V::str(&t.class)])
}
fn tokens(vm: &mut Vm, keep: impl Fn(&Token) -> bool) -> R<Vec<V>> {
    let p = vm.prog.clone();
    let mut out = vec![];
    for (i, t) in p.data.tokens().all.iter().enumerate() {
        if keep(t) {
            out.push(token(vm, i as u32)?);
        }
    }
    Ok(out)
}

/// Calls that only tell the outside something become events of the same name.
macro_rules! tell {
    ($class:literal: $($name:literal)*) => { [$(($class, $name, (|vm, _, a| {
        vm.emit(intern($name), a.to_vec())?;
        Ok(V::Null)
    }) as Native)),*] };
}
/// What a player is asked. The last of these before a stop is the open question.
const QUERIES: &[(&str, &str, Native)] = &tell!("mage.game.events.PlayerQueryEventSource":
    "ask" "select" "chooseAbility" "choosePile" "chooseMode" "target" "amount" "multiAmount" "chooseChoice" "playMana" "playXMana" "pickCard" "construct" "informPlayer");
const TABLE: &[(&str, &str, Native)] = &[("mage.game.events.TableEventSource", "fireTableEvent", |vm, this, a| {
    vm.emit(intern("fireTableEvent"), a.to_vec())?;
    // Only tests listen from inside.
    let to = vm.field_str(this, "dispatcher")?;
    let heard = vm.field_str(&to, "listeners")?;
    if super::jdk::items(vm, &heard)?.is_empty() {
        return Ok(V::Null);
    }
    vm.original("mage.game.events.TableEventSource", "fireTableEvent", this, a)
})];

/// What XMage's server does itself with a player's action before passing the rest on to the game.
fn act(vm: &mut Vm, game: &V, who: u32, what: &str, about: Option<String>) -> R<()> {
    let who = V::Id(who);
    let (set, on) = match what {
        "UNDO" => return vm.call_str(game, "undo", &[who]).map(|_| ()),
        // Ours: where to stop although the stack is empty, in their own turns and in those of others.
        "STOPS" => {
            let who = vm.call_str(game, "getPlayer", &[who])?;
            let mut steps = about.iter().flat_map(|t| t.split(',')).filter_map(|n| n.parse().ok()).map(V::Int);
            let (Some(mine), Some(theirs)) = (steps.next(), steps.next()) else { return Ok(()) };
            return call_static(vm, "convoke.Stops", "set", &[who, mine, theirs]).map(|_| ());
        }
        "MANA_AUTO_PAYMENT_ON" => ("setManaPaymentMode", true),
        "MANA_AUTO_PAYMENT_OFF" => ("setManaPaymentMode", false),
        "MANA_AUTO_PAYMENT_RESTRICTED_ON" => ("setManaPaymentModeRestricted", true),
        "MANA_AUTO_PAYMENT_RESTRICTED_OFF" => ("setManaPaymentModeRestricted", false),
        "USE_FIRST_MANA_ABILITY_ON" => ("setUseFirstManaAbility", true),
        "USE_FIRST_MANA_ABILITY_OFF" => ("setUseFirstManaAbility", false),
        _ => {
            let what = constant(vm, "mage.constants.PlayerAction", what)?;
            let about = match about {
                Some(t) => vm.id_parse(&t).map_or_else(|| V::str(t), V::Id),
                None => V::Null,
            };
            return vm.call_str(game, "sendPlayerAction", &[what, who, about]).map(|_| ());
        }
    };
    vm.call_str(game, set, &[who, V::Bool(on)]).map(|_| ())
}

fn respond(vm: &mut Vm, player: &V, game: &V) -> R<V> {
    let response = vm.field_str(player, "response")?;
    loop {
        let a = vm.take_answer()?;
        vm.call_str(&response, "resetAnswers", &[])?;
        let (set, v) = match a {
            Answer::Id(x) => ("setUUID", V::Id(x)),
            Answer::Bool(x) => ("setBoolean", V::Bool(x)),
            Answer::Int(x) => ("setInteger", V::Int(x)),
            Answer::Text(None) => return Ok(V::Null),
            Answer::Text(Some(x)) => ("setString", V::str(x)),
            Answer::Mana(color, from) => {
                let c = constant(vm, "mage.constants.ManaType", color.str())?;
                vm.call_str(&response, "setManaType", &[c])?;
                ("setResponseManaPlayerId", V::Id(from))
            }
            Answer::Concede(who) => {
                let queue = vm.field_str(game, "concedingPlayers")?;
                vm.call_str(&queue, "add", &[V::Id(who)])?;
                vm.call_str(game, "checkConcede", &[])?;
                if vm.call_str(game, "hasEnded", &[])?.truthy() || !vm.call_str(player, "canRespond", &[])?.truthy() {
                    return Ok(V::Null);
                }
                continue;
            }
            Answer::Act(who, what, about) => {
                act(vm, game, who, what.str(), about)?;
                // Skipping ahead answers for whoever was asked.
                if vm.call_str(&response, "hasAnswer", &[])?.truthy() {
                    return Ok(V::Null);
                }
                continue;
            }
        };
        vm.call_str(&response, set, &[v])?;
        return Ok(V::Null);
    }
}

/// Reads XMage's own deck format: `2 [M10:145] Lightning Bolt`, with `SB:` before a sideboard card.
fn dck(vm: &mut Vm, text: &str) -> R<V> {
    let line = Regex::new(r"^(SB:)?\s*(\d+)\s*\[([^\]:]+):([^\]:]+)\]\s*(.*?)\s*$").unwrap();
    let out = make(vm, "mage.cards.decks.DeckCardLists", &[])?;
    for m in text.lines().filter_map(|l| line.captures(l)) {
        let args = [V::str(&m[5]), V::str(&m[4]), V::str(&m[3]), V::Int(m[2].parse().unwrap_or(1))];
        let card = make(vm, "mage.cards.decks.DeckCardInfo", &args)?;
        let to = vm.call_str(&out, if m.get(1).is_some() { "getSideboard" } else { "getCards" }, &[])?;
        vm.call_str(&to, "add", &[card])?;
    }
    Ok(out)
}

fn playable(vm: &mut Vm, name: &str, this: &V, a: &[V], n: usize) -> R<V> {
    let run = |vm: &mut Vm| vm.safely(|vm| vm.original("mage.players.PlayerImpl", name, this, a));
    if a.len() != n {
        return run(vm);
    }
    let was = std::mem::replace(&mut vm.trying, true);
    let r = vm.aside(run);
    vm.trying = was;
    r
}

const NATIVES: &[(&str, &str, Native)] = &[
    ("mage.player.human.HumanPlayer", "waitForResponse", |vm, this, a| respond(vm, this, &a[0])),
    ("mage.player.human.HumanPlayer", "waitResponseOpen", |_, _, _| Ok(V::Bool(true))),
    // The original works on a copy of the whole game, twice, to leave the real one alone. This uses
    // the real one and then takes back whatever was done to it.
    ("mage.players.PlayerImpl", "getPlayable", |vm, this, a| playable(vm, "getPlayable", this, a, 4)),
    ("mage.players.PlayerImpl", "getManaAvailable", |vm, this, a| playable(vm, "getManaAvailable", this, a, 1)),
    // Whoever is shown what they can do sees the rest when XMage has a mistake in one of the cards.
    ("mage.players.PlayerImpl", "canPlay", |vm, this, a| match vm.original("mage.players.PlayerImpl", "canPlay", this, a) {
        Err(Exc::Throw(e)) if vm.is_looking() => {
            let what = vm.describe(&Exc::Throw(e));
            eprintln!("[engine] left out of what can be played: {}", what.lines().take(2).collect::<Vec<_>>().join(""));
            Ok(V::Bool(false))
        }
        r => r,
    }),
    ("mage.game.GameImpl", "createSimulationForPlayableCalc", |vm, this, a| {
        if !vm.trying {
            return vm.original("mage.game.GameImpl", "createSimulationForPlayableCalc", this, a);
        }
        vm.set_field(this, intern("simulation"), V::Bool(true))?;
        vm.set_field(this, intern("checkPlayableState"), V::Bool(true))?;
        Ok(this.clone())
    }),
    // Only ever compared.
    ("mage.cards.ExpansionSet", "buildDate", |vm, _, a| {
        let n = [vm.int(&a[0])?, vm.int(&a[1])?, vm.int(&a[2])?];
        Ok(V::Long(super::jdk::date(n[0], n[1], n[2])))
    }),
    ("mage.cards.RateCard", "readLines", |vm, _, a| {
        let name = vm.str(&a[0])?;
        let p = vm.prog.clone();
        let text = p.data.roots.iter().filter(|r| r.ends_with("src/main/java")).find_map(|r| std::fs::read_to_string(r.join("../resources").join(name.trim_start_matches('/'))).ok());
        if text.is_none() {
            p.note(format!("no card is rated by {name}, which is not there"));
        }
        let lines = text.unwrap_or_default().lines().map(V::str).collect();
        Ok(vm.list(lines))
    }),
    // There is no database to fill, and nothing to save games to.
    ("mage.cards.repository.CardScanner", "scan", |_, _, _| Ok(V::Null)),
    ("mage.collectors.DataCollectorServices", "init", |_, _, _| Ok(V::Null)),
    ("mage.cards.decks.importer.DeckImporter", "importDeckFromFile", |vm, _, a| {
        let name = vm.str(&a[0])?;
        let p = vm.prog.clone();
        let tests = p.data.roots.iter().find(|r| r.ends_with("Mage.Tests/src/test/java"));
        let text = tests.and_then(|r| std::fs::read_to_string(r.join("../../..").join(&name)).ok());
        let Some(text) = text else { return Err(vm.fatal(format!("no deck {name}"))) };
        dck(vm, &text)
    }),
    ("mage.util.ThreadUtils", "isRunGameThread", |_, _, _| Ok(V::Bool(true))),
    ("mage.util.ThreadUtils", "ensureRunInGameThread", |_, _, _| Ok(V::Null)),
    ("mage.util.DebugUtil", "getMethodNameWithSource", |_, _, _| Ok(V::str(""))),
    // A check on XMage's own code, by reflection, that costs more than the filters it checks.
    ("mage.filter.predicate.Predicates", "makeSurePredicateCompatibleWithFilter", |_, _, _| Ok(V::Null)),
    // Java tells `new CardsImpl(ids)` from `new CardsImpl(cards)` by what the collection is declared to
    // hold, which is not kept here, so this takes either.
    ("mage.cards.CardsImpl", "addAllCards", |vm, this, a| {
        if !a[0].is_null() {
            for x in super::jdk::items(vm, &a[0])? {
                let id = match x {
                    V::Null => continue,
                    V::Id(_) => x,
                    x => vm.call_str(&x, "getId", &[])?,
                };
                vm.call_str(this, "add", &[id])?;
            }
        }
        Ok(V::Null)
    }),
    // Copies every field; the original finds a constructor by reflection first.
    ("mage.watchers.Watcher", "copy", |vm, this, _| {
        let h = vm.obj(this)?;
        let mut o = vm.heap.get(h).clone();
        let util = vm.prog.find_str("mage.util.CardUtil").unwrap();
        for i in 0..o.f.len() {
            if let f @ V::Obj(_) = o.f.at(i) {
                o.f.set(i, vm.call_static(util, intern("deepCopyObject"), &[f])?);
            }
        }
        Ok(V::Obj(vm.heap.alloc(o)))
    }),
    ("mage.cards.repository.TokenRepository", "init", |_, _, _| Ok(V::Null)),
    ("mage.cards.repository.TokenRepository", "getAll", |vm, _, _| {
        let v = tokens(vm, |_| true)?;
        Ok(vm.list(v))
    }),
    ("mage.cards.repository.TokenRepository", "getByType", |vm, _, a| {
        let V::Enum(c, i) = a[0] else { return Err(vm.npe("token type")) };
        let kind = vm.class(c).consts[i as usize];
        let v = tokens(vm, |t| t.kind == kind)?;
        Ok(vm.list(v))
    }),
    ("mage.cards.repository.TokenRepository", "getByClassName", |vm, _, a| {
        let name = vm.str(&a[0])?;
        let p = vm.prog.clone();
        let mut out = vec![];
        for i in p.data.tokens().by_class.get(&name).into_iter().flatten() {
            out.push(token(vm, *i)?);
        }
        Ok(vm.list(out))
    }),
    ("mage.cards.repository.TokenRepository", "findPreferredTokenInfoForClass", |vm, _, a| {
        let (name, set) = (vm.str(&a[0])?, vm.str(&a[1])?);
        let p = vm.prog.clone();
        let t = p.data.tokens();
        let Some(all) = t.by_class.get(&name) else { return Ok(V::Null) };
        let mine: Vec<u32> = all.iter().copied().filter(|i| t.all[*i as usize].set == set).collect();
        let from = if mine.is_empty() { all } else { &mine };
        let i = from[(vm.heap.random() % from.len() as u64) as usize];
        token(vm, i)
    }),
    ("mage.cards.repository.TokenRepository", "findPreferredTokenInfoForXmage", |vm, _, a| {
        let name = vm.str(&a[0])?;
        let p = vm.prog.clone();
        let all: Vec<u32> = p.data.tokens().all.iter().enumerate().filter(|(_, t)| t.kind.str() == "XMAGE" && t.name == name).map(|x| x.0 as u32).collect();
        if all.is_empty() {
            return Ok(V::Null);
        }
        // The same object always gets the same picture.
        let k = match a[1] {
            V::Id(n) => n as usize,
            _ => vm.heap.random() as usize,
        };
        token(vm, all[k % all.len()])
    }),
];

fn all() -> impl Iterator<Item = &'static (&'static str, &'static str, Native)> {
    NATIVES.iter().chain(QUERIES).chain(TABLE).chain(super::db::NATIVES).chain(super::ours::NATIVES).chain(super::fast::NATIVES)
}
pub fn natives() -> FxHashMap<(Sym, Sym), Native> {
    all().map(|(c, m, f)| ((intern(c), intern(m)), *f)).collect()
}

/// Every method that is not run from its Java, by class and name.
pub fn names() -> impl Iterator<Item = (&'static str, &'static str)> {
    all().map(|(c, m, _)| (*c, *m))
}

/// Natives whose Java has gone, so they answer nothing.
pub fn stale(p: &Program) -> Vec<String> {
    let mut out = vec![];
    for (c, m, _) in all() {
        let there = p.find_str(c).is_some_and(|c| *m == "<init>" || p.class(c).vt.contains_key(&intern(m)));
        if !there {
            out.push(format!("{c}.{m}"));
        }
    }
    for x in super::ours::PATCHES {
        let src = p.source(x.class).map_or(String::new(), |f| std::fs::read_to_string(f).unwrap_or_default());
        out.extend(super::ours::patched(x.class, src).1);
    }
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_list_is_what_the_sets_switch_on() {
        let dir = std::env::temp_dir().join(format!("convoke-engine-sets-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("mage/sets")).unwrap();
        let set = r#"
            private Test() { super("Test \"Set\"", "TST", ExpansionSet.buildDate(2026, 1, 1), SetType.EXPANSION);
                cards.add(new SetCardInfo("Bolt", 1, Rarity.COMMON, mage.cards.b.Bolt.class));
                // cards.add(new SetCardInfo("Not Ready", 2, Rarity.COMMON, mage.cards.n.NotReady.class));
                cards.add(new ExpansionSet.SetCardInfo("Minsc & Boo", "3a", Rarity.MYTHIC, mage.cards.m.MinscBoo.class));
        "#;
        std::fs::write(dir.join("mage/sets/Test.java"), set).unwrap();
        let data = Data::new(std::slice::from_ref(&dir));
        let all = data.cards();
        std::fs::remove_dir_all(&dir).unwrap();
        let found: Vec<_> = all.cards.iter().map(|c| (&*c.name, &*c.number, all.sets[c.set as usize].code.as_str())).collect();
        assert_eq!(found, [("Bolt", "1", "TST"), ("Minsc & Boo", "3a", "TST")]);
        assert_eq!(all.sets[0].name, "Test \"Set\"");
    }
}
