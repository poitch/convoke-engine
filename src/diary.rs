//! A game's diary: what it was dealt from, and then every move that reached it, a line of JSON each.
//! The same start and the same moves make the same game, so a diary is enough to have it again,
//! on another machine too, as long as the rules and cards are the same. Each move also says how the
//! game stood before it, so that one which comes out differently is noticed.
use crate::auto::Manner;
use crate::desk::{Desk, Lap};
use crate::game::{Deck, Game, Line, Rules, Seat};
use crate::java::sym::{intern, Sym};
use crate::live::{self, Live};
use crate::vm::program::Program;
use crate::vm::run::Answer;
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

pub const MANA: &[&str] = &["WHITE", "BLUE", "BLACK", "RED", "GREEN", "COLORLESS"];

/// Something somebody did to a game.
pub enum Move {
    Answer(Answer),
    /// An answer that names a thing in the game.
    Named(String),
    /// Mana of a colour, from that player's pool.
    Mana(Sym, String),
    Act(Sym, Option<String>),
    /// How much they want to be asked. Not a move, but the game goes another way for it.
    Settings(Manner),
    Watch,
    Leave,
}
impl Move {
    /// Reads the `kind`, `value`, `data` and `playerId` of a request.
    pub fn read(r: &Value) -> Result<Move, String> {
        let v = r.get("value").unwrap_or(&Value::Null);
        let word = v.as_str().map(str::to_string);
        let of = |key: &str| r.get(key).and_then(Value::as_str).map(str::to_string);
        Ok(match r.get("kind").and_then(Value::as_str).ok_or("missing kind")? {
            "uuid" => word.map_or(Move::Answer(Answer::Text(None)), Move::Named),
            "boolean" => Move::Answer(Answer::Bool(v.as_bool().ok_or("missing value")?)),
            "integer" => Move::Answer(Answer::Int(v.as_i64().or_else(|| v.as_str()?.parse().ok()).ok_or("missing value")? as i32)),
            "string" => Move::Answer(Answer::Text(word)),
            "manaType" => {
                let color = word.filter(|c| MANA.contains(&c.as_str())).ok_or("no such mana")?;
                Move::Mana(intern(&color), of("playerId").ok_or("missing playerId")?)
            }
            "action" => Move::Act(intern(&word.ok_or("missing value")?), of("data")),
            "settings" => Move::Settings(Manner::read(v).ok_or("missing value")?),
            "watch" => Move::Watch,
            "leave" => Move::Leave,
            k => return Err(format!("unknown send kind {k}")),
        })
    }
    /// As the game takes it, if it answers a question.
    pub fn answer(&self, l: &Live) -> Option<Answer> {
        Some(match self {
            Move::Answer(Answer::Id(n)) => Answer::Id(*n),
            Move::Answer(Answer::Bool(b)) => Answer::Bool(*b),
            Move::Answer(Answer::Int(n)) => Answer::Int(*n),
            Move::Answer(Answer::Text(t)) => Answer::Text(t.clone()),
            Move::Named(id) => l.named(id),
            Move::Mana(c, _) => Answer::Mana(*c, 0),
            _ => return None,
        })
    }
    pub fn make(self, l: &mut Live, user: &str) {
        match self {
            Move::Answer(a) => l.answer(user, a),
            Move::Named(id) => l.answer(user, l.named(&id)),
            Move::Mana(color, from) => {
                if let Answer::Id(p) = l.named(&from) {
                    l.answer(user, Answer::Mana(color, p));
                }
            }
            Move::Act(what, about) => l.act(user, what, about),
            Move::Settings(m) => l.manner(user, m),
            Move::Watch => l.watch(user),
            Move::Leave => l.leave(user),
        }
    }
}

/// What a game is dealt from.
pub struct Start {
    pub rules: Rules,
    pub seats: Vec<Seat>,
    pub seed: u64,
    pub secret: u64,
    /// The most objects it may hold, and how much a computer player may think.
    pub room: usize,
    pub think: u64,
    /// When it was dealt, in seconds since 1970.
    pub at: u64,
}
impl Start {
    /// The game, and who sits at it: nobody where a computer does.
    pub fn deal(&self, prog: &Arc<Program>, send: live::Send) -> Result<Live, String> {
        let (game, users) = self.game(prog)?;
        Ok(Live::new(game, &users, send))
    }
    /// The same, shown at a desk.
    pub fn deal_at(&self, prog: &Arc<Program>, desk: Arc<Mutex<Desk>>) -> Result<Live, String> {
        let (game, users) = self.game(prog)?;
        Ok(Live::at_desk(game, &users, desk))
    }
    fn game(&self, prog: &Arc<Program>) -> Result<(Game, Vec<Option<String>>), String> {
        let mut game = Game::new(prog.clone(), &self.rules, &self.seats, self.seed, self.secret)?;
        game.vm.room = self.room;
        game.vm.hour = (self.at / 3600 % 24) as i32;
        if self.seats.iter().any(|s| s.skill.is_some()) {
            game.vm.room *= 3;
            game.vm.think = self.think;
        }
        Ok((game, self.seats.iter().map(|s| s.skill.is_none().then(|| s.name.clone())).collect()))
    }
    fn write(&self) -> Value {
        let lines = |l: &[Line]| l.iter().map(|l| json!([l.count, l.name, l.set, l.number])).collect::<Vec<_>>();
        let seats: Vec<Value> = self.seats.iter().map(|s| json!({"name": s.name, "skill": s.skill, "commanders": lines(&s.deck.commanders), "cards": lines(&s.deck.cards), "stickers": s.deck.stickers})).collect();
        let r = &self.rules;
        // As text, because not everything that reads JSON can hold 64 bits.
        json!({"rules": [r.name, r.game, r.deck, r.free_mulligans, r.plain], "seats": seats, "seed": self.seed.to_string(), "secret": self.secret.to_string(), "room": self.room, "think": self.think, "at": self.at})
    }
    fn read(v: &Value) -> Option<Start> {
        let text = |v: &Value| v.as_str().map(str::to_string);
        let lines = |v: &Value| -> Option<Vec<Line>> {
            v.as_array()?.iter().map(|l| Some(Line { count: l[0].as_u64()? as u32, name: text(&l[1])?, set: text(&l[2]), number: text(&l[3]) })).collect()
        };
        // Diaries from before there were any have none.
        let sheets = |v: &Value| v.as_array().map_or(vec![], |a| a.iter().filter_map(text).collect());
        let seat = |s: &Value| Some(Seat { name: text(&s["name"])?, skill: s["skill"].as_i64().map(|n| n as i32), deck: Deck { commanders: lines(&s["commanders"])?, cards: lines(&s["cards"])?, stickers: sheets(&s["stickers"]) } });
        let r = &v["rules"];
        Some(Start {
            rules: Rules { name: text(&r[0])?, game: text(&r[1])?, deck: text(&r[2])?, free_mulligans: r[3].as_i64()? as i32, plain: r[4].as_bool().unwrap_or(false) },
            seats: v["seats"].as_array()?.iter().map(seat).collect::<Option<_>>()?,
            seed: v["seed"].as_str()?.parse().ok()?,
            secret: v["secret"].as_str()?.parse().ok()?,
            room: v["room"].as_u64()? as usize,
            think: v["think"].as_u64()?,
            at: v["at"].as_u64().unwrap_or(0),
        })
    }
}

/// Who may do what in a game that is played by the new protocol.
#[derive(Clone, Debug, PartialEq)]
pub struct Keys {
    /// Those who watch see every hand.
    pub open: bool,
    pub seats: Vec<String>,
    pub watch: String,
}

/// The table a game is played at, as far as it matters once the game is on.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub table: String,
    pub game: String,
    pub chat: String,
    pub owner: String,
    pub watchable: bool,
    pub keys: Option<Keys>,
}
impl Place {
    fn write(&self) -> Value {
        let mut out = json!([self.table, self.game, self.chat, self.owner, self.watchable]);
        if let (Some(k), Some(out)) = (&self.keys, out.as_array_mut()) {
            out.push(json!([k.open, k.watch, k.seats]));
        }
        out
    }
    fn read(v: &Value) -> Option<Place> {
        let text = |i: usize| v[i].as_str().map(str::to_string);
        let keys = |k: &Value| Some(Keys { open: k[0].as_bool()?, watch: k[1].as_str()?.into(), seats: k[2].as_array()?.iter().map(|x| x.as_str().map(str::to_string)).collect::<Option<_>>()? });
        let keys = if v[5].is_null() { None } else { Some(keys(&v[5])?) };
        Some(Place { table: text(0)?, game: text(1)?, chat: text(2)?, owner: text(3)?, watchable: v[4].as_bool()?, keys })
    }
}

/// Where a game had got to after so many of its moves: `Live::mark`.
pub type Mark = (usize, u32);

/// The file is opened for each line and not kept open, since there can be more games than a
/// process may have files.
pub struct Diary(pub PathBuf);
impl Diary {
    pub fn begin(path: PathBuf, place: &Place, start: &Start) -> std::io::Result<Diary> {
        let mut first = start.write();
        first["place"] = place.write();
        std::fs::write(&path, format!("{first}\n"))?;
        Ok(Diary(path))
    }
    fn add(&self, line: Value) {
        let r = std::fs::OpenOptions::new().append(true).open(&self.0).and_then(|mut f| f.write_all(format!("{line}\n").as_bytes()));
        if let Err(e) = r {
            eprintln!("[engine] {}: {e}", self.0.display());
        }
    }
    /// Written before the move is made, so that one that brings the server down is there too.
    pub fn note(&self, user: &str, r: &Value, at: u64, mark: Option<Mark>) {
        let mut line = json!({"user": user, "at": at});
        for k in ["kind", "value", "data", "playerId", "loop"] {
            if let Some(v) = r.get(k).filter(|v| !v.is_null() || k == "value") {
                line[k] = v.clone();
            }
        }
        if let Some((after, mark)) = mark {
            line["mark"] = json!([after, mark]);
        }
        self.add(line);
    }
    /// The game is about to be made again. If the server goes down before `back`, that may be why.
    pub fn again(&self) {
        self.add(json!({"again": true}));
    }
    pub fn back(&self) {
        self.add(json!({"back": true}));
    }
    /// For a game under suspicion: the move that is about to be made again.
    pub fn doing(&self, i: usize) {
        self.add(json!({"doing": i}));
    }
    /// Takes out a move and everything after it.
    pub fn cut(&self, from: usize) -> std::io::Result<()> {
        let all = std::fs::read(&self.0)?;
        let (mut at, mut n) = (0, 0);
        for l in all.split_inclusive(|b| *b == b'\n') {
            if serde_json::from_slice::<Value>(l).is_ok_and(|v| v["user"].is_string()) {
                if n == from {
                    break;
                }
                n += 1;
            }
            at += l.len();
        }
        std::fs::OpenOptions::new().write(true).open(&self.0)?.set_len(at as u64)
    }
}

/// A move as it was written down.
pub struct Made {
    pub user: String,
    pub m: Move,
    pub at: Option<u64>,
    pub mark: Option<Mark>,
    /// The loop it was a part of.
    pub lap: Option<Lap>,
}
/// A diary read back.
pub struct Past {
    pub start: Start,
    pub moves: Vec<Made>,
}

fn lines(all: &[u8]) -> impl Iterator<Item = Value> + '_ {
    all.split(|b| *b == b'\n').map_while(|l| serde_json::from_slice(l).ok())
}
/// The whole diary, or its first `size` bytes.
pub fn read(path: &Path, size: Option<u64>) -> Result<Past, String> {
    let mut all = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    all.truncate(size.map_or(usize::MAX, |n| n as usize));
    let mut lines = lines(&all);
    let start = lines.next().as_ref().and_then(Start::read).ok_or("this is not a game's diary")?;
    let mut moves = vec![];
    for l in lines {
        if let Some(user) = l["user"].as_str() {
            let mark = l["mark"].as_array().and_then(|m| Some((m.first()?.as_u64()? as usize, m.get(1)?.as_u64()? as u32)));
            moves.push(Made { user: user.into(), m: Move::read(&l)?, at: l["at"].as_u64(), mark, lap: Lap::read(&l["loop"]) });
        }
    }
    Ok(Past { start, moves })
}

/// A game that was on when the server went down.
pub struct Left {
    pub place: Place,
    pub start: Start,
    pub size: u64,
    /// When something last happened in it.
    pub last: SystemTime,
    /// How often the server went down while this game was being made again.
    pub tries: usize,
    /// Which move it was at the last time, where that was written down.
    pub doing: Option<usize>,
}
/// Finds the table a diary is of, and takes off a line that was being written when the server went
/// down, or what a power cut left in place of the last ones.
pub fn left(path: &Path) -> Result<Left, String> {
    let e = |e: std::io::Error| e.to_string();
    let last = std::fs::metadata(path).and_then(|m| m.modified()).map_err(e)?;
    let all = std::fs::read(path).map_err(e)?;
    let whole = |l: &&[u8]| l.starts_with(b"{") && l.ends_with(b"}\n");
    let size = all.split_inclusive(|b| *b == b'\n').take_while(whole).map(|l| l.len()).sum::<usize>();
    if size < all.len() {
        let f = std::fs::OpenOptions::new().write(true).open(path).map_err(e)?;
        f.set_len(size as u64).and_then(|_| f.set_modified(last)).map_err(e)?;
    }
    let first = lines(&all[..size]).next().ok_or("its first line is missing")?;
    let (place, start) = (Place::read(&first["place"]), Start::read(&first));
    let (mut tries, mut doing) = (0, None);
    // Moves start with their time, so only the few other lines are read.
    for l in all[..size].split(|b| *b == b'\n').skip(1).filter(|l| [&b"{\"again\""[..], b"{\"back\"", b"{\"doing\""].iter().any(|k| l.starts_with(k))) {
        match serde_json::from_slice::<Value>(l).unwrap_or_default() {
            l if l["again"] == true => (tries, doing) = (tries + 1, None),
            l if l["back"] == true => (tries, doing) = (0, None),
            l => doing = l["doing"].as_u64().map(|i| i as usize),
        }
    }
    Ok(Left { place: place.ok_or("it does not say which table it is of")?, start: start.ok_or("this is not a game's diary")?, size: size as u64, last, tries, doing })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diary_reads_back() {
        let line = |name: &str, set: Option<&str>| Line { count: 2, name: name.into(), set: set.map(String::from), number: set.map(|_| "7a".into()) };
        let seat = |name: &str, skill| Seat { name: name.into(), deck: Deck { commanders: vec![line("Éowyn", None)], cards: vec![line("Island", Some("LEA")), line("A // B", None)], stickers: vec!["Trendy Circus Pirate".into()] }, skill };
        let start = Start { rules: Rules::commander(4), seats: vec![seat("ann", None), seat("ai", Some(6))], seed: u64::MAX, secret: 1 << 60 | 1, room: 5, think: 6, at: 7 };
        let path = std::env::temp_dir().join(format!("diary-{}.jsonl", std::process::id()));
        let place = Place { table: "t".into(), game: "g".into(), chat: "c".into(), owner: "ann".into(), watchable: true, keys: Some(Keys { open: true, seats: vec!["k".into(), "l".into()], watch: "w".into() }) };
        let d = Diary::begin(path.clone(), &place, &start).unwrap();
        for (i, r) in [json!({"id": 4, "kind": "manaType", "value": "RED", "playerId": "x"}), json!({"kind": "string", "value": null}), json!({"kind": "action", "value": "UNDO"}), json!({"kind": "settings", "value": Manner::default().write()}), json!({"kind": "integer", "value": "3", "loop": ["ann", 2, 7]}), json!({"kind": "watch"})].iter().enumerate() {
            d.note("ann", r, 1_800_000_000 + i as u64, (i > 0).then_some((i, u32::MAX)));
        }
        let size = std::fs::metadata(&path).unwrap().len();
        // The server went down in the middle of a line.
        std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"{\"user\":\"an").unwrap();
        let l = left(&path).unwrap();
        assert_eq!((l.place, l.size, l.start.write()), (place, size, start.write()));
        assert_eq!(std::fs::metadata(&path).unwrap().len(), size);
        d.again();
        d.doing(3);
        let (past, l) = (read(&path, None).unwrap(), left(&path).unwrap());
        assert_eq!((l.tries, l.doing, past.moves.len()), (1, Some(3), 6));
        assert_eq!((past.start.seed, past.start.secret, past.start.seats[1].skill), (u64::MAX, 1 << 60 | 1, Some(6)));
        let all: Vec<&Move> = past.moves.iter().map(|m| &m.m).collect();
        assert!(matches!(all[..], [Move::Mana(_, _), Move::Answer(Answer::Text(None)), Move::Act(_, None), Move::Settings(m), Move::Answer(Answer::Int(3)), Move::Watch] if *m == Manner::default()));
        assert!(past.moves[1].at == Some(1_800_000_001) && past.moves[0].mark.is_none() && past.moves[4].mark == Some((4, u32::MAX)));
        assert_eq!(read(&path, Some(size)).unwrap().moves.len(), 6);
        assert_eq!(past.moves.iter().map(|m| m.lap.clone()).collect::<Vec<_>>(), [None, None, None, None, Some(Lap { who: "ann".into(), which: 2, round: 7 }), None]);
        d.again();
        d.back();
        assert_eq!((left(&path).unwrap().tries, left(&path).unwrap().doing), (0, None));
        d.again();
        d.cut(3).unwrap();
        let (past, l) = (read(&path, None).unwrap(), left(&path).unwrap());
        assert_eq!((l.tries, l.doing, past.moves.len()), (0, None, 3));
        std::fs::remove_file(&path).unwrap();
        assert!(Move::read(&json!({"kind": "manaType", "value": "PINK", "playerId": "x"})).is_err());
    }
}
