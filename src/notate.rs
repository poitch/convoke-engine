//! A game written down for people, as docs/notation.md describes it, and read back from that.
//!
//! It is made from the log alone, so whoever follows a game can do the same. What a line of the log
//! says becomes a `Deed`; a turn is what was done in it; and the text is those turns, which `read`
//! turns into the same again.

use crate::proto::{event, Event};
use crate::see::Rounds;
use regex::Regex;
use std::sync::OnceLock;

/// Who sits where, in the order the game lists them.
#[derive(Clone, Debug, Default)]
pub struct Player {
    pub id: u32,
    pub name: String,
    pub commanders: Vec<String>,
}
/// What the log does not say.
#[derive(Clone, Debug, Default)]
pub struct About {
    pub kind: String,
    /// When it was dealt, in seconds since 1970.
    pub at: u64,
    pub players: Vec<Player>,
    /// How much life everyone has at the end, in the same order, and who won.
    pub lives: Vec<i32>,
    pub winners: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    Mulligan,
    Land(String),
    /// With what is not the usual about it, such as "from graveyard" or "X=3", and its targets.
    Cast { what: String, how: Vec<String>, at: Vec<Aim> },
    Use { what: String, how: Vec<String>, at: Vec<Aim>, text: String },
    /// How many of one name attack whom.
    Attack(Vec<(String, usize, Aim)>),
    /// Which creature blocks which.
    Block(Vec<(String, String)>),
    /// Abilities that triggered, and how often.
    Triggers(Vec<(String, usize, Vec<Aim>)>),
    /// Something else that did not follow by itself, and what made it happen. The text has no capitals,
    /// and what it is about does, which is how a reader tells them apart.
    Note { from: Option<String>, text: String, what: Vec<String> },
    /// The same several times over.
    Again(usize, Vec<Entry>),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Aim {
    /// By where they sit, from 1.
    Seat(usize),
    Thing(String),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Who, if it is not whose turn it is.
    pub by: Option<usize>,
    pub deed: Deed,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Round {
    /// 2.3 is the third player's second turn. An extra turn has the same number again. 0.0 is before the first.
    pub round: u32,
    pub place: usize,
    pub entries: Vec<Entry>,
    /// The life totals after it, by seat, if they changed. Nothing for those who are out.
    pub lives: Vec<Option<i32>>,
}

fn rule(cell: &'static OnceLock<Regex>, text: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(&text.replace("{P}", "\u{1}(\\d+)\u{2}").replace("{O}", "\u{3}([^\u{4}]*)\u{4}")).unwrap())
}
/// Whether a line is like this, and what stands in it: `{P}` is a player and `{O}` anything else with a name.
macro_rules! like {
    ($line:expr, $rule:literal) => {{
        static CELL: OnceLock<Regex> = OnceLock::new();
        rule(&CELL, $rule).captures($line).map(|c| c.iter().skip(1).map(|m| m.map_or("", |m| m.as_str())).collect::<Vec<_>>())
    }};
}

/// The line with players and names marked. Text and names take turns in it, so what cannot be seen any
/// more, and has no number, is still known by its place.
fn marked(e: &Event, players: &[Player]) -> String {
    // With no number at all, text before a name ends with a space, which a name does not.
    let first = e.words.iter().position(|w| w.object != 0).map_or_else(|| (e.words.len() < 2 || e.words[0].text.ends_with(' ')) as usize, |i| i % 2);
    let mut out = String::new();
    for (i, w) in e.words.iter().enumerate() {
        if players.iter().any(|p| p.id == w.object) {
            out += &format!("\u{1}{}\u{2}", w.object);
        } else if i % 2 == first {
            out += &format!("\u{3}{}\u{4}", w.text);
        } else {
            out += &w.text;
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

struct Writer<'a> {
    about: &'a About,
    /// The players in the order of their turns.
    order: Vec<u32>,
    rounds: Vec<Round>,
    /// The turns, also those that were skipped, and the number of the last that was not.
    turns: Rounds,
    number: u32,
    /// Whether an extra turn is about to begin.
    extra: bool,
    active: u32,
    lives: Vec<Option<i32>>,
    out: Vec<u32>,
    /// What X was said to be, and for what.
    x: Option<(String, String)>,
    /// Whom the attackers named next attack.
    under: Option<u32>,
    left: Vec<String>,
}

/// The log's lines with the players and the objects marked.
fn lines(about: &About, log: &[Event]) -> Vec<String> {
    log.iter().filter(|e| e.kind == event::Kind::KIND_LOG).map(|e| marked(e, &about.players)).collect()
}
/// Whose turn begins with this line, XMage's number of it, or none if it is skipped, and whether it is an
/// extra one. Of one that is skipped only the line before says that.
fn begins<'l>(l: &'l str, extra: &mut bool) -> Option<(&'l str, Option<u32>, bool)> {
    if like!(l, "^{P} takes an extra turn").is_some() {
        *extra = true;
        return None;
    }
    let turn = like!(l, "^TURN (\\d+)( \\(extra\\))? for {P}").map(|c| (c[2], c[0].parse().ok(), !c[1].is_empty()));
    let begun = turn.or_else(|| like!(l, "^{P} skips their turn").map(|c| (c[0], None, *extra)))?;
    *extra = false;
    Some(begun)
}
/// The players' ids from seat 1 on, in the order of their first usual turns, which may be skipped. Whoever
/// did not get to have one sits after the last who did, the way the players are listed.
fn order(about: &About, lines: &[String]) -> Vec<u32> {
    let (mut order, mut extra) = (vec![], false);
    for l in lines {
        if let Some((who, _, false)) = begins(l, &mut extra) {
            let id: u32 = who.parse().unwrap_or(0);
            if !order.contains(&id) {
                order.push(id);
            }
        }
    }
    let after = order.last().and_then(|id| about.players.iter().position(|p| p.id == *id)).map_or(0, |i| i + 1);
    let more: Vec<u32> = about.players.iter().cycle().skip(after).take(about.players.len()).map(|p| p.id).filter(|id| !order.contains(id)).collect();
    order.extend(more);
    order
}

/// The game's turns, and the lines of the log that nothing was made of though they are not known to be
/// of no use.
pub fn rounds(about: &About, log: &[Event]) -> (Vec<Round>, Vec<String>) {
    let lines = lines(about, log);
    let order = order(about, &lines);
    let mut w = Writer { about, lives: vec![None; order.len()], order, rounds: vec![Round::default()], turns: Rounds::default(), number: 0, extra: false, active: 0, out: vec![], x: None, under: None, left: vec![] };
    lines.iter().for_each(|l| w.line(l));
    if !about.lives.is_empty() {
        w.settle(&about.lives);
    }
    let Writer { mut rounds, left, .. } = w;
    rounds.iter_mut().for_each(|r| r.entries = folded(std::mem::take(&mut r.entries)));
    rounds.retain(|r| r.round > 0 || !r.entries.is_empty());
    (rounds, left)
}

impl Writer<'_> {
    fn seat(&self, id: &str) -> usize {
        id.parse().ok().and_then(|id: u32| self.order.iter().position(|o| *o == id)).map_or(0, |i| i + 1)
    }
    /// Life totals as the game lists them.
    fn settle(&mut self, listed: &[i32]) {
        let now: Vec<Option<i32>> = self.order.iter().map(|id| listed.get(self.about.players.iter().position(|p| p.id == *id)?).copied().filter(|_| !self.out.contains(id))).collect();
        if now != self.lives {
            if self.rounds.last().unwrap().round > 0 {
                self.rounds.last_mut().unwrap().lives = now.clone();
            }
            self.lives = now;
        }
    }
    fn add(&mut self, who: &str, deed: Deed) {
        let by = who.parse::<u32>().ok().filter(|id| *id != self.active).map(|_| self.seat(who));
        let all = &mut self.rounds.last_mut().unwrap().entries;
        // More of the same goes with what is there.
        if let Some(last) = all.last_mut().filter(|e| e.by == by) {
            match (&mut last.deed, &deed) {
                (Deed::Triggers(there), Deed::Triggers(new)) => {
                    for n in new {
                        match there.last_mut().filter(|t| t.0 == n.0 && t.2 == n.2) {
                            Some(t) => t.1 += n.1,
                            None => there.push(n.clone()),
                        }
                    }
                    return;
                }
                (Deed::Note { from, text, what }, Deed::Note { from: f, text: t, what: more }) if from == f && text == t && !more.is_empty() => return what.extend(more.iter().cloned()),
                _ => {}
            }
        }
        all.push(Entry { by, deed });
    }
    fn note(&mut self, who: &str, from: &str, text: &str, what: &[&str]) {
        let from = Some(from.to_string()).filter(|f| !f.is_empty());
        self.add(who, Deed::Note { from, text: text.into(), what: what.iter().map(|w| w.to_string()).collect() });
    }
    /// Something that was said or came up: a creature type, a side of a coin, a number.
    fn told(&mut self, who: &str, from: &str, verb: &str, what: &str) {
        let what = plain(what);
        if what.contains(char::is_uppercase) { self.note(who, from, verb, &[&what]) } else { self.note(who, from, format!("{verb} {what}").trim(), &[]) }
    }
    fn aims(&self, text: &str) -> Vec<Aim> {
        static CELL: OnceLock<Regex> = OnceLock::new();
        rule(&CELL, "{P}|{O}").captures_iter(text).map(|c| c.get(1).map_or_else(|| Aim::Thing(c[2].into()), |p| Aim::Seat(self.seat(p.as_str())))).collect()
    }
    fn x_of(&mut self, what: &str) -> Option<String> {
        let said = self.x.take()?;
        (said.0 == what).then(|| format!("X={}", said.1))
    }

    fn line(&mut self, l: &str) {
        if let Some((who, number, extra)) = begins(l, &mut self.extra) {
            let place = self.seat(who);
            // A turn that is skipped has the number of the next.
            self.turns.turn(number.unwrap_or(self.number.saturating_add(1)), place.max(1) - 1, self.order.len(), extra);
            let Some(number) = number else { return self.note(who, "", "skips their turn", &[]) };
            self.number = number;
            // How much life everyone has comes last.
            let listed: Vec<i32> = l.rsplit('(').next().unwrap_or("").trim_end_matches(')').split(" - ").filter_map(|n| n.trim().parse().ok()).collect();
            self.settle(&listed);
            self.rounds.push(Round { round: self.turns.now().round, place, ..Default::default() });
            self.active = who.parse().unwrap_or(0);
        } else if let Some(c) = like!(l, "^{P} decides to take mulligan") {
            self.add(c[0], Deed::Mulligan);
        } else if let Some(c) = like!(l, "^{P} plays {O}") {
            self.add(c[0], Deed::Land(c[1].into()));
        } else if let Some(c) = like!(l, "^{P} announces a value of (\\d+) for \\{X\\} \\(source: {O}\\)") {
            self.x = Some((c[2].into(), c[1].into()));
        } else if let Some(c) = like!(l, "^{P} casts {O}(.*)$") {
            let (what, rest) = (c[1], c[2]);
            // Where it comes from is said last, if it is said.
            let (rest, zone) = match rest.rsplit_once(" from ") {
                Some((a, z)) if !z.contains(['\u{1}', '\u{3}']) => (a, z.trim_start_matches("their ")),
                _ => (rest, "hand"),
            };
            let (head, aimed) = rest.split_once(" targeting ").unwrap_or((rest, ""));
            let mut how = vec![];
            for (is, says) in [(head.contains("using alternative casting costs"), "another cost"), (zone != "hand", &*format!("from {zone}"))] {
                if is {
                    how.push(says.to_string());
                }
            }
            if let Some(m) = like!(head, "\\((mode [^)]*)\\)") {
                how.push(m[0].into());
            }
            if let Some(m) = like!(head, " with ([^\u{3}(]+)") {
                how.push(m[0].trim().into());
            }
            how.extend(self.x_of(what));
            let at = self.aims(aimed);
            self.add(c[0], Deed::Cast { what: what.into(), how, at });
        } else if let Some(c) = like!(l, "^{P} activates: (.*) from {O}(.*)$") {
            let (what, at) = (c[2], self.aims(c[3]));
            let how = self.x_of(what).into_iter().collect();
            self.add(c[0], Deed::Use { what: what.into(), how, at, text: brief(c[1]) });
        } else if let Some(c) = like!(l, "^{P} - Ability triggers: {O} - (.*)$") {
            // A land that hurts when tapped is part of paying, which is left out.
            if !like!(c[2], "^Whenever {O} becomes tapped, it deals").is_some() {
                let at = c[2].rsplit_once(" - targeting ").map(|x| self.aims(x.1)).unwrap_or_default();
                self.add(c[0], Deed::Triggers(vec![(c[1].into(), 1, at)]));
            }
        } else if let Some(c) = like!(l, "^{P} attacks {P}(?:, {P})* with \\d+ creature") {
            self.under = c[1].parse().ok();
            if !matches!(self.rounds.last().unwrap().entries.last(), Some(Entry { deed: Deed::Attack(_), .. })) {
                self.add(c[0], Deed::Attack(vec![]));
            }
        } else if let Some(c) = like!(l, "^Attacked player: {P}") {
            self.under = c[0].parse().ok();
        } else if let Some(c) = like!(l, "^Attacker: {O} (?:\\([^)]*\\))?(.*)$") {
            let whom = self.under.unwrap_or(0).to_string();
            let aim = Aim::Seat(self.seat(&whom));
            let entries = &mut self.rounds.last_mut().unwrap().entries;
            if let Some(Deed::Attack(all)) = entries.iter_mut().rev().map(|e| &mut e.deed).find(|d| matches!(d, Deed::Attack(_))) {
                match all.iter_mut().find(|a| a.0 == c[0] && a.2 == aim) {
                    Some(a) => a.1 += 1,
                    None => all.push((c[0].into(), 1, aim)),
                }
            }
            let blocks: Vec<_> = self.aims(c[1]).into_iter().filter_map(|b| if let Aim::Thing(b) = b { Some((b, c[0].to_string())) } else { None }).collect();
            if !blocks.is_empty() {
                let by = Some(self.seat(&whom));
                match self.rounds.last_mut().unwrap().entries.last_mut() {
                    Some(Entry { by: b, deed: Deed::Block(all) }) if *b == by => all.extend(blocks),
                    _ => self.add(&whom, Deed::Block(blocks)),
                }
            }
        } else if let Some(c) = like!(l, "^{P} discards {O}(?: \\(source: {O}\\))?") {
            self.note(c[0], c[2], "discards", &[c[1]]);
        } else if let Some(c) = like!(l, "^{P} sacrificed {O} \\(source: {O}\\)") {
            // Something that sacrifices itself was used, and that is written.
            if c[1] != c[2] {
                self.note(c[0], c[2], "sacrifices", &[c[1]]);
            }
        } else if let Some(c) = like!(l, "^{P} (?:puts|moves) {O} from (\\w+)(?: zone)? (?:to|into|onto) (?:the |their )?(\\w+).*\\(source: {O}\\)") {
            let text = match (c[2], c[3].to_lowercase().as_str()) {
                ("library", "battlefield" | "hand") => "finds",
                ("library", "graveyard") => "mills",
                ("library", "exile") => "exiles",
                ("hand" | "graveyard" | "exile" | "command", "battlefield") => "puts into play",
                ("graveyard" | "exile", "hand") => "takes back",
                _ => return,
            };
            self.note(c[0], c[4], text, &[c[1]]);
        } else if let Some(c) = like!(l, "^{P} reveals (.+)$") {
            self.told(c[0], "", "reveals", c[1]);
        } else if let Some(c) = like!(l, "^\u{3}?([^\u{1}\u{3}\u{4}]*)\u{4}?: {P} has chosen (.+)$") {
            self.told(c[1], c[0], "chooses", c[2]);
        } else if let Some(c) = like!(l, "^{P} (flipped|won the|lost the|chose|surveils|scries|rolled|rerolls) ?(.*?)(?: \\(source: {O}\\))?$") {
            let (verb, what) = match c[1] {
                "won the" | "lost the" if c[2] != "flip" => return,
                "won the" => ("wins the flip", ""),
                "lost the" => ("loses the flip", ""),
                "flipped" => ("flips", c[2]),
                "chose" => ("chooses", c[2]),
                "rolled" => ("rolls", c[2]),
                verb => (verb, c[2]),
            };
            self.told(c[0], c[3], verb, what);
        } else if let Some(c) = like!(l, "^{O} is countered by {O}") {
            self.note("", c[1], "counters", &[c[0]]);
        } else if let Some(c) = like!(l, "^Storm: {O} will be copied (\\d+) time") {
            self.note("", c[0], &format!("copied {} times", c[1]), &[]);
        } else if let Some(c) = like!(l, "^(\\d+) was chosen at random") {
            self.note("", "", &format!("{} at random", c[0]), &[]);
        } else if let Some(c) = like!(l, "^{P} did not pay for {O} - (.*)$") {
            if !c[2].contains(" is untapped)") {
                self.note(c[0], c[1], "does not pay", &[]);
            }
        } else if let Some(c) = like!(l, "^{P} puts the (.+) sticker (.+) on {O}") {
            self.note(c[0], "", &format!("puts the {} sticker", plain(c[1])), &[c[2], c[3]]);
        } else if let Some(c) = like!(l, "^\\[Roll a (?:planar )?die\\] {P} rolled (.+?)(?: \\(source: {O}\\))?$") {
            // "a d6, result: 5", or "3d6, results: [4, 6], ignoring 1".
            let what = match c[1].split_once(", result") {
                Some((dice, results)) => {
                    let results = results.trim_start_matches("s: ").trim_start_matches(": ").replace(['[', ']'], "");
                    let (kept, lost) = results.split_once(", ignoring").map_or((&*results, ""), |x| x);
                    format!("{kept} on {dice}{}{lost}", if lost.is_empty() { "" } else { ", ignoring" })
                }
                None => c[1].into(),
            };
            self.told(c[0], c[2], "rolls", &what);
        } else if let Some(c) = like!(l, "^{P} visits ({O}.*)$") {
            let all = self.aims(c[1]);
            let names: Vec<&str> = all.iter().filter_map(|a| if let Aim::Thing(n) = a { Some(n.as_str()) } else { None }).collect();
            self.note(c[0], "", "visits", &names);
        } else if let Some(c) = like!(l, "^{P} claims the prize(?: \\(source: {O}\\))?") {
            self.note(c[0], c[1], "claims the prize", &[]);
        } else if let Some(c) = like!(l, "^{P} chooses {O}$") {
            self.note(c[0], "", "chooses", &[c[1]]);
        } else if let Some(c) = like!(l, "^{O} phased (out|in)$") {
            self.note("", "", &format!("phases {}", c[1]), &[c[0]]);
        } else if let Some(c) = like!(l, "^{O} has been fizzled") {
            self.note("", "", "fizzles", &[c[0]]);
        } else if let Some(c) = like!(l, "^{P} starts an additional (\\w+) phase") {
            self.note(c[0], "", &format!("starts an additional {} phase", c[1].to_lowercase()), &[]);
        } else if let Some(c) = like!(l, "^{P} takes an extra turn") {
            self.note(c[0], "", "takes an extra turn", &[]);
        } else if let Some(c) = like!(l, "^{P} (?:has lost the game|lost the game|has conceded|quits|was idle|has run out)") {
            let id = c[0].parse().unwrap_or(0);
            if !self.out.contains(&id) {
                self.out.push(id);
                self.note(c[0], "", "is out", &[]);
            }
        } else if let Some(c) = like!(l, "^{P} has won the game") {
            self.note(c[0], "", "wins", &[]);
        } else if !follows(l) {
            self.left.push(plain(l));
        }
    }
}

/// What need not be written, because it follows from what is, or says how something was paid for.
fn follows(l: &str) -> bool {
    static CELL: OnceLock<Regex> = OnceLock::new();
    const P: &str = concat!(
        "^{P} (?:draws |keeps hand|has joined|has the sticker sheets|has an Attraction deck|visits no Attraction|won the toss|chooses that|produces |loses \\d|gains \\d|creates |skips attack|searches |discards down|puts |moves |sacrificed )",
        "|^{P}'s library is shuffled|^Game has started|^Match score|^Attacker|combat damage to|untap during your untap step| deals? \\d+ damage|^{O} (?:died|was destroyed)|SBA:",
        "|Prevented ability of|could not be countered|did not pay|^{P} paid for |Blockers discarded|^{O} levelled up|^The (?:lowest|highest) number|^[^\u{1}]*: [^\u{1}]*$"
    );
    l.trim().is_empty() || rule(&CELL, P).is_match(l)
}
fn plain(l: &str) -> String {
    l.replace(['\u{3}', '\u{4}'], "").replace('\u{1}', "player ").replace('\u{2}', "").trim().into()
}
/// The beginning of what an ability does, enough to tell it from the card's others.
fn brief(text: &str) -> String {
    let text = plain(text).replace("; ", ", ").replace(": ", ", ");
    let text = text.split(". ").next().unwrap_or("").trim_end_matches('.');
    if text.chars().count() <= 60 {
        return text.into();
    }
    let cut: String = text.chars().take(60).collect();
    format!("{}...", cut.rsplit_once(' ').map_or(&*cut, |c| c.0).trim_end_matches(','))
}

/// What comes three times or more in a row is written once.
fn folded(all: Vec<Entry>) -> Vec<Entry> {
    let mut out = vec![];
    let mut i = 0;
    while i < all.len() {
        let mut best = (1, 1);
        for len in 1..=((all.len() - i) / 3).min(24) {
            let times = 1 + (1..).take_while(|n| all.get(i + n * len..i + (n + 1) * len).is_some_and(|x| *x == all[i..i + len])).count();
            if times >= 3 && times * len > best.0 * best.1 {
                best = (times, len);
            }
        }
        if best.0 >= 3 {
            out.push(Entry { by: None, deed: Deed::Again(best.0, all[i..i + best.1].to_vec()) });
        } else {
            out.push(all[i].clone());
        }
        i += best.0 * best.1;
    }
    out
}

// Writing.

/// A name as it is, or in quotes if something in it could be taken for the notation.
fn name(n: &str) -> String {
    let odd = [": ", "; ", " + ", " -> ", " x ", "(", "[", "\"", " -- "].iter().any(|m| n.contains(m)) || !n.starts_with(|c: char| c.is_uppercase() || c == '_' || c == '+') || count(n).1 > 1;
    if odd { format!("\"{}\"", n.replace('"', "\"\"")) } else { n.into() }
}
/// Without an "x3" at the end, and that number.
fn count(n: &str) -> (&str, usize) {
    n.rsplit_once(" x").and_then(|(a, b)| Some((a, b.parse().ok()?))).unwrap_or((n, 1))
}
fn aim(a: &Aim) -> String {
    match a {
        Aim::Seat(n) => format!("@{n}"),
        Aim::Thing(n) => name(n),
    }
}
fn list<T>(all: &[T], f: impl Fn(&T) -> String) -> String {
    all.iter().map(f).collect::<Vec<_>>().join(" + ")
}
fn aims(at: &[Aim]) -> String {
    if at.is_empty() { String::new() } else { format!(" ({})", list(at, aim)) }
}
fn hows(how: &[String]) -> String {
    if how.is_empty() { String::new() } else { format!(" [{}]", how.join(", ")) }
}
fn times(n: usize) -> String {
    if n > 1 { format!(" x{n}") } else { String::new() }
}
impl std::fmt::Display for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(n) = self.by {
            write!(f, "@{n} ")?;
        }
        match &self.deed {
            Deed::Mulligan => write!(f, "mulligan"),
            Deed::Land(n) => write!(f, "land {}", name(n)),
            Deed::Cast { what, how, at } => write!(f, "cast {}{}{}", name(what), hows(how), aims(at)),
            Deed::Use { what, how, at, text } => write!(f, "use {}{}{}: {text}", name(what), hows(how), aims(at)),
            Deed::Attack(all) => write!(f, "attack {}", list(all, |(n, k, whom)| format!("{}{} -> {}", name(n), times(*k), aim(whom)))),
            Deed::Block(all) => write!(f, "block {}", list(all, |(b, a)| format!("{} x {}", name(b), name(a)))),
            Deed::Triggers(all) => write!(f, "> {}", list(all, |(n, k, at)| format!("{}{}{}", name(n), times(*k), aims(at)))),
            Deed::Note { from, text, what } => {
                write!(f, "> ")?;
                if let Some(n) = from {
                    write!(f, "{}: ", name(n))?;
                }
                write!(f, "{text}{}{}", if what.is_empty() { "" } else { " " }, list(what, |n| name(n)))
            }
            Deed::Again(n, all) => write!(f, "{n} times {{ {} }}", all.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ")),
        }
    }
}

/// The whole file.
pub fn write(about: &About, log: &[Event]) -> String {
    let (rounds, _) = rounds(about, log);
    let seats: Vec<&Player> = order(about, &lines(about, log)).iter().filter_map(|id| about.players.iter().find(|p| p.id == *id)).collect();
    let quoted = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    let mut out = format!("[Game {}]\n[Date \"{}\"]\n", quoted(&about.kind), day(about.at));
    for (n, p) in seats.iter().enumerate() {
        out += &format!("[Seat {} {}{}]\n", n + 1, quoted(&p.name), p.commanders.iter().map(|c| format!(" {}", quoted(c))).collect::<String>());
    }
    let won: Vec<String> = seats.iter().enumerate().filter(|(_, p)| about.winners.contains(&p.id)).map(|(n, _)| (n + 1).to_string()).collect();
    if !won.is_empty() {
        out += &format!("[Won {}]\n", won.join(" "));
    }
    out += "\n";
    out += &text(&rounds);
    out
}
/// The turns.
pub fn text(rounds: &[Round]) -> String {
    const WIDE: usize = 100;
    let mut out = String::new();
    for r in rounds {
        let mut lines: Vec<String> = vec![];
        let mut joins = false;
        for e in &r.entries {
            let own = e.by.is_none() && matches!(e.deed, Deed::Land(_) | Deed::Cast { .. } | Deed::Use { .. });
            let t = e.to_string();
            match lines.last_mut().filter(|l| own && joins && l.chars().count() + t.chars().count() < WIDE) {
                Some(l) => *l += &format!("; {t}"),
                None => lines.push(t),
            }
            joins = own;
        }
        if !r.lives.is_empty() {
            lines.push(format!("= {}", r.lives.iter().map(|l| l.map_or("-".into(), |l| l.to_string())).collect::<Vec<_>>().join(" ")));
        }
        let label = if r.round == 0 { "0".into() } else { format!("{}.{}", r.round, r.place) };
        for (i, l) in lines.iter().enumerate() {
            out += &format!("{:<5} {l}\n", if i == 0 { &label } else { "" });
        }
        if lines.is_empty() {
            out += &format!("{label}\n");
        }
    }
    out
}
/// A day the way the calendar has it, from the seconds since 1970.
fn day(at: u64) -> String {
    let (y, m, d) = crate::live::day(at);
    format!("{y:04}-{m:02}-{d:02}")
}

// Reading.

struct Text<'a>(&'a str);
impl Text<'_> {
    fn eat(&mut self, t: &str) -> bool {
        let there = self.0.strip_prefix(t);
        self.0 = there.unwrap_or(self.0);
        there.is_some()
    }
    fn number(&mut self) -> Option<usize> {
        let n = self.0.len() - self.0.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        a.parse().ok()
    }
    /// Up to the first of these.
    fn until(&mut self, marks: &[&str]) -> String {
        let end = marks.iter().filter_map(|m| self.0.find(m)).min().unwrap_or(self.0.len());
        let (a, b) = self.0.split_at(end);
        self.0 = b;
        a.into()
    }
    /// A name, and how many there are of it.
    fn name(&mut self) -> Result<(String, usize), String> {
        let n = if self.eat("\"") {
            let mut n = String::new();
            loop {
                n += &self.until(&["\""]);
                if !self.eat("\"") {
                    return Err("a quote is not closed".into());
                }
                if !self.eat("\"") {
                    break;
                }
                n.push('"');
            }
            n
        } else {
            let n = self.until(&[": ", "; ", " + ", " -> ", " x ", " (", ")", " [", " }"]);
            let (a, k) = count(&n);
            if a.is_empty() {
                return Err(format!("no name before {:?}", self.0));
            }
            return Ok((a.into(), k));
        };
        let many = if self.0.starts_with(" x") && self.0[2..].starts_with(|c: char| c.is_ascii_digit()) { self.eat(" x").then(|| self.number()).flatten().unwrap_or(1) } else { 1 };
        Ok((n, many))
    }
    fn aim(&mut self) -> Result<Aim, String> {
        if self.eat("@") { self.number().map(Aim::Seat).ok_or_else(|| "@ whom?".into()) } else { Ok(Aim::Thing(self.name()?.0)) }
    }
    fn list<T>(&mut self, mut f: impl FnMut(&mut Self) -> Result<T, String>) -> Result<Vec<T>, String> {
        let mut all = vec![f(self)?];
        while self.eat(" + ") {
            all.push(f(self)?);
        }
        Ok(all)
    }
    fn how(&mut self) -> Result<Vec<String>, String> {
        if !self.eat(" [") {
            return Ok(vec![]);
        }
        let all = self.until(&["]"]);
        if self.eat("]") { Ok(all.split(", ").map(String::from).collect()) } else { Err("a [ is not closed".into()) }
    }
    fn aims(&mut self) -> Result<Vec<Aim>, String> {
        if !self.eat(" (") {
            return Ok(vec![]);
        }
        let all = self.list(Self::aim)?;
        if self.eat(")") { Ok(all) } else { Err("a ( is not closed".into()) }
    }
    fn entry(&mut self) -> Result<Entry, String> {
        const END: [&str; 2] = ["; ", " }"];
        let by = if self.eat("@") { Some(self.number().ok_or("@ whom?")?) } else { None };
        if by.is_some() && !self.eat(" ") {
            return Err("nothing after @".into());
        }
        let deed = if self.eat("mulligan") {
            Deed::Mulligan
        } else if self.eat("land ") {
            Deed::Land(self.name()?.0)
        } else if self.eat("cast ") {
            Deed::Cast { what: self.name()?.0, how: self.how()?, at: self.aims()? }
        } else if self.eat("use ") {
            let (what, how, at) = (self.name()?.0, self.how()?, self.aims()?);
            Deed::Use { what, how, at, text: if self.eat(": ") { self.until(&END) } else { String::new() } }
        } else if self.eat("attack") {
            let one = |t: &mut Self| {
                let (n, k) = t.name()?;
                if t.eat(" -> ") { Ok((n, k, t.aim()?)) } else { Err("attacks whom?".into()) }
            };
            Deed::Attack(if self.eat(" ") && !self.0.is_empty() { self.list(one)? } else { vec![] })
        } else if self.eat("block ") {
            Deed::Block(self.list(|t| {
                let b = t.name()?.0;
                if t.eat(" x ") { Ok((b, t.name()?.0)) } else { Err("blocks what?".into()) }
            })?)
        } else if self.eat("> ") {
            let named = self.0.starts_with(|c: char| c.is_uppercase() || "_+\"".contains(c));
            let mut from = None;
            let was = self.0;
            if named {
                let (n, _) = self.name()?;
                if self.eat(": ") {
                    from = Some(n);
                } else {
                    self.0 = was;
                }
            }
            if named && from.is_none() {
                Deed::Triggers(self.list(|t| {
                    let (n, k) = t.name()?;
                    Ok((n, k, t.aims()?))
                })?)
            } else {
                // Its words go on until something has a name.
                let end = self.0.find(|c: char| c.is_uppercase() || c == '"' || c == '_').unwrap_or(self.0.len());
                let text = self.until(&[END[0], END[1], &self.0[end..]].map(|m| if m.is_empty() { END[0] } else { m }));
                Deed::Note { from, text: text.trim_end().into(), what: if self.0.is_empty() || END.iter().any(|m| self.0.starts_with(m)) { vec![] } else { self.list(|t| t.name().map(|n| n.0))? } }
            }
        } else if let Some(n) = self.number() {
            if !self.eat(" times { ") {
                return Err(format!("{n} what?"));
            }
            let mut all = vec![self.entry()?];
            while self.eat("; ") {
                all.push(self.entry()?);
            }
            if !self.eat(" }") {
                return Err("a { is not closed".into());
            }
            Deed::Again(n, all)
        } else {
            return Err(format!("what is {:?}?", self.0.chars().take(40).collect::<String>()));
        };
        Ok(Entry { by, deed })
    }
}

/// The turns of a game that was written down.
pub fn read(text: &str) -> Result<Vec<Round>, String> {
    let mut out: Vec<Round> = vec![];
    for (i, line) in text.lines().enumerate() {
        if line == "[Diary]" {
            break;
        }
        let bare = line.split(" -- ").next().unwrap_or("").trim_end();
        if bare.trim().is_empty() || bare.starts_with('[') {
            continue;
        }
        let bad = |e: String| format!("line {}: {e}", i + 1);
        let (label, rest) = bare.split_at(bare.find(' ').unwrap_or(bare.len()));
        if !label.is_empty() {
            let (r, p) = label.split_once('.').unwrap_or((label, "0"));
            let (Ok(round), Ok(place)) = (r.parse(), p.parse()) else { return Err(bad(format!("{label} is no turn"))) };
            out.push(Round { round, place, ..Default::default() });
        }
        let Some(now) = out.last_mut() else { return Err(bad("something before the first turn".into())) };
        let mut t = Text(rest.trim_start());
        if t.eat("= ") {
            now.lives = t.0.split(' ').map(|n| if n == "-" { Ok(None) } else { n.parse().map(Some) }).collect::<Result<_, _>>().map_err(|_| bad("odd life totals".into()))?;
            continue;
        }
        while !t.0.is_empty() {
            now.entries.push(t.entry().map_err(bad)?);
            if !t.0.is_empty() && !t.eat("; ") {
                return Err(bad(format!("what is {:?}?", t.0)));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::Words;

    /// A line of the log: `<name>` names something, and `<@7>` the player with that number.
    fn say(t: &str) -> Event {
        let mut words = vec![];
        for (i, part) in t.split(['<', '>']).enumerate().filter(|p| !p.1.is_empty()) {
            let who = part.strip_prefix('@').filter(|_| i % 2 == 1);
            words.push(Words { text: who.map_or(part.into(), |w| format!("P{w}")), object: if i % 2 == 0 { 0 } else { who.map_or(500, |w| w.parse().unwrap()) }, ..Default::default() });
        }
        Event { kind: event::Kind::KIND_LOG.into(), words, ..Default::default() }
    }
    fn game(log: &str) -> (About, Vec<Event>) {
        let players = [7, 8, 9].map(|id| Player { id, name: format!("P{id}"), commanders: vec![] }).to_vec();
        (About { kind: "Commander".into(), at: 1_798_327_712, players, ..Default::default() }, log.lines().map(|l| say(l.trim())).collect())
    }
    fn body(log: &str) -> String {
        let (about, log) = game(log);
        let (rounds, left) = rounds(&about, &log);
        assert_eq!(left, Vec::<String>::new());
        let t = text(&rounds);
        assert_eq!(read(&t).unwrap(), rounds, "{t}");
        t
    }

    #[test]
    fn seats_are_numbered_by_who_begins() {
        let log = "TURN 1 for <@8> (40 - 40 - 40)\n<@8> plays <Mountain>\nTURN 2 for <@9> (40 - 40 - 40)\nTURN 3 for <@7> (40 - 38 - 40)\n<@7> casts <Sol Ring> from hand\nTURN 4 for <@8> (40 - 38 - 40)";
        assert_eq!(body(log), "1.1   land Mountain\n1.2   = 38 40 40\n1.3   cast Sol Ring\n2.1\n");
        let (about, log) = game(log);
        assert!(write(&about, &log).starts_with("[Game \"Commander\"]\n[Date \"2026-12-26\"]\n[Seat 1 \"P8\"]\n[Seat 2 \"P9\"]\n[Seat 3 \"P7\"]\n\n1.1 "));
    }
    #[test]
    fn an_extra_turn_is_of_the_round_it_is_in() {
        // XMage's own lines: T is a turn, X an extra one, S one that is skipped, N an extra one that is, and E one that is only said.
        let of = |turns: &str| body(&turns.split(' ').map(|t| {
            let (kind, who, number) = (&t[..1], &t[1..2], &t[2..]);
            match kind {
                "T" => format!("TURN {number} for <@{who}> (40 - 40 - 40)"),
                "X" => format!("<@{who}> takes an extra turn\nTURN {number} (extra) for <@{who}> (40 - 40 - 40)"),
                "E" => format!("<@{who}> takes an extra turn"),
                "S" => format!("<@{who}> skips their turn"),
                _ => format!("<@{who}> takes an extra turn\n<@{who}> skips their turn"),
            }
        }).collect::<Vec<_>>().join("\n")).lines().filter_map(|l| l.split(' ').next().filter(|n| !n.is_empty()).map(String::from)).collect::<Vec<_>>().join(" ");
        // Somebody has one right away, somebody who had theirs already, and somebody who has it yet to come.
        assert_eq!(of("T71 X72 T83 X74 T95 T76 X97 T88 T99 T710"), "1.1 1.1 1.2 1.1 1.3 2.1 2.3 2.2 2.3 3.1");
        // The same in the first round, where somebody else skips theirs, and the seats are not as listed.
        assert_eq!(of("T81 X92 S7 T93 T84 T75"), "1.1 1.3 1.3 2.1 2.2");
        // Somebody skips the first turn they would have.
        assert_eq!(of("T71 S8 T92 T73"), "1.1 1.3 2.1");
        // With only two left, whoever goes on when the other skips theirs is in the next round. Of an extra
        // turn that is skipped nothing is left.
        assert_eq!(of("T71 T82 S9 T73 S8 S9 T74 S8 N7 S9 T75"), "1.1 1.2 2.1 3.1 4.1");
        // Everybody skips theirs, and it is the turn of whoever would have had it.
        assert_eq!(of("T71 T82 T93 S7 S8 S9 T74"), "1.1 1.2 1.3 3.1");
        // A move breaks after a turn has begun, and is made again.
        assert_eq!(of("T71 T82 T82 T93 T74 X75 X75 T86"), "1.1 1.2 1.2 1.3 2.1 2.1 2.1 2.2");
        // It breaks before an extra turn has begun, and then there is none.
        assert_eq!(of("T71 E7 T82 T93 T74"), "1.1 1.2 1.3 2.1");
    }
    #[test]
    fn what_is_unusual_about_a_spell_is_said() {
        let log = "TURN 1 for <@7> (40 - 40 - 40)
            <@7> announces a value of 3 for {X} (source: <Whir of Invention>)
            <@7> casts <Whir of Invention> from hand
            <@7> casts <Snapback> using alternative casting costs targeting <Delighted Halfling> from hand
            <@8> casts <Red Elemental Blast> (mode 2) targeting <Whir of Invention> from hand
            <Whir of Invention> is countered by <Red Elemental Blast>
            <@7> casts <Ragavan, Nimble Pilferer> with Dash from command
            <@7> casts <Lava Dart> targeting <@9> from graveyard
            <@7> casts <Erase (Not the Urza's Legacy One)> from hand";
        assert_eq!(
            body(log),
            "1.1   cast Whir of Invention [X=3]; cast Snapback [another cost] (Delighted Halfling)
      @2 cast Red Elemental Blast [mode 2] (Whir of Invention)
      > Red Elemental Blast: counters Whir of Invention
      cast Ragavan, Nimble Pilferer [from command, Dash]; cast Lava Dart [from graveyard] (@3)
      cast \"Erase (Not the Urza's Legacy One)\"\n"
        );
    }
    #[test]
    fn a_fight_says_who_attacks_whom_and_what_blocks() {
        let log = "TURN 1 for <@7> (40 - 40 - 40)
            <@7> attacks <@8> with 2 creatures
            <@7> attacks <@9> with 1 creature
            <@7> - Ability triggers: <Hellrider> - Whenever a creature you control attacks, <Hellrider> deals 1 damage.
            Attacked player: <@8>
            Attacker: <Goblin Token> (1/1) unblocked
            Attacker: <Goblin Token> (1/1) unblocked
            Attacked player: <@9>
            Attacker: <Hellrider> (4/3) blocked by <Wall of Omens> (0/4) <Bear> (2/2) 
            TURN 2 for <@8> (40 - 38 - 40)";
        assert_eq!(body(log), "1.1   attack Goblin Token x2 -> @2 + Hellrider -> @3\n      > Hellrider\n      @3 block Wall of Omens x Hellrider + Bear x Hellrider\n      = 40 38 40\n1.2\n");
    }
    #[test]
    fn an_attack_on_two_at_once_is_one() {
        let log = "TURN 1 for <@7> (40 - 40 - 40)
            <@7> attacks <@9>, <@8> with 2 creatures
            Attacked player: <@9>
            Attacker: <Hellrider> (4/3) unblocked
            Attacked player: <@8>
            Attacker: <Bear> (2/2) unblocked
            TURN 2 for <@8> (40 - 38 - 36)";
        assert_eq!(body(log), "1.1   attack Hellrider -> @3 + Bear -> @2\n      = 40 38 36\n1.2\n");
    }
    #[test]
    fn attractions_say_what_was_rolled_and_visited() {
        let log = "TURN 1 for <@7> (40 - 40 - 40)
            <@7> has an Attraction deck of 10
            [Roll a die] <@7> rolled a d6, result: 6
            <@7> visits <Pick-a-Beeble> and <Trash Bin>
            [Roll a die] <@7> rolled 3d6, results: [4, 6], ignoring 1 (source: <Pick-a-Beeble>)
            <@7> claims the prize (source: <Pick-a-Beeble>)
            <@7> puts <Tunnel of Love> from command onto the Battlefield (source: <Pick-a-Beeble>)
            [Roll a die] <@8> rolled a d6, result: 1
            <@8> visits no Attraction";
        let (about, all) = game(log);
        let (rounds, left) = rounds(&about, &all);
        assert_eq!(left, Vec::<String>::new());
        assert_eq!(read(&text(&rounds)).unwrap(), rounds);
        assert_eq!(
            text(&rounds),
            "1.1   > rolls 6 on a d6
      > visits Pick-a-Beeble + Trash Bin
      > Pick-a-Beeble: rolls 4, 6 on 3d6, ignoring 1
      > Pick-a-Beeble: claims the prize
      > Pick-a-Beeble: puts into play Tunnel of Love
      @2 > rolls 1 on a d6\n"
        );
    }
    #[test]
    fn a_loop_is_written_once() {
        let round = "<@7> activates: untap target artifact. from <Clock of Omens> targeting <Roaming Throne>\n<@7> - Ability triggers: <Magda, Brazen Outlaw> - Whenever a Dwarf you control becomes tapped, create a Treasure token.\n<@7> - Ability triggers: <Magda, Brazen Outlaw> - Whenever a Dwarf you control becomes tapped, create a Treasure token.\n";
        let log = format!("TURN 1 for <@7> (40 - 40 - 40)\n{}", round.repeat(100));
        assert_eq!(body(&log), "1.1   100 times { use Clock of Omens (Roaming Throne): untap target artifact; > Magda, Brazen Outlaw x2 }\n");
    }
    #[test]
    fn chance_and_choice_are_said_and_what_follows_is_not() {
        let log = "<@9> decides to take mulligan
            TURN 1 for <@7> (40 - 40 - 40)
            <Cavern of Souls>: <@7> has chosen Goblin
            <@7> discards <Island> (source: <Windfall>)
            <@7> discards <Force of Will> (source: <Windfall>)
            <@8> discards <Fury> (source: <Windfall>)
            <@7> puts <Volcanic Island> from library onto the Battlefield (source: <Misty Rainforest>)
            <@7> flipped Tails (source: <Ral, Monsoon Mage>)
            <@7> lost the flip (source: <Ral, Monsoon Mage>)
            <@7> sacrificed <Lotus Petal> (source: <Lotus Petal>)
            <@7> loses 1 life from <City of Brass>
            <@7> - Ability triggers: <City of Brass> - Whenever <City of Brass> becomes tapped, it deals 1 damage to you.
            <@9> has lost the game
            <@7> has won the game";
        let (about, all) = game(log);
        let (rounds, left) = rounds(&about, &all);
        // A name before the colon that is not marked as one is read as well.
        assert_eq!(left, Vec::<String>::new());
        assert_eq!(read(&text(&rounds)).unwrap(), rounds);
        assert_eq!(
            text(&rounds),
            "0     @3 mulligan
1.1   > Cavern of Souls: chooses Goblin
      > Windfall: discards Island + Force of Will
      @2 > Windfall: discards Fury
      > Misty Rainforest: finds Volcanic Island
      > Ral, Monsoon Mage: flips Tails
      > Ral, Monsoon Mage: loses the flip
      @3 > is out
      > wins\n"
        );
    }
    #[test]
    fn what_cannot_be_read_says_where() {
        assert_eq!(read("1.1  land Island; jump\n").unwrap_err(), "line 1: what is \"jump\"?");
        assert_eq!(read("cast Opt").unwrap_err(), "line 1: cast is no turn");
        let rounds = read("1.1  cast Opt -- drew a card\n[Diary]\nanything").unwrap();
        let deeds: Vec<&Deed> = rounds.iter().flat_map(|r| &r.entries).map(|e| &e.deed).collect();
        assert_eq!(deeds, [&Deed::Cast { what: "Opt".into(), how: vec![], at: vec![] }]);
    }
}
