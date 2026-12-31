//! A game: XMage's own, set up here and moved along one answer at a time.
use crate::disk;
use crate::java::sym::{intern, Sym};
use crate::vm::db;
use crate::vm::host::{self, constant, make};
use crate::vm::program::Program;
use crate::vm::run::{Answer, Event, Exc, Out, Vm, R};
use crate::vm::value::V;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The version of XMage that this engine goes with.
pub const XMAGE: &str = include_str!("../xmage.version").trim_ascii();
/// Where its cards are under a checkout.
pub const ITS_CARDS: &str = "Mage.Sets/src/mage/cards";

/// The checkout that `scripts/setup` makes, from the top of this tree. Another version has another one.
pub fn checkout() -> PathBuf {
    Path::new("xmage").join(XMAGE)
}
/// Where XMage's sources are under a checkout.
pub fn roots(checkout: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = ["Mage/src/main/java", "Mage.Sets/src", "Mage.Common/src/main/java", "Mage.Server/src/main/java", "Mage.Server.Plugins/Mage.Player.Human/src", "Mage.Server.Plugins/Mage.Player.AI/src", "Mage.Server.Plugins/Mage.Player.AI.MAD/src", "Mage.Server.Plugins/Mage.Deck.Constructed/src"].iter().map(|d| checkout.join(d)).collect();
    let plugins = disk::list(&checkout.join("Mage.Server.Plugins"));
    out.extend(plugins.iter().filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("Mage.Game.")).map(|p| p.join("src")));
    out
}

/// The same, with XMage's tests and what they are written against.
pub fn test_roots(checkout: &Path) -> Vec<PathBuf> {
    let mut out = roots(checkout);
    let more = ["Mage.Tests/src/test/java", "Mage.Server.Plugins/Mage.Player.AIMCTS/src", "Mage.Server.Plugins/Mage.Deck.Limited/src"];
    out.extend(more.iter().map(|d| checkout.join(d)));
    // The tests of our own cards.
    out.push(crate::flags::path("ENGINE_TESTS").unwrap_or_else(|| "tests/java".into()));
    out
}

#[derive(Clone, Debug)]
pub struct Line {
    pub count: u32,
    pub name: String,
    pub set: Option<String>,
    pub number: Option<String>,
}
#[derive(Clone, Debug, Default)]
pub struct Deck {
    pub commanders: Vec<Line>,
    pub cards: Vec<Line>,
    /// The names of the sticker sheets that are with it.
    pub stickers: Vec<String>,
}
impl Deck {
    /// Reads `1 Name (SET) 123` lines. Commanders are under a `Commander` heading, and sticker sheets
    /// under `Stickers`, with or without a number before them. What is not played is left out, and a line
    /// that is none of this is refused: it may be a card without its number.
    pub fn parse(text: &str) -> Result<Deck, String> {
        #[derive(PartialEq)]
        enum Part {
            Cards,
            Commanders,
            Stickers,
            Unplayed,
        }
        let re = regex::Regex::new(r"^(.*?)(?:\s+\((\w+)\)(?:\s+(\S+))?)?(?:\s+\*\w+\*)?$").unwrap();
        let mut out = Deck::default();
        let mut part = Part::Cards;
        for l in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let (count, rest) = match l.split_once(' ').map(|(n, rest)| (n.trim_end_matches('x').parse::<u32>(), rest)) {
                Some((Ok(count), rest)) => (count, rest),
                // A sheet's name has three words, and no heading does.
                _ if part == Part::Stickers && l.split(' ').count() > 2 => (1, l),
                _ => {
                    part = match l.trim_end_matches(':').to_lowercase().as_str() {
                        "commander" | "commanders" => Part::Commanders,
                        "stickers" => Part::Stickers,
                        "deck" | "main" | "mainboard" | "cards" | "attractions" => Part::Cards,
                        "sideboard" | "maybeboard" | "companion" | "tokens" => Part::Unplayed,
                        _ if part == Part::Unplayed => continue,
                        _ => return Err(format!("{l:?} is neither a heading nor a number of cards")),
                    };
                    continue;
                }
            };
            let Some(m) = re.captures(rest) else { continue };
            let name = m[1].trim().to_string();
            let line = Line { count, name, set: m.get(2).map(|x| x.as_str().to_uppercase()), number: m.get(3).map(|x| x.as_str().to_string()) };
            match part {
                Part::Cards => out.cards.push(line),
                Part::Commanders => out.commanders.push(line),
                Part::Stickers => out.stickers.push(line.name),
                Part::Unplayed => {}
            }
        }
        Ok(out)
    }
}

#[derive(Clone, Debug)]
pub struct Seat {
    pub name: String,
    pub deck: Deck,
    /// How far ahead a computer player looks. Nothing for a person.
    pub skill: Option<i32>,
}

/// Whether a player can be called this. The log marks up names in it, and is read by them.
pub fn is_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 60 && !name.contains(['<', '>', '&'])
}
/// Whether there are more cards here than anybody has a use for, by what is said of each line. A deck
/// is looked up and made card by card.
pub fn is_too_much(counts: impl Iterator<Item = u64>) -> bool {
    counts.enumerate().try_fold(0u64, |sum, (i, n)| Some(sum.saturating_add(n)).filter(|s| *s <= 2000 && i < 2000)).is_none()
}
/// A name the way XMage spells them: no accents, plain quotes.
pub fn plain_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().replace(" / ", " // ").chars() {
        match c {
            'à'..='å' | 'ā' => out.push('a'),
            'æ' => out.push_str("ae"),
            'ç' => out.push('c'),
            'è'..='ë' | 'ē' => out.push('e'),
            'ì'..='ï' | 'ī' => out.push('i'),
            'ñ' => out.push('n'),
            'ò'..='ö' | 'ø' | 'ō' => out.push('o'),
            'ù'..='ü' | 'ū' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            // Not a colon but a letter, in Ratonhnhaké꞉ton.
            '꞉' => {}
            '’' | '‘' => out.push('\''),
            '“' | '”' => out.push('"'),
            c => out.push(c),
        }
    }
    out
}

/// A printing of a card, by name: the one asked for if there is one.
pub fn printing(p: &Program, l: &Line) -> Option<u32> {
    let all = p.data.cards();
    let name = plain_name(&l.name);
    let found = all.by_name.get(&name).or_else(|| all.by_name.get(name.split(" // ").next().unwrap()))?;
    let score = |i: &u32| {
        let c = &all.cards[*i as usize];
        let set = l.set.as_ref().is_some_and(|s| *s == all.sets[c.set as usize].code);
        (set, set && l.number.as_ref() == Some(&c.number))
    };
    found.iter().copied().max_by_key(score)
}

/// Decks of random cards that a commander's colors allow, to meet as much of the card pool as possible.
pub fn random_seats(p: &Program, n: usize, seed: u64) -> Vec<Seat> {
    let mut rng = crate::vm::value::Heap::default();
    rng.seed(seed);
    let (all, facts) = (p.data.cards(), p.data.facts());
    let mut classes: Vec<Sym> = facts.by_class.keys().copied().filter(|c| !facts.by_class[c].types.is_empty()).collect();
    classes.sort_by_key(|c| c.str());
    let name = |c: Sym| all.cards[all.by_class[&c][0] as usize].name.clone();
    let line = |c: Sym, count| Line { count, name: name(c), set: None, number: None };
    let legends: Vec<Sym> = classes.iter().copied().filter(|c| facts.by_class[c].is("CREATURE") && facts.by_class[c].supers.iter().any(|x| x.str() == "LEGENDARY")).collect();
    let basics = [('W', "Plains"), ('U', "Island"), ('B', "Swamp"), ('R', "Mountain"), ('G', "Forest")];
    (0..n)
        .map(|i| {
            let mut pick = |v: &[Sym]| v[(rng.random() % v.len() as u64) as usize];
            // These have the colors of their deck, and XMage deals none that has more than one too many.
            // The backs of melded cards have no cost, and are never in a deck. XMage breaks on them.
            let any = ["The Prismatic Piper", "Faceless One", "Clara Oswald"];
            let leader = std::iter::repeat_with(|| pick(&legends)).find(|c| !any.contains(&name(*c).as_str()) && !facts.by_class[c].cost.is_empty()).unwrap();
            let colors: Vec<_> = basics.iter().filter(|b| facts.by_class[&leader].has(b.0)).collect();
            let mut cards: Vec<Sym> = vec![];
            while cards.len() < 62 {
                let c = pick(&classes);
                let f = &facts.by_class[&c];
                let fits = basics.iter().all(|b| !f.has(b.0) || colors.contains(&b));
                if fits && !f.cost.is_empty() && !f.is("LAND") && f.mana_value() < 7 && !cards.contains(&c) {
                    cards.push(c);
                }
            }
            let mut cards: Vec<Line> = cards.into_iter().map(|c| line(c, 1)).collect();
            for b in &colors {
                cards.push(Line { count: 37 / colors.len() as u32, name: b.1.into(), set: None, number: None });
            }
            if colors.is_empty() {
                cards.push(Line { count: 37, name: "Wastes".into(), set: None, number: None });
            }
            Seat { name: format!("P{}", i + 1), deck: Deck { commanders: vec![line(leader, 1)], cards, stickers: vec![] }, skill: None }
        })
        .collect()
}

/// What the game is waiting for.
#[derive(Clone, Debug)]
pub struct Question {
    /// Whose answer it is.
    pub player: u32,
    /// `ask`, `select`, `target`, `playMana`, …
    pub kind: Sym,
    pub text: String,
    /// As the game gave them: player, text, then whatever the kind has.
    pub args: Vec<V>,
    /// Which of the player's methods asks, and what it was called with, starting with the player.
    pub by: Option<(Sym, Vec<V>)>,
}
impl Question {
    /// Everything of the game's that is held on to with it.
    fn held(q: &Option<Question>) -> Vec<V> {
        q.iter().flat_map(|q| q.args.iter().chain(q.by.iter().flat_map(|b| &b.1))).cloned().collect()
    }
}

pub enum Status {
    Asking(Question),
    Over,
    /// Nobody is left who could be asked anything, and the others would go on for a long time.
    Deserted,
    Failed(String),
    /// It took too long, or too much memory, which says nothing about another time.
    Late(String),
}

pub struct Game {
    pub vm: Vm,
    pub game: V,
    /// Player ids in seat order.
    pub players: Vec<u32>,
    pub names: Vec<String>,
    pub status: Option<Question>,
    pub news: Vec<Event>,
}

impl Game {
    /// A Commander game, not yet started.
    pub fn commander(prog: Arc<Program>, seats: &[Seat], seed: u64) -> Result<Game, String> {
        Game::new(prog, &Rules::commander(seats.len()), seats, seed, 0)
    }
    /// A game of any kind, not yet started. `secret` hides the ids in it from players.
    pub fn new(prog: Arc<Program>, rules: &Rules, seats: &[Seat], seed: u64, secret: u64) -> Result<Game, String> {
        let mut vm = Vm::new(prog);
        vm.heap.rng = seed;
        vm.secret = secret;
        match setup(&mut vm, rules, seats) {
            Ok((game, players)) => Ok(Game { vm, game, players, names: seats.iter().map(|s| s.name.clone()).collect(), status: None, news: vec![] }),
            Err(e) => Err(vm.describe(&e)),
        }
    }
    pub fn start(&mut self) -> Status {
        let g = self.game.clone();
        let out = self.vm.start(&g, intern("start"), &[V::Null]);
        self.settle(out)
    }
    pub fn answer(&mut self, a: Answer) -> Status {
        let out = self.vm.answer(a);
        self.settle(out)
    }
    /// As if this answer had been given up.
    pub fn late(&mut self, a: Answer) -> Status {
        let out = self.vm.late(a);
        self.settle(out)
    }
    /// Makes itself small until the next answer comes, which can be a long time.
    pub fn rest(&mut self) {
        self.news.clear();
        self.vm.rest(&self.game, &Question::held(&self.status));
    }
    /// Writes itself down as bytes, for a wait that is long. `wake` has to come before anything else.
    pub fn sleep(&mut self) {
        self.vm.sleep(&self.game, &Question::held(&self.status));
    }
    pub fn wake(&mut self) {
        self.vm.wake();
    }
    /// Asks the last question again, as if its answer had never come.
    pub fn retreat(&mut self) -> Status {
        let out = self.vm.retreat();
        self.settle(out)
    }
    fn settle(&mut self, out: Out) -> Status {
        self.news = self.vm.news();
        match out {
            Out::Done(_) => Status::Over,
            Out::Fail(Exc::Deserted) => Status::Deserted,
            Out::Fail(Exc::Late(e)) => Status::Late(e),
            Out::Fail(e) => Status::Failed(self.vm.describe(&e)),
            Out::Ask => {
                let q = self.news.iter().rev().find(|e| Event::asks(e.kind));
                let q = q.map(|e| {
                    let player = if let Some(V::Id(p)) = e.args.first() { *p } else { 0 };
                    let text = if let Some(V::Str(t)) = e.args.get(1) { t.to_string() } else { String::new() };
                    Question { player, kind: e.kind, text, args: e.args.clone(), by: self.vm.asker.take() }
                });
                match q.or_else(|| self.status.clone()) {
                    Some(q) => {
                        self.status = Some(q.clone());
                        Status::Asking(q)
                    }
                    None => Status::Failed("the game is waiting without having asked anything".into()),
                }
            }
        }
    }
    pub fn call(&mut self, on: &V, name: &str, args: &[V]) -> R<V> {
        self.vm.call_str(on, name, args)
    }
    pub fn text(&mut self, on: &V, name: &str) -> String {
        match self.vm.call_str(on, name, &[]).and_then(|v| self.vm.str(&v)) {
            Ok(x) => x,
            Err(e) => self.vm.describe(&e),
        }
    }
    pub fn player(&mut self, id: u32) -> R<V> {
        let g = self.game.clone();
        self.call(&g, "getPlayer", &[V::Id(id)])
    }
}

/// The kinds of game and of deck, by the names XMage's clients know them by, with its classes.
pub const GAMES: &[(&str, &str, usize, usize)] = &[
    ("Commander Free For All", "mage.game.CommanderFreeForAllMatch", 3, 10),
    ("Commander Two Player Duel", "mage.game.CommanderDuelMatch", 2, 2),
    ("Free For All", "mage.game.FreeForAllMatch", 3, 10),
    ("Two Player Duel", "mage.game.TwoPlayerMatch", 2, 2),
    ("Freeform Commander Free For All", "mage.game.FreeformCommanderFreeForAllMatch", 3, 10),
    ("Freeform Commander Two Player Duel", "mage.game.FreeformCommanderDuelMatch", 2, 2),
    ("Brawl Free For All", "mage.game.BrawlFreeForAllMatch", 3, 10),
    ("Brawl Two Player Duel", "mage.game.BrawlDuelMatch", 2, 2),
    ("Oathbreaker Free For All", "mage.game.OathbreakerFreeForAllMatch", 3, 10),
    ("Oathbreaker Two Player Duel", "mage.game.OathbreakerDuelMatch", 2, 2),
];
/// The kind of deck that may have any cards in it, for a game with commanders.
pub const FREEFORM: &str = "Variant Magic - Freeform Unlimited Commander";
pub const DECKS: &[(&str, &str)] = &[
    ("Variant Magic - Commander", "mage.deck.Commander"),
    ("Variant Magic - Duel Commander", "mage.deck.DuelCommander"),
    ("Variant Magic - Freeform Commander", "mage.deck.FreeformCommander"),
    (FREEFORM, "mage.deck.FreeformUnlimitedCommander"),
    ("Variant Magic - Brawl", "mage.deck.Brawl"),
    ("Variant Magic - Oathbreaker", "mage.deck.Oathbreaker"),
    ("Constructed - Standard", "mage.deck.Standard"),
    ("Constructed - Pioneer", "mage.deck.Pioneer"),
    ("Constructed - Modern", "mage.deck.Modern"),
    ("Constructed - Legacy", "mage.deck.Legacy"),
    ("Constructed - Vintage", "mage.deck.Vintage"),
    ("Constructed - Pauper", "mage.deck.Pauper"),
    ("Constructed - Freeform", "mage.deck.Freeform"),
    ("Constructed - Freeform Unlimited", "mage.deck.FreeformUnlimited"),
];

#[derive(Clone, Debug)]
pub struct Rules {
    pub name: String,
    pub game: String,
    pub deck: String,
    pub free_mulligans: i32,
    /// As our own protocol has it: everybody sits where they are listed, and who passes with mana
    /// left is not asked whether they meant to. XMage shuffles the players and asks.
    pub plain: bool,
}
impl Rules {
    pub fn commander(seats: usize) -> Rules {
        let game = if seats > 2 { "Commander Free For All" } else { "Commander Two Player Duel" };
        // Rule 103.5c: with more than two players the first mulligan is free.
        Rules { name: "Commander".into(), game: game.into(), deck: "Variant Magic - Commander".into(), free_mulligans: (seats > 2) as i32, plain: false }
    }
}

/// The deck, and the Attractions that were listed in it, which are a deck of their own.
fn load_deck(vm: &mut Vm, deck: &Deck, owner: &V) -> R<(V, Vec<V>)> {
    let p = vm.prog.clone();
    let out = make(vm, "mage.cards.decks.Deck", &[])?;
    vm.roots.push(out.clone());
    let mut attractions = vec![];
    for (lines, to) in [(&deck.cards, "getCards"), (&deck.commanders, "getSideboard")] {
        let to = vm.call_str(&out, to, &[])?;
        for l in lines {
            let Some(i) = printing(&p, l) else { return Err(Exc::Fatal(format!("{} is not in the card data", l.name))) };
            let apart = attraction(&p, i);
            for _ in 0..l.count {
                let c = db::card(vm, i, owner)?;
                if apart {
                    vm.roots.push(c.clone());
                    attractions.push(c);
                } else {
                    vm.call_str(&to, "add", &[c])?;
                }
            }
        }
    }
    vm.roots.truncate(vm.roots.len() - 1 - attractions.len());
    Ok((out, attractions))
}
fn attraction(p: &Program, card: u32) -> bool {
    crate::vm::ours::attraction(p.data.cards().cards[card as usize].class.str())
}

/// What is wrong with a deck for a kind of game, in XMage's words.
pub fn faults(prog: &Arc<Program>, kind: &str, deck: &Deck) -> Result<Vec<String>, String> {
    let Some((_, class)) = DECKS.iter().find(|d| d.0 == kind) else { return Err(format!("no deck type {kind}")) };
    let mut vm = Vm::new(prog.clone());
    let go = |vm: &mut Vm| -> R<Vec<String>> {
        let owner = vm.uuid();
        let deck = load_deck(vm, deck, &owner)?.0;
        let judge = make(vm, class, &[])?;
        if vm.call_str(&judge, "validate", &[deck])?.truthy() {
            return Ok(vec![]);
        }
        let list = vm.call_str(&judge, "getErrorsListSorted", &[])?;
        let mut out = vec![];
        for e in crate::vm::jdk::items(vm, &list)? {
            let (who, what) = (vm.call_str(&e, "getGroup", &[])?, vm.call_str(&e, "getMessage", &[])?);
            out.push(format!("{}: {}", vm.str(&who)?, vm.str(&what)?));
        }
        Ok(out)
    };
    let mut out = go(&mut vm).map_err(|e| vm.describe(&e))?;
    out.extend(unknown_sheets(&deck.stickers));
    // A deck of any kind may have any number of them.
    if !kind.contains("Freeform") {
        out.extend(sticker_faults(&deck.stickers));
        out.extend(attraction_faults(deck, |l| printing(prog, l).filter(|&i| attraction(prog, i)).map(|i| prog.data.cards().cards[i as usize].name.as_str())));
    }
    Ok(out)
}
/// An Attraction deck of a constructed deck has at least ten cards, no two with the same name. It is
/// made of all the Attractions a deck has, wherever they are in it: `name` is what one is called.
fn attraction_faults<'n>(deck: &Deck, name: impl Fn(&Line) -> Option<&'n str>) -> Vec<String> {
    let mut out = vec![];
    let mut names: Vec<&str> = vec![];
    let mut count = 0;
    for l in deck.cards.iter().chain(&deck.commanders) {
        let Some(name) = name(l) else { continue };
        if l.count > 1 || names.contains(&name) {
            out.push(format!("Attractions: only one {name}"));
        }
        names.push(name);
        count += l.count;
    }
    if (1..10).contains(&count) {
        out.push(format!("Attractions: at least 10, not {count}"));
    }
    out
}
fn sheet(name: &str) -> Option<usize> {
    crate::vm::ours::sheets().iter().position(|k| k.eq_ignore_ascii_case(name))
}
fn unknown_sheets(stickers: &[String]) -> Vec<String> {
    stickers.iter().filter(|n| sheet(n).is_none()).map(|n| format!("Stickers: no sheet is called {n}")).collect()
}
/// Rule 123.2a: at least ten sheets, no two the same.
fn sticker_faults(stickers: &[String]) -> Vec<String> {
    let mut out = vec![];
    let mut found: Vec<usize> = stickers.iter().filter_map(|n| sheet(n)).collect();
    found.sort_unstable();
    if found.windows(2).any(|w| w[0] == w[1]) {
        out.push("Stickers: all sheets have to be different".into());
    }
    found.dedup();
    if !stickers.is_empty() && found.len() < 10 {
        out.push(format!("Stickers: at least 10 different sheets, not {}", found.len()));
    }
    out
}

/// Seats everyone at a match of XMage's own, and has it make the game.
fn setup(vm: &mut Vm, rules: &Rules, seats: &[Seat]) -> R<(V, Vec<u32>)> {
    let Some(kind) = GAMES.iter().find(|g| g.0 == rules.game) else { return Err(vm.fatal(format!("no game type {}", rules.game))) };
    let options = make(vm, "mage.game.match.MatchOptions", &[V::str(&rules.name), V::str(&rules.game), V::Bool(true)])?;
    let attack = constant(vm, "mage.constants.MultiplayerAttackOption", "MULTIPLE")?;
    let range = constant(vm, "mage.constants.RangeOfInfluence", "ALL")?;
    for (set, v) in [("setDeckType", V::str(&rules.deck)), ("setAttackOption", attack), ("setRange", range.clone()), ("setWinsNeeded", V::Int(1)), ("setFreeMulligans", V::Int(rules.free_mulligans))] {
        vm.call_str(&options, set, &[v])?;
    }
    let table = make(vm, kind.1, std::slice::from_ref(&options))?;
    vm.roots.push(table.clone());
    if rules.plain {
        host::call_static(vm, "convoke.Fixes", "keepSeats", &[])?;
    }
    let mut ids = vec![];
    for s in seats {
        let class = if s.skill.is_some() { "mage.player.ai.ComputerPlayerControllableProxy" } else { "mage.player.human.HumanPlayer" };
        let player = make(vm, class, &[V::str(&s.name), range.clone(), V::Int(s.skill.unwrap_or(1))])?;
        let id = vm.call_str(&player, "getId", &[])?;
        let data = host::call_static(vm, "mage.players.net.UserData", "getDefaultUserDataView", &[])?;
        if rules.plain {
            vm.call_str(&data, "setConfirmEmptyManaPool", &[V::Bool(false)])?;
        }
        vm.call_str(&player, "setUserData", &[data])?;
        let (deck, attractions) = load_deck(vm, &s.deck, &id)?;
        if !attractions.is_empty() {
            let attractions = vm.list(attractions);
            host::call_static(vm, "convoke.attractions.Attractions", "bring", &[id.clone(), attractions])?;
        }
        vm.call_str(&table, "addPlayer", &[player, deck])?;
        if !s.deck.stickers.is_empty() {
            let sheets = s.deck.stickers.iter().map(|n| V::str(n)).collect();
            let sheets = vm.list(sheets);
            host::call_static(vm, "convoke.stickers.Stickers", "bring", &[id.clone(), sheets])?;
        }
        let V::Id(id) = id else { return Err(vm.fatal("player id")) };
        ids.push(id);
    }
    vm.call_str(&table, "startMatch", &[])?;
    vm.call_str(&table, "startGame", &[])?;
    let game = vm.call_str(&table, "getGame", &[])?;
    let more = make(vm, "mage.game.GameOptions", &[])?;
    vm.call_str(&game, "setGameOptions", &[more])?;
    vm.roots.push(game.clone());
    for id in &ids {
        let p = vm.call_str(&game, "getPlayer", &[V::Id(*id)])?;
        vm.call_str(&p, "updateRange", std::slice::from_ref(&game))?;
    }
    Ok((game, ids))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_has_its_commanders_and_sticker_sheets_under_headings() {
        let d = Deck::parse("COMMANDER:\n1 Krenko, Mob Boss (M13) 138\n\nDeck\n1 _____ Goblin (UNF) 107\n30x Mountain\n\nStickers\nTrendy Circus Pirate\n1 Ancestral Hot Dog Minotaur\n\nSideboard\n1 Shock\nDuress\n").unwrap();
        assert_eq!(d.commanders.len(), 1);
        assert_eq!(d.cards.iter().map(|l| (l.count, l.name.as_str(), l.number.as_deref())).collect::<Vec<_>>(), [(1, "_____ Goblin", Some("107")), (30, "Mountain", None)]);
        assert_eq!(d.stickers, ["Trendy Circus Pirate", "Ancestral Hot Dog Minotaur"]);
        // Nobody would miss it.
        for no in ["1 Forest\nSol Ring", "Deck\nx1 Sol Ring", "Creatures (20)\n1 Shock"] {
            assert!(Deck::parse(no).is_err(), "{no}");
        }
    }

    #[test]
    fn a_name_can_be_read_in_the_log() {
        assert!(["ann", "Éowyn 2", &"x".repeat(60)].iter().all(|n| is_name(n)));
        assert!(["", "  ", "<b>x</b>", "a&b", &"x".repeat(61)].iter().all(|n| !is_name(n)));
    }

    #[test]
    fn a_deck_has_an_end() {
        assert!(!is_too_much([1500, 500].into_iter()) && !is_too_much([0; 2000].into_iter()));
        for much in [&[1500, 501][..], &[u64::MAX, u64::MAX], &[0; 2001]] {
            assert!(is_too_much(much.iter().copied()));
        }
    }

    #[test]
    fn sticker_sheets_are_ten_that_differ() {
        let all = crate::vm::ours::sheets();
        assert_eq!(sticker_faults(&[]), [""; 0]);
        assert_eq!(sticker_faults(&all[..10]), [""; 0]);
        let few = [all[0].to_lowercase(), all[0].clone(), "Nobody Knows This".into()];
        assert_eq!(unknown_sheets(&few), ["Stickers: no sheet is called Nobody Knows This"]);
        assert_eq!(sticker_faults(&few), ["Stickers: all sheets have to be different", "Stickers: at least 10 different sheets, not 1"]);
    }

    #[test]
    fn an_attraction_deck_is_ten_that_differ() {
        let all = ["Balloon Stand", "Bumper Cars", "Concession Stand", "Costume Shop", "Drop Tower", "Ferris Wheel", "Fortune Teller", "Garbage Fire", "Hall of Mirrors", "Trash Bin"];
        let lines = |of: &[(u32, &str)]| of.iter().map(|(count, name)| Line { count: *count, name: name.to_string(), set: None, number: None }).collect();
        let faults = |cards: &[(u32, &str)], commanders: &[(u32, &str)]| {
            attraction_faults(&Deck { cards: lines(cards), commanders: lines(commanders), stickers: vec![] }, |l| all.iter().copied().find(|n| *n == l.name))
        };
        assert_eq!(faults(&[(99, "Forest")], &[]), [""; 0]);
        let ten = all.map(|n| (1, n));
        assert_eq!(faults(&[&ten[..], &[(90, "Forest")]].concat(), &[]), [""; 0]);
        assert_eq!(faults(&[(1, "Trash Bin"), (2, "Drop Tower"), (1, "Trash Bin")], &[]), ["Attractions: only one Drop Tower", "Attractions: only one Trash Bin", "Attractions: at least 10, not 4"]);
        // Wherever they are in it.
        assert_eq!(faults(&ten, &[(1, "Trash Bin")]), ["Attractions: only one Trash Bin"]);
    }

    #[test]
    fn names_are_folded_as_xmage_has_them() {
        for (name, is) in [("Ratonhnhaké\u{a789}ton", "ratonhnhaketon"), ("Bespoke B\u{14d}", "bespoke bo"), ("Hamato Ninp\u{14d}", "hamato ninpo"), ("Juzám Djinn", "juzam djinn"), ("Fire / Ice", "fire // ice"), ("Urza\u{2019}s Saga", "urza's saga")] {
            assert_eq!(plain_name(name), is);
        }
    }
}
