//! A game's diary: what it was dealt from, and then every move that reached it, a line of JSON each.
//! The same start and the same moves make the same game, so a diary is enough to have it again,
//! on another machine too, as long as the rules and cards are the same. Each move also says how the
//! game stood before it, so that one which comes out differently is noticed.
use crate::auto::Manner;
use crate::desk::{Desk, Lap};
use crate::game::{Deck, Game, Line, Rules, Seat};
use crate::java::sym::{intern, Sym};
use crate::live::{self, Live, Pace, Recall};
use crate::see::ALL;
use crate::vm::program::Program;
use crate::vm::run::Answer;
use serde_json::{json, Value};
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

pub const MANA: &[&str] = &["WHITE", "BLUE", "BLACK", "RED", "GREEN", "COLORLESS"];
/// What a player may do by the old protocol besides answering, about the game as it is just then.
pub const MOMENTARY: &[&str] = &[
    "PASS_PRIORITY_UNTIL_MY_NEXT_TURN", "PASS_PRIORITY_UNTIL_TURN_END_STEP", "PASS_PRIORITY_UNTIL_NEXT_MAIN_PHASE", "PASS_PRIORITY_UNTIL_NEXT_TURN",
    "PASS_PRIORITY_UNTIL_NEXT_TURN_SKIP_STACK", "PASS_PRIORITY_UNTIL_STACK_RESOLVED", "PASS_PRIORITY_UNTIL_END_STEP_BEFORE_MY_NEXT_TURN", "PASS_PRIORITY_CANCEL_ALL_ACTIONS",
    "UNDO", "HOLD_PRIORITY", "UNHOLD_PRIORITY",
];
/// The rest, which stand whatever is asked: that they give up, and how they want to be asked.
pub const STANDING: &[&str] = &[
    "CONCEDE", "TRIGGER_AUTO_ORDER_ABILITY_FIRST", "TRIGGER_AUTO_ORDER_NAME_FIRST", "TRIGGER_AUTO_ORDER_ABILITY_LAST", "TRIGGER_AUTO_ORDER_NAME_LAST", "TRIGGER_AUTO_ORDER_RESET_ALL",
    "MANA_AUTO_PAYMENT_ON", "MANA_AUTO_PAYMENT_OFF", "MANA_AUTO_PAYMENT_RESTRICTED_ON", "MANA_AUTO_PAYMENT_RESTRICTED_OFF",
    "USE_FIRST_MANA_ABILITY_ON", "USE_FIRST_MANA_ABILITY_OFF", "RESET_AUTO_SELECT_REPLACEMENT_EFFECTS", "REQUEST_AUTO_ANSWER_ID_YES", "REQUEST_AUTO_ANSWER_ID_NO",
    "REQUEST_AUTO_ANSWER_TEXT_YES", "REQUEST_AUTO_ANSWER_TEXT_NO", "REQUEST_AUTO_ANSWER_RESET_ALL",
];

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
            "action" => {
                let word = word.ok_or("missing value")?;
                // Only what is known gets a name, as those are kept for ever.
                if ![MOMENTARY, STANDING].iter().any(|all| all.contains(&word.as_str())) {
                    return Err(format!("unsupported action {word}"));
                }
                Move::Act(intern(&word), of("data"))
            }
            "settings" => Move::Settings(Manner::read(v).ok_or("missing value")?),
            "watch" => Move::Watch,
            "leave" => Move::Leave,
            k => return Err(format!("unknown send kind {k}")),
        })
    }
    /// Whether it holds whatever is asked just then: somebody comes or goes, or says how much they want to
    /// be asked. Any other is about the game as it was.
    fn holds(&self) -> bool {
        matches!(self, Move::Watch | Move::Leave | Move::Settings(_)) || matches!(self, Move::Act(what, _) if STANDING.contains(&what.str()))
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
    /// What the host called the request that began it, to be given the same game if it asks again.
    pub token: String,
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
            out.push(json!([k.open, k.watch, k.seats, k.token]));
        }
        out
    }
    fn read(v: &Value) -> Option<Place> {
        let text = |i: usize| v[i].as_str().map(str::to_string);
        let keys = |k: &Value| Some(Keys { open: k[0].as_bool()?, watch: k[1].as_str()?.into(), seats: k[2].as_array()?.iter().map(|x| x.as_str().map(str::to_string)).collect::<Option<_>>()?, token: k[3].as_str().unwrap_or("").into() });
        let keys = if v[5].is_null() { None } else { Some(keys(&v[5])?) };
        Some(Place { table: text(0)?, game: text(1)?, chat: text(2)?, owner: text(3)?, watchable: v[4].as_bool()?, keys })
    }
}

/// Where a game had got to when a move of it was written down.
#[derive(Clone, PartialEq, Debug)]
pub struct Mark {
    /// After so many of its moves.
    pub after: usize,
    /// `Live::mark` by then.
    pub mark: u32,
    /// Of how many of the last ones, or of the start as well, each seat had not been told yet what was for
    /// it alone. At a desk that waits until its player is shown the game. Those left out had been told all.
    pub owed: Vec<usize>,
}
impl Mark {
    fn read(v: &Value) -> Option<Mark> {
        let n = |v: Option<&Value>| Some(v?.as_u64()? as usize);
        let owed = v.get(2).and_then(Value::as_array).into_iter().flatten().map(|x| n(Some(x)).unwrap_or(0)).collect();
        Some(Mark { after: n(v.get(0))?, mark: n(v.get(1))? as u32, owed })
    }
    fn write(&self) -> Value {
        if self.owed.iter().all(|n| *n == 0) { json!([self.after, self.mark]) } else { json!([self.after, self.mark, self.owed]) }
    }
}

/// Says when something last happened in the game that this diary is of.
pub fn touched(path: &Path, last: std::time::SystemTime) {
    let _ = OpenOptions::new().append(true).open(path).and_then(|f| f.set_modified(last));
}
/// Opens a new file that nobody can read but whoever the engine runs as. A diary has the keys of the
/// players in it, their decks, and what the rest of the game will be shuffled by.
pub fn create(path: &Path) -> std::io::Result<File> {
    let mut o = OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(path)
}
/// Makes a directory like that, or makes one that is there already like that.
pub fn enclose(dir: &Path) -> std::io::Result<()> {
    let mut d = DirBuilder::new();
    d.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut d, 0o700);
    d.create(dir)?;
    #[cfg(unix)]
    std::fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    Ok(())
}

/// The file is opened for each line and not kept open, since there can be more games than a
/// process may have files.
pub struct Diary {
    pub path: PathBuf,
    /// What could not be written, because the disk is full for one. It goes in front of the next line,
    /// so that whatever is in the file is always the whole beginning of the game.
    owed: Vec<u8>,
    /// There is a file. Until there is, all of it is owed.
    begun: bool,
}
impl Diary {
    pub fn begin(path: PathBuf, place: &Place, start: &Start) -> Diary {
        let mut first = start.write();
        first["place"] = place.write();
        let mut d = Diary { path, owed: vec![], begun: false };
        d.add(first);
        d
    }
    /// One that has been begun.
    pub fn at(path: PathBuf) -> Diary {
        Diary { path, owed: vec![], begun: true }
    }
    fn add(&mut self, line: Value) {
        let owed = !self.owed.is_empty();
        self.owed.extend(format!("{line}\n").bytes());
        match self.write() {
            Ok(()) if owed => self.caught_up(),
            // Said once, and not for every move from here on.
            Err(e) if !owed => {
                let then = if self.begun { "this game will be as it was before the last moves" } else { "this game is gone" };
                eprintln!("[engine] {}: {e}. If the engine stops now, {then}", self.path.display());
            }
            _ => {}
        }
    }
    /// Writes what could not be written yet.
    fn write(&mut self) -> std::io::Result<()> {
        if self.begun {
            append(&self.path, &self.owed)?;
        } else {
            // A file with half a line in it would be taken for a game that is lost.
            put(&mut create(&self.path)?, &self.owed).inspect_err(|_| drop(std::fs::remove_file(&self.path)))?;
            self.begun = true;
        }
        self.owed = vec![];
        Ok(())
    }
    /// Tries again to write what it owes, if it owes anything.
    pub fn catch_up(&mut self) {
        if !self.owed.is_empty() && self.write().is_ok() {
            self.caught_up();
        }
    }
    fn caught_up(&self) {
        eprintln!("[engine] {}: written down again, with what was missing", self.path.display());
    }
    /// What is in the file.
    fn written(&self) -> std::io::Result<Vec<u8>> {
        if self.begun { std::fs::read(&self.path) } else { Ok(vec![]) }
    }
    /// How long it is, so that `past` can leave out what comes later.
    pub fn size(&self) -> std::io::Result<u64> {
        let written = if self.begun { std::fs::metadata(&self.path)?.len() } else { 0 };
        Ok(written + self.owed.len() as u64)
    }
    /// What is in its first `size` bytes.
    pub fn past(&self, size: u64) -> Result<Past, String> {
        let mut all = self.written().map_err(|e| format!("{}: {e}", self.path.display()))?;
        all.extend(&self.owed);
        all.truncate(size as usize);
        Past::read(&all)
    }
    /// Written before the move is made, so that one that brings the server down is there too.
    pub fn note(&mut self, user: &str, r: &Value, at: u64, mark: Option<Mark>) {
        let mut line = json!({"user": user, "at": at});
        for k in ["kind", "value", "data", "playerId", "loop"] {
            if let Some(v) = r.get(k).filter(|v| !v.is_null() || k == "value") {
                line[k] = v.clone();
            }
        }
        if let Some(mark) = mark {
            line["mark"] = mark.write();
        }
        self.add(line);
    }
    /// This move took too long, or too much memory, and was given up. How much that is depends on the
    /// machine and on what else was there, so it cannot be found out again.
    pub fn late(&mut self, i: usize) {
        self.remark(json!({"late": i}));
    }
    /// The game is about to be made again. If the server goes down before `back`, that may be why.
    pub fn again(&mut self) {
        self.remark(json!({"again": true}));
    }
    pub fn back(&mut self) {
        self.remark(json!({"back": true}));
    }
    /// For a game under suspicion: the move that is about to be made again.
    pub fn doing(&mut self, i: usize) {
        self.remark(json!({"doing": i}));
    }
    /// Adds what nobody at the table did, so the file stays as old as the last thing somebody did.
    fn remark(&mut self, line: Value) {
        // What they did may still have to be written, and is then written with this.
        let last = if self.owed.is_empty() { std::fs::metadata(&self.path).and_then(|m| m.modified()).ok() } else { None };
        self.add(line);
        if let Some(last) = last {
            touched(&self.path, last);
        }
    }
    /// Takes out a move and what came after it, but for those that hold whatever is asked, as their
    /// players have been told that they do. This is written down as well, and nothing is taken out of
    /// the file, so that nothing can be lost on the way.
    pub fn cut(&mut self, from: usize) {
        self.remark(json!({"cut": from}));
    }
}
/// Writes all of this at the end of a file, or none of it.
fn append(path: &Path, what: &[u8]) -> std::io::Result<()> {
    let mut f = OpenOptions::new().append(true).open(path)?;
    let was = f.metadata()?.len();
    put(&mut f, what).inspect_err(|_| drop(f.set_len(was)))
}
/// Writes all of this, or as much as there is room for on the disk.
fn put(f: &mut std::fs::File, what: &[u8]) -> std::io::Result<()> {
    #[cfg(test)]
    if let Some(room) = tests::ROOM.get().filter(|n| *n < what.len()) {
        f.write_all(&what[..room])?;
        return Err(std::io::ErrorKind::StorageFull.into());
    }
    f.write_all(what)
}

/// A move as it was written down.
pub struct Made {
    pub user: String,
    pub m: Move,
    pub at: Option<u64>,
    pub mark: Option<Mark>,
    /// The loop it was a part of.
    pub lap: Option<Lap>,
    /// It was given up, and the game went on as if it had not been made.
    pub late: bool,
}
impl Made {
    /// What is known of it, if it is the move with this number.
    pub fn recall(&self, i: usize, went: &Went) -> Recall {
        if self.late { Recall { pace: Some(Pace::Late), told: ALL } } else { went.of(i + 1) }
    }
    /// What says that the game was another one when this move was made, if these are the marks it has
    /// had until now: before the first move, and after each. A move may have been sent before the last
    /// ones were made.
    pub fn differs(&self, marks: &[u32]) -> Option<String> {
        let Mark { after, mark: was, .. } = self.mark.as_ref()?;
        match marks.get(*after) {
            Some(now) if now == was => None,
            Some(now) => Some(format!("after move {after} the game is not what it was: {now:08x}, and it was {was:08x}")),
            None => Some(format!("after move {} the game is not what it was, as {after} had been made by then", marks.len() - 1)),
        }
    }
}
/// How far a game is known to have come, by its diary. The start is the first thing that counts, and then
/// each move does. Any later one may be why there is no more.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Went {
    /// So many had come to an end.
    ended: usize,
    /// Of so many of the last of those a seat had not been told what came of them, as in `Mark`.
    owed: Vec<usize>,
}
impl Went {
    /// By all the marks that these have. No move has one that was sent before the start had ended.
    fn by(moves: &[Made]) -> Went {
        let all = moves.iter().filter_map(|x| x.mark.as_ref());
        all.fold(Went::default(), |w, m| w.and(&Went { ended: m.after + 1, owed: m.owed.clone() }))
    }
    /// Of so many this seat had been told what came of them.
    fn told(&self, seat: usize) -> usize {
        self.ended.saturating_sub(self.owed.get(seat).copied().unwrap_or(0))
    }
    /// What either of them knows.
    fn and(&self, other: &Went) -> Went {
        let ended = self.ended.max(other.ended);
        let seats = 0..self.owed.len().max(other.owed.len());
        Went { ended, owed: seats.map(|i| ended - self.told(i).max(other.told(i))).collect() }
    }
    /// What it knows of the first so many.
    fn of_first(&self, n: usize) -> Went {
        let ended = self.ended.min(n);
        Went { ended, owed: (0..self.owed.len()).map(|i| ended.saturating_sub(self.told(i))).collect() }
    }
    /// What is known of the start.
    pub fn start(&self) -> Recall {
        self.of(0)
    }
    fn of(&self, n: usize) -> Recall {
        if n >= self.ended {
            return Recall::default();
        }
        let owed = (0..self.owed.len()).filter(|i| n >= self.told(*i)).fold(0, |all, i| all | 1 << i);
        Recall { pace: Some(Pace::InTime), told: ALL & !owed }
    }
}
/// A diary read back.
pub struct Past {
    pub start: Start,
    pub moves: Vec<Made>,
    /// How far it had come when something was cut last, as far as it is still there.
    by_cut: Went,
}
impl Past {
    fn read(all: &[u8]) -> Result<Past, String> {
        let mut lines = lines(all);
        let start = lines.next().as_ref().and_then(Start::read).ok_or("this is not a game's diary")?;
        let (mut moves, mut by_cut): (Vec<Made>, _) = (vec![], Went::default());
        for l in lines {
            if let Some(user) = l["user"].as_str() {
                moves.push(Made { user: user.into(), m: Move::read(&l)?, at: l["at"].as_u64(), mark: Mark::read(&l["mark"]), lap: Lap::read(&l["loop"]), late: false });
            } else if let Some(m) = l["late"].as_u64().and_then(|i| moves.get_mut(i as usize)) {
                m.late = true;
            } else if let Some(from) = l["cut"].as_u64() {
                let after = moves.split_off(moves.len().min(from as usize));
                // What they say of those before them still holds.
                by_cut = by_cut.and(&Went::by(&after)).of_first(moves.len() + 1);
                // The game that these say they were made in is not there any more, nor is the loop.
                moves.extend(after.into_iter().skip(1).filter(|x| x.m.holds()).map(|x| Made { mark: None, lap: None, late: false, ..x }));
            }
        }
        Ok(Past { start, moves, by_cut })
    }
    /// How many moves there are up to the last one that is about the game. Taking the game back costs
    /// nobody those after it.
    pub fn answers(&self) -> usize {
        self.moves.iter().rposition(|x| !x.m.holds()).map_or(0, |i| i + 1)
    }
    /// How far the game is known to have come.
    pub fn went(&self) -> Went {
        self.by_cut.and(&Went::by(&self.moves))
    }
}

fn lines(all: &[u8]) -> impl Iterator<Item = Value> + '_ {
    all.split(|b| *b == b'\n').map_while(|l| serde_json::from_slice(l).ok())
}
/// A diary that nobody is writing in.
#[cfg(test)]
pub fn read(path: &Path) -> Result<Past, String> {
    Past::read(&std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?)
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
    /// Which move it was at, if that was the same one the last two times. Once may be because it was
    /// stopped just then.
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
        let f = OpenOptions::new().write(true).open(path).map_err(e)?;
        f.set_len(size as u64).and_then(|_| f.set_modified(last)).map_err(e)?;
    }
    let first = lines(&all[..size]).next().ok_or("its first line is missing")?;
    let (place, start) = (Place::read(&first["place"]), Start::read(&first));
    let (mut tries, mut before, mut doing) = (0, None, None);
    // Moves start with their time, so only the few other lines are read.
    for l in all[..size].split(|b| *b == b'\n').skip(1).filter(|l| [&b"{\"again\""[..], b"{\"back\"", b"{\"cut\"", b"{\"doing\""].iter().any(|k| l.starts_with(k))) {
        match serde_json::from_slice::<Value>(l).unwrap_or_default() {
            l if l["again"] == true => (tries, before, doing) = (tries + 1, doing, None),
            l if l["back"] == true || l["cut"].is_u64() => (tries, before, doing) = (0, None, None),
            l => doing = l["doing"].as_u64().map(|i| i as usize),
        }
    }
    let doing = doing.filter(|_| doing == before);
    Ok(Left { place: place.ok_or("it does not say which table it is of")?, start: start.ok_or("this is not a game's diary")?, size: size as u64, last, tries, doing })
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// How many bytes the disk takes at once in this test, before it is full.
        pub static ROOM: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    }

    #[test]
    fn a_diary_reads_back() {
        let line = |name: &str, set: Option<&str>| Line { count: 2, name: name.into(), set: set.map(String::from), number: set.map(|_| "7a".into()) };
        let seat = |name: &str, skill| Seat { name: name.into(), deck: Deck { commanders: vec![line("Éowyn", None)], cards: vec![line("Island", Some("LEA")), line("A // B", None)], stickers: vec!["Trendy Circus Pirate".into()] }, skill };
        let start = Start { rules: Rules::commander(4), seats: vec![seat("ann", None), seat("ai", Some(6))], seed: u64::MAX, secret: 1 << 60 | 1, room: 5, think: 6, at: 7 };
        let path = std::env::temp_dir().join(format!("diary-{}.jsonl", std::process::id()));
        let place = Place { table: "t".into(), game: "g".into(), chat: "c".into(), owner: "ann".into(), watchable: true, keys: Some(Keys { open: true, seats: vec!["k".into(), "l".into()], watch: "w".into(), token: "t".into() }) };
        let mut d = Diary::begin(path.clone(), &place, &start);
        for (i, r) in [json!({"id": 4, "kind": "manaType", "value": "RED", "playerId": "x"}), json!({"kind": "string", "value": null}), json!({"kind": "action", "value": "UNDO"}), json!({"kind": "settings", "value": Manner::default().write()}), json!({"kind": "integer", "value": "3", "loop": ["ann", 2, 7]}), json!({"kind": "watch"})].iter().enumerate() {
            d.note("ann", r, 1_800_000_000 + i as u64, (i > 0).then_some(Mark { after: i, mark: u32::MAX, owed: vec![] }));
        }
        let size = std::fs::metadata(&path).unwrap().len();
        // The server went down in the middle of a line.
        std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"{\"user\":\"an").unwrap();
        let l = left(&path).unwrap();
        assert_eq!((&l.place, l.size, l.start.write()), (&place, size, start.write()));
        assert_eq!(std::fs::metadata(&path).unwrap().len(), size);
        // What is noted of bringing it back does not make it a game that was played just now.
        let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(9000);
        for noted in [Diary::again, |d: &mut Diary| d.doing(3), |d: &mut Diary| d.late(99)] {
            touched(&path, long_ago);
            noted(&mut d);
            assert!(left(&path).unwrap().last.duration_since(long_ago).unwrap().as_secs() < 2);
        }
        assert_eq!((left(&path).unwrap().tries, left(&path).unwrap().doing), (1, None));
        // It was stopped at another move, and then it is the same one twice.
        d.again();
        (3..5).for_each(|i| d.doing(i));
        assert_eq!((left(&path).unwrap().tries, left(&path).unwrap().doing), (2, None));
        d.again();
        d.doing(4);
        let (past, l) = (read(&path).unwrap(), left(&path).unwrap());
        assert_eq!((l.tries, l.doing, past.moves.len()), (3, Some(4), 6));
        assert_eq!((past.start.seed, past.start.secret, past.start.seats[1].skill), (u64::MAX, 1 << 60 | 1, Some(6)));
        let all: Vec<&Move> = past.moves.iter().map(|m| &m.m).collect();
        assert!(matches!(all[..], [Move::Mana(_, _), Move::Answer(Answer::Text(None)), Move::Act(_, None), Move::Settings(m), Move::Answer(Answer::Int(3)), Move::Watch] if *m == Manner::default()));
        assert!(past.moves[1].at == Some(1_800_000_001) && past.moves[0].mark.is_none() && past.moves[4].mark == Some(Mark { after: 4, mark: u32::MAX, owed: vec![] }));
        assert_eq!((past.went(), d.past(size).unwrap().moves.len()), (Went { ended: 6, owed: vec![] }, 6));
        // It may have gone down at the start for all that the first move says, and not at the second.
        for (n, ended) in [(0, false), (1, false), (2, true)] {
            let mut first = d.past(size).unwrap();
            first.moves.truncate(n);
            assert_eq!(first.went().start(), if ended { Recall { pace: Some(Pace::InTime), told: ALL } } else { Recall::default() });
        }
        d.note("ann", &json!({"kind": "watch"}), 1, None);
        d.late(2);
        // What comes after those bytes is not there yet, though the whole diary has it.
        let late = |p: Past| p.moves.iter().map(|m| m.late).collect::<Vec<_>>();
        assert_eq!(late(d.past(size).unwrap()), [false; 6]);
        assert_eq!(late(read(&path).unwrap()), [false, false, true, false, false, false, false]);
        assert_eq!(past.moves.iter().map(|m| m.lap.clone()).collect::<Vec<_>>(), [None, None, None, None, Some(Lap { who: "ann".into(), which: 2, round: 7 }), None]);
        d.again();
        d.back();
        assert_eq!((left(&path).unwrap().tries, left(&path).unwrap().doing), (0, None));
        // It goes down twice at one that takes long, and the next server leaves that out.
        for _ in 0..2 {
            d.again();
            d.doing(3);
        }
        d.late(3);
        assert_eq!((left(&path).unwrap().tries, left(&path).unwrap().doing), (2, Some(3)));
        d.cut(3);
        assert_eq!((left(&path).unwrap().tries, left(&path).unwrap().doing), (0, None));
        // One that stays was given up after those that go were written down. Those who watch still do.
        assert_eq!(late(read(&path).unwrap()), [false, false, true, false, false]);
        // No move that is left says so, but those before the one that is gone had ended, and so had the start.
        let ended = || read(&path).map(|p| (p.moves.iter().rposition(|m| m.mark.is_some()), p.went().ended)).unwrap();
        assert_eq!(ended(), (Some(2), 4));
        d.cut(1);
        assert_eq!(ended(), (None, 2));
        d.note("ann", &json!({"kind": "string", "value": "x"}), 2, None);
        d.cut(1);
        assert_eq!(ended(), (None, 2));
        // None had ended before the very first, but the start had.
        d.cut(0);
        assert_eq!(ended(), (None, 1));
        std::fs::remove_file(&path).unwrap();
        // Here nothing says that it had.
        let mut d = Diary::begin(path.clone(), &place, &start);
        d.note("ann", &json!({"kind": "string", "value": "x"}), 2, None);
        d.cut(0);
        assert_eq!(ended(), (None, 0));
        std::fs::remove_file(&path).unwrap();
        for (kind, value) in [("manaType", "PINK"), ("action", "PASS_PRIORITY_FOR_GOOD")] {
            assert!(Move::read(&json!({"kind": kind, "value": value, "playerId": "x"})).is_err() && !crate::java::sym::is_known(value));
        }
    }

    #[test]
    fn a_diary_knows_of_which_moves_each_seat_is_still_owed_a_word() {
        let path = std::env::temp_dir().join(format!("diary-owes-{}.jsonl", std::process::id()));
        let start = Start { rules: Rules::commander(2), seats: vec![], seed: 1, secret: 1, room: 5, think: 6, at: 7 };
        let place = Place { table: "t".into(), game: "g".into(), chat: "c".into(), owner: "ann".into(), watchable: true, keys: None };
        let mut d = Diary::begin(path.clone(), &place, &start);
        // For the start and each move, the seats that had been told what came of it, if it had ended.
        let known = |d: &Diary| {
            let past = d.past(d.size().unwrap()).unwrap();
            let all = std::iter::once(past.went().start()).chain(past.moves.iter().enumerate().map(|(i, x)| x.recall(i, &past.went())));
            all.map(|r| r.pace.map(|_| [1, 2].map(|seat| r.told & seat != 0))).collect::<Vec<_>>()
        };
        let (all, not_bob, none) = (Some([true, true]), Some([true, false]), Some([false, false]));
        let note = |d: &mut Diary, after: usize, owed: [usize; 2]| d.note("ann", &json!({"kind": "string", "value": "x"}), 1, Some(Mark { after, mark: 7, owed: owed.into() }));
        // Ann is owed what came of the start, and is then told. Then it is what came of the second move. Bob
        // is away, and has not been told since the first.
        for (after, owed) in [(0, [1, 0]), (1, [0, 0]), (2, [1, 1]), (3, [1, 2])] {
            note(&mut d, after, owed);
        }
        assert_eq!(known(&d), [all, all, not_bob, none, None]);
        // It takes no room in the lines of all other moves.
        let marks: Vec<Value> = lines(&std::fs::read(&path).unwrap()).skip(1).map(|l| l["mark"].clone()).collect();
        assert_eq!(marks, [json!([0, 7, [1, 0]]), json!([1, 7]), json!([2, 7, [1, 1]]), json!([3, 7, [1, 2]])]);
        // What is known of the others stays when the last moves are taken out, and Bob being owed a word does
        // not keep Ann from being told.
        d.cut(3);
        assert_eq!(known(&d), [all, all, not_bob, none]);
        note(&mut d, 3, [0, 2]);
        assert_eq!(known(&d), [all, all, not_bob, not_bob, None]);
        d.cut(2);
        assert_eq!(known(&d), [all, all, not_bob]);
        d.cut(1);
        assert_eq!(known(&d), [all, all]);
        // One that was given up has told what there was to tell.
        d.late(0);
        assert_eq!(known(&d), [all, all]);
        d.cut(0);
        note(&mut d, 0, [1, 0]);
        d.late(0);
        assert_eq!(known(&d), [all, all]);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn what_holds_whatever_is_asked_stays_though_a_move_is_taken_back() {
        let path = std::env::temp_dir().join(format!("diary-goes-{}.jsonl", std::process::id()));
        let start = Start { rules: Rules::commander(2), seats: vec![], seed: 1, secret: 1, room: 5, think: 6, at: 7 };
        let place = Place { table: "t".into(), game: "g".into(), chat: "c".into(), owner: "ann".into(), watchable: true, keys: None };
        let mut d = Diary::begin(path.clone(), &place, &start);
        let act = |what: &str| json!({"kind": "action", "value": what});
        let conceded = json!({"kind": "action", "value": "CONCEDE", "loop": ["ann", 2, 7]});
        let all = [
            ("eve", json!({"kind": "watch"})), ("ann", act("UNDO")), ("bob", conceded), ("eve", json!({"kind": "leave"})), ("ann", act("UNDO")),
            ("ann", json!({"kind": "settings", "value": Manner::default().write()})), ("bob", json!({"kind": "leave"})), ("ann", act("MANA_AUTO_PAYMENT_OFF")),
        ];
        all.iter().enumerate().for_each(|(i, (user, r))| d.note(user, r, i as u64, Some(Mark { after: i, mark: 7, owed: vec![] })));
        let of = |p: &Past| p.moves.iter().map(|x| (x.at.unwrap(), x.mark.is_some())).collect::<Vec<_>>();
        let now = |d: &Diary| d.past(d.size().unwrap()).unwrap();
        assert_eq!((of(&now(&d)).len(), now(&d).answers()), (8, 5));
        assert!(now(&d).moves[2].lap.is_some());
        // They keep their order, and do not say how the game was then.
        d.cut(1);
        assert_eq!((of(&now(&d)), now(&d).answers()), (vec![(0, true), (2, false), (3, false), (5, false), (6, false), (7, false)], 0));
        assert!(now(&d).moves[1].lap.is_none());
        // The one that brings the game down goes, whatever it is.
        d.cut(1);
        assert_eq!(of(&read(&path).unwrap()), [(0, true), (3, false), (5, false), (6, false), (7, false)]);
        // From there on it is counted anew.
        d.note("ann", &act("UNDO"), 8, Some(Mark { after: 5, mark: 7, owed: vec![] }));
        d.late(5);
        d.cut(4);
        assert_eq!(of(&read(&path).unwrap()), [(0, true), (3, false), (5, false), (6, false)]);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn how_somebody_wants_to_be_asked_is_not_about_a_question() {
        let of = |how: &[&'static str]| MOMENTARY.iter().chain(STANDING).copied().filter(|w| how.iter().any(|h| w.contains(h))).collect::<Vec<_>>();
        let holds = |what: &&str| Move::read(&json!({"kind": "action", "value": what})).unwrap().holds();
        let (standing, momentary) = (of(&["CONCEDE", "AUTO", "USE_FIRST"]), of(&["PASS", "UNDO", "PRIORITY"]));
        assert!(standing.iter().all(holds) && !momentary.iter().any(holds));
        // Each of them is one or the other.
        assert_eq!((standing.len() + momentary.len(), standing.len()), (MOMENTARY.len() + STANDING.len(), 18));
    }

    #[test]
    fn a_move_tells_if_the_game_is_another_one() {
        let made = |mark| Made { user: "ann".into(), m: Move::Watch, at: None, mark, lap: None, late: false };
        let marks = [5, 6, 7, 8];
        let same = |after, mark| made(Some(Mark { after, mark, owed: vec![] })).differs(&marks).is_none();
        assert!(made(None).differs(&marks).is_none() && same(3, 8) && !same(3, 9));
        // It was sent before the last one was made.
        assert!(same(2, 7) && !same(2, 8));
        // Two lines are gone.
        assert!(!same(5, 8));
    }

    #[test]
    fn what_cannot_be_written_now_is_written_later() {
        let dir = std::env::temp_dir().join(format!("diary-owed-{}", std::process::id()));
        enclose(&dir).unwrap();
        let (path, away) = (dir.join("g.jsonl"), dir.join("away"));
        let start = Start { rules: Rules::commander(2), seats: vec![], seed: 1, secret: 1, room: 5, think: 6, at: 7 };
        let place = Place { table: "t".into(), game: "g".into(), chat: "c".into(), owner: "ann".into(), watchable: true, keys: None };
        // The game begins while nothing can be written, and is there all the same.
        std::fs::remove_dir(&dir).unwrap();
        let mut d = Diary::begin(path.clone(), &place, &start);
        let told = |d: &mut Diary, n: i32| d.note("ann", &json!({"kind": "integer", "value": n}), 1, None);
        let said = |p: Past| p.moves.iter().map(|m| if let Move::Answer(Answer::Int(n)) = m.m { n } else { -1 }).collect::<Vec<_>>();
        [7, 8].into_iter().for_each(|n| told(&mut d, n));
        assert!(!path.exists());
        d.cut(1);
        assert_eq!(said(d.past(d.size().unwrap()).unwrap()), [7]);
        enclose(&dir).unwrap();
        d.catch_up();
        assert_eq!(said(read(&path).unwrap()), [7]);
        d.cut(0);
        told(&mut d, 1);
        assert_eq!(said(read(&path).unwrap()), [1]);
        // Nothing can be written to it for a while.
        std::fs::rename(&path, &away).unwrap();
        (2..=5).for_each(|n| told(&mut d, n));
        std::fs::rename(&away, &path).unwrap();
        assert_eq!(said(read(&path).unwrap()), [1]);
        assert_eq!(said(d.past(d.size().unwrap()).unwrap()), [1, 2, 3, 4, 5]);
        // Nor that some are taken back, and who watches is not lost over it.
        d.note("eve", &json!({"kind": "watch"}), 1, None);
        std::fs::rename(&path, &away).unwrap();
        d.cut(4);
        std::fs::rename(&away, &path).unwrap();
        assert_eq!(said(read(&path).unwrap()), [1, 2, 3, 4, 5, -1]);
        assert_eq!(said(d.past(d.size().unwrap()).unwrap()), [1, 2, 3, 4, -1]);
        told(&mut d, 6);
        assert_eq!(said(read(&path).unwrap()), [1, 2, 3, 4, -1, 6]);
        d.cut(1);
        assert_eq!(said(read(&path).unwrap()), [1, -1]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn half_a_line_is_never_left_on_a_disk_that_is_full() {
        let path = std::env::temp_dir().join(format!("diary-full-{}.jsonl", std::process::id()));
        let start = Start { rules: Rules::commander(2), seats: vec![], seed: 1, secret: 1, room: 5, think: 6, at: 7 };
        let place = Place { table: "t".into(), game: "g".into(), chat: "c".into(), owner: "ann".into(), watchable: true, keys: None };
        ROOM.set(Some(9));
        let mut d = Diary::begin(path.clone(), &place, &start);
        assert!(!path.exists());
        ROOM.set(None);
        d.catch_up();
        let whole = std::fs::read(&path).unwrap();
        ROOM.set(Some(9));
        d.note("ann", &json!({"kind": "integer", "value": 1}), 1, None);
        assert_eq!(std::fs::read(&path).unwrap(), whole);
        ROOM.set(None);
        // What goes in with a remark was done by somebody.
        let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(9000);
        touched(&path, long_ago);
        d.late(0);
        assert!(left(&path).unwrap().last.duration_since(long_ago).unwrap().as_secs() > 8000);
        d.note("ann", &json!({"kind": "integer", "value": 2}), 1, None);
        let said: Vec<_> = read(&path).unwrap().moves.into_iter().map(|m| m.m).collect();
        assert!(matches!(said[..], [Move::Answer(Answer::Int(1)), Move::Answer(Answer::Int(2))]));
        std::fs::remove_file(&path).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn nobody_else_can_read_a_diary() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("diary-own-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        enclose(&dir.join("engine")).unwrap();
        let start = Start { rules: Rules::commander(2), seats: vec![], seed: 1, secret: 1, room: 5, think: 6, at: 7 };
        let place = Place { table: "t".into(), game: "g".into(), chat: "c".into(), owner: "ann".into(), watchable: true, keys: None };
        Diary::begin(dir.join("engine/g.jsonl"), &place, &start);
        let mode = |p: &str| std::fs::metadata(dir.join(p)).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode("engine"), mode("engine/g.jsonl")), (0o700, 0o600));
        // One from before is closed too.
        std::fs::set_permissions(dir.join("engine"), PermissionsExt::from_mode(0o755)).unwrap();
        enclose(&dir.join("engine")).unwrap();
        assert_eq!(mode("engine"), 0o700);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
