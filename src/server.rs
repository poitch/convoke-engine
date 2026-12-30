//! Hosts many games at once behind the protocol of convoke's XMage bridge: a line of JSON per
//! request, reply and event, over TCP. Whatever drives the bridge can drive this instead.
//!
//!   request  {"id":1,"op":"login","user":"cv_ab12cd34"}
//!   reply    {"id":1,"ok":true,"result":{...}}
//!   event    {"event":"callback","user":"cv_ab12cd34","method":"GAME_SELECT",...}
//!
//! A game is a value that moves between a few threads, not a thread of its own, so waiting for a
//! player costs memory and nothing else.
//!
//! With somewhere to write diaries, a game outlives the server: the next one started there makes
//! every game that was on again, and shows its players the table and the open question.
use crate::squash::{self, squash, unsquash};
use crate::desk::{lock, Desk, Lap, Out};
use crate::diary::{self, Diary, Fault, Keys, Mark, Move, Past, Place, Start};
use crate::disk;
use crate::door;
use crate::game::{self, Deck, Line, Rules, Seat};
use crate::ids::{self, random};
use crate::java::sym::intern;
use crate::json::quoted;
use crate::live::{self, Live, Recall};
use crate::post::{admit, listen, requests, sender};
use crate::vm::program::Program;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::ops::RangeBounds;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

pub type Job = Box<dyn FnOnce() + Send>;
type Res = Result<Value, String>;
type Reply = Box<dyn FnOnce(Result<String, String>) + Send>;

/// How many log lines a snapshot carries back.
const LOG_KEPT: usize = 300;
/// A client that asks for a game that is not back yet hears this soon that it is still there, since
/// convoke gives up on one after ten seconds.
pub const PATIENCE: Duration = Duration::from_secs(5);
/// A game that has ended is dropped after this long, if not everyone has left it by then.
const AFTER: Duration = Duration::from_secs(3600);
/// How often one game may bring down the thread it is on before it is given up. If that is because of a file
/// that cannot be read, how often at the same place.
const FALLS: u32 = 3;
/// How far a game that was on may be taken back to get past an error.
const BACK: usize = 20;
/// How often the server may go down while it makes a game again, without its being known at which
/// move, before that is held against the game. It may just have been stopped a few times.
const STOPS: usize = 5;
/// How often the server notes that it is still running, for the next one to know since when it was not.
const BEAT: Duration = Duration::from_secs(60);
/// Said if the disk does not give a diary, or something else that its game needs.
const LATER: &str = "Its diary stays where it is, and the next server tries again";
pub const COMING: &str = "this game is coming back; try again in a moment";
/// What it says to an answer by a connection that has not been shown the question.
pub const UNSEEN: &str = "this connection is new to the game; look at the question again";
pub const CLOSED: &str = "this game is not open to spectators";
pub const FULL: &str = "this engine takes no new tables";
const GONE: &str = "its table is gone";

/// What an engine tells a router that asks what has become of a game. The router does so for whoever may
/// have missed that, since the engine or the line to it was down.
pub mod fate {
    /// It is being played, or is coming back. Or its diary could not be read, and the next server may bring it
    /// back.
    pub const ON: &str = "on";
    /// It has ended, and whoever has not seen how is shown that next.
    pub const OVER: &str = "over";
    /// This user may not see it.
    pub const CLOSED: &str = "closed";
    /// The owner took its table away, and as far as the engine knew it had not ended. That is nothing its
    /// players are told.
    pub const REMOVED: &str = "removed";
    /// It had ended, or nobody had played it for a long time, and its table is gone since.
    pub const DROPPED: &str = "dropped";
    /// It should be here, and is not. Or it was a table, of which nothing is remembered.
    pub const LOST: &str = "lost";
    /// This is a table, and its match has started. A player at it may have missed that, so it comes with what
    /// they were sent then, and they are shown the game. Until then a table is `ON`.
    pub const BEGUN: &str = "begun";
}
/// Of so many games that are gone it is known what became of them.
const FATES: usize = 1000;
pub const LOST: &str = "This game could not be brought back after the server went down";
/// What is in every line that says how a game has ended. In a text, there would be a backslash before
/// each quote.
const OVER: &str = "\"method\":\"GAME_OVER\"";
/// What an engine calls it by the old protocol that a table is gone, whether its game was over or not.
pub const TABLE_REMOVED: &str = "TABLE_REMOVED";
/// What it shows of a game that is not back yet.
pub const NOTHING: &str = "{\"over\":false,\"view\":null,\"prompt\":null,\"log\":[]}";
pub const STOPPED: &str = "The game was stopped";
pub const ABANDONED: &str = "Nobody has played this game for a long time";
pub const NAME: &str = "a player's name has up to 60 letters, and no <, > or &";
const QUESTIONS: &[&str] = &[
    "GAME_ASK", "GAME_TARGET", "GAME_SELECT", "GAME_CHOOSE_ABILITY", "GAME_CHOOSE_PILE", "GAME_CHOOSE_CHOICE", "GAME_PLAY_MANA", "GAME_PLAY_XMANA",
    "GAME_GET_AMOUNT", "GAME_GET_MULTI_AMOUNT",
];
/// Whether an event asks somebody for an answer.
pub fn asks(method: &str) -> bool {
    QUESTIONS.contains(&method)
}
/// Whether an event shows somebody a game that is on. One that is over is shown by `GAME_OVER`.
pub fn shows(method: &str) -> bool {
    matches!(method, "GAME_INIT" | "GAME_UPDATE" | "GAME_UPDATE_AND_INFORM") || asks(method)
}

#[derive(Clone, Debug)]
pub struct Config {
    pub threads: usize,
    /// The most objects one game may hold, which bounds its memory at some 200 bytes each.
    pub room: usize,
    /// How much a computer player may work out for one decision, in calls made. A core does some
    /// twenty million in a second.
    pub think: u64,
    /// A game that has waited this long is written down as bytes until somebody does something.
    pub sleep: Duration,
    /// Tables nobody has touched for this long are dropped, but for those whose game the next server may
    /// still have.
    pub idle: Duration,
    /// Deals the same games every time. For tests.
    pub seed: Option<u64>,
    /// What this engine is called among others that work together, or nothing. The ids it gives
    /// out start with it.
    pub name: String,
    /// What a connection has to say first, if anything.
    pub key: Option<String>,
    /// Lets in those who do not say the key, to follow a game that they have a key of. Only by the
    /// new protocol.
    pub players: bool,
    /// Where to write down how each game goes, move by move, to have it again if the server goes
    /// down. It holds the players' decks and the keys to their seats. A game that has ended is taken out.
    pub diary: Option<PathBuf>,
    /// Keeps the diaries of games that have ended, in a directory beside the others.
    pub keep: bool,
}
impl Default for Config {
    fn default() -> Config {
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        Config { threads: cores.max(2), room: 2_000_000, think: 60_000_000, sleep: Duration::from_secs(10), idle: Duration::from_secs(24 * 3600), seed: None, name: String::new(), key: None, players: false, diary: None, keep: false }
    }
}

/// What one player was last shown, for a client that comes back in the middle of a game.
#[derive(Default, Clone)]
struct Shown {
    /// The last view that came by itself, if that was after the last question or there is none in it.
    view: Option<Arc<str>>,
    prompt: Option<Arc<str>>,
    /// The question has been answered, so all it is good for is the view in it.
    answered: bool,
}
impl Shown {
    fn asked(&self) -> Option<&Arc<str>> {
        self.prompt.as_ref().filter(|_| !self.answered)
    }
    /// The question came with a view, which is only looked for when somebody wants it.
    fn seen(&self) -> Option<Arc<str>> {
        self.view.clone().or_else(|| view_in(self.prompt.as_ref()?))
    }
}

/// What a returning client is sent.
#[derive(Default)]
struct Kept {
    shown: HashMap<String, Shown>,
    log: VecDeque<Arc<str>>,
    /// All of that written small, while the game sleeps.
    small: Option<Box<[u8]>>,
}
/// Stands for a text that is not there. No text is written like that.
const NONE: &[u8] = &[0xFF];
impl Kept {
    fn close(&mut self) {
        if self.small.is_some() {
            return;
        }
        let mut all = vec![];
        let mut put = |x: Option<&str>| squash::put(&mut all, x.map_or(NONE, str::as_bytes));
        // Views next to views, so that each is written as what is new since the one before.
        self.shown.keys().for_each(|u| put(Some(u)));
        put(None);
        self.shown.values().for_each(|x| {
            put(x.view.as_deref());
            put(x.prompt.as_deref());
            put(x.answered.then_some(""));
        });
        self.log.iter().for_each(|l| put(Some(l)));
        *self = Kept { small: Some(squash(&all)), ..Default::default() };
    }
    fn open(&mut self) -> &mut Kept {
        let Some(z) = self.small.take() else { return self };
        let all = unsquash(&z);
        let mut texts = squash::parts(&all).map(|x| (x != NONE).then(|| Arc::<str>::from(std::str::from_utf8(x).unwrap())));
        let mut next = || texts.next().unwrap();
        let users: Vec<Arc<str>> = std::iter::from_fn(&mut next).collect();
        self.shown = users.iter().map(|u| (u.to_string(), Shown { view: next(), prompt: next(), answered: next().is_some() })).collect();
        self.log = texts.flatten().collect();
        self
    }
}

/// The reply that is due to one request by the old protocol.
struct Due(Option<(Value, Out)>);
impl Due {
    fn say(&mut self, r: Result<String, String>) {
        if let Some((id, out)) = self.0.take() {
            out(replied(&id, r).into_bytes().into());
        }
    }
}
impl Drop for Due {
    /// Whoever was to reply has gone down over it.
    fn drop(&mut self) {
        self.say(Err(live::FAILED.into()));
    }
}

/// Something to do at a table.
struct Task {
    /// It is a move, which the diary has as well.
    noted: bool,
    act: Box<dyn FnOnce(&mut Option<Live>) + Send>,
}
#[derive(Default)]
struct Inbox {
    jobs: VecDeque<Task>,
    busy: bool,
    asleep: bool,
}

/// How far a game has come.
#[derive(Default)]
struct Stand {
    made: usize,
    /// `Live::mark` after that many moves.
    mark: Option<u32>,
    /// Of so many each seat has been told what came of them for it alone: the start is the first, and then
    /// each move.
    told: Vec<usize>,
    /// A move is being made, so if the thread goes down now that is why.
    making: bool,
    falls: u32,
    /// After so many moves a file could not be read, and how often it was there.
    stuck: (usize, u32),
}

impl Stand {
    /// For the same game from its start.
    fn anew(&self) -> Stand {
        Stand { falls: self.falls, stuck: self.stuck, ..Default::default() }
    }
    /// For the diary, with the next move.
    fn mark(&self) -> Option<Mark> {
        let owed = || self.told.iter().map(|n| self.made + 1 - n).collect();
        self.mark.map(|mark| Mark { after: self.made, mark, owed: owed() })
    }
}

/// Someone who asks for a game, and waits if it is not back yet.
struct Waiting {
    since: Instant,
    user: String,
    /// This is a router, which only wants to know what has become of it.
    router: bool,
    reply: Reply,
}

/// What was left of a game when the server went down.
struct Left {
    size: u64,
    careful: bool,
}

pub struct Table {
    id: String,
    owner: String,
    rules: Rules,
    size: usize,
    watchable: bool,
    password: String,
    /// What its game is dealt by. One that is taken up again has that in its diary.
    seed: u64,
    seats: Mutex<Vec<(String, Deck, Option<i32>)>>,
    /// How many of them are for computers.
    computers: usize,
    started: AtomicBool,
    /// The game's id, once there is one.
    pub game: Mutex<Option<String>>,
    /// Its players' keys and what they are shown, if it is played by the new protocol.
    pub keys: Option<Keys>,
    pub desk: Arc<Mutex<Desk>>,
    chat: String,
    live: Mutex<Option<Live>>,
    /// Held while a move is written down and put in line, so that both have the same order.
    diary: Mutex<Option<Diary>>,
    stand: Mutex<Stand>,
    /// The game is being made again, and nobody can do anything in it until they are shown it.
    away: AtomicBool,
    /// What a game that is back says first, while that is put together. Whatever it says before that, as it
    /// is made again, goes to nobody.
    first: Mutex<Option<Vec<[String; 3]>>>,
    left: Mutex<Option<Left>>,
    waiting: Mutex<Vec<Waiting>>,
    /// Connections with a higher number have not been shown the game, as they came after it began
    /// or came back. What they send may answer a question from before.
    told: AtomicU64,
    /// Connections with a higher number came after the players were told that the match starts. After a
    /// restart, that is all of them.
    began: AtomicU64,
    over: AtomicBool,
    /// Its game was on when it was given up here, and is left to the next server unless somebody ends it.
    /// Nobody has to wait for the diary to know that, which can be long in reading.
    for_next: AtomicBool,
    inbox: Mutex<Inbox>,
    kept: Mutex<Kept>,
    /// Who watches by the old protocol, also while there is no game to ask for that.
    watching: Mutex<HashSet<String>>,
    /// Why a game was given up, which it cannot say itself any more.
    why: Mutex<Option<String>>,
    gone: Mutex<HashSet<String>>,
    touched: Mutex<Instant>,
}

impl Table {
    fn new(place: Place, rules: Rules, size: usize, computers: usize, password: String) -> Table {
        Table {
            id: place.table,
            owner: place.owner,
            rules,
            size,
            watchable: place.watchable,
            password,
            seed: 0,
            seats: Default::default(),
            computers,
            started: Default::default(),
            game: Default::default(),
            desk: Arc::new(Mutex::new(Desk::new(place.keys.as_ref().is_some_and(|k| k.open)))),
            keys: place.keys,
            chat: place.chat,
            live: Default::default(),
            diary: Default::default(),
            stand: Default::default(),
            away: Default::default(),
            first: Default::default(),
            left: Default::default(),
            waiting: Default::default(),
            told: Default::default(),
            began: Default::default(),
            over: Default::default(),
            for_next: Default::default(),
            inbox: Default::default(),
            kept: Default::default(),
            watching: Default::default(),
            why: Default::default(),
            gone: Default::default(),
            touched: Mutex::new(Instant::now()),
        }
    }
    fn place(&self, game: &str) -> Place {
        Place { table: self.id.clone(), game: game.into(), chat: self.chat.clone(), owner: self.owner.clone(), watchable: self.watchable, keys: self.keys.clone() }
    }
    fn kept(&self) -> MutexGuard<'_, Kept> {
        lock(&self.kept)
    }
    fn away(&self) -> bool {
        self.away.load(Ordering::SeqCst)
    }
    fn is_for_next(&self) -> bool {
        self.for_next.load(Ordering::Relaxed)
    }
    /// The game has begun.
    fn begun(&self, l: &Live) {
        let mut s = lock(&self.stand);
        *s = Stand { mark: Some(l.mark()), told: vec![0; self.size], ..s.anew() };
        drop(s);
        self.goes_on(l.is_over());
        self.settle();
    }
    /// Notes whether the game has ended with this move. While it is made again that is for `returned` to
    /// do, and until then it is as it was: it may not come back.
    fn goes_on(&self, over: bool) {
        if !self.away() {
            self.ended(over);
        }
    }
    fn ended(&self, over: bool) {
        self.over.store(over, Ordering::Relaxed);
        if over {
            lock(&self.diary).iter_mut().for_each(Diary::over);
        }
    }
    /// Whether its diary says that the game has ended.
    fn had_ended(&self) -> bool {
        lock(&self.diary).as_ref().is_some_and(|d| d.ended)
    }
    /// Notes which seats have been told everything there was to tell until now.
    fn settle(&self) {
        let owes = lock(&self.desk).owes();
        let mut s = lock(&self.stand);
        let all = s.made + 1;
        s.told.iter_mut().enumerate().filter(|(i, _)| owes & 1 << i == 0).for_each(|(_, n)| *n = all);
    }
    /// Notes where the game is after one more move, and in its diary if that was given up.
    fn made(&self, mark: u32, over: bool, late: bool) {
        let mut diary = lock(&self.diary);
        let mut s = lock(&self.stand);
        if let Some(d) = diary.as_mut().filter(|_| late) {
            d.late(s.made);
        }
        (s.made, s.mark, s.making) = (s.made + 1, Some(mark), false);
        drop((s, diary));
        self.goes_on(over);
        self.settle();
    }
    pub fn unfollow(&self, peer: u64, game: u32) {
        lock(&self.desk).unfollow(peer, game);
    }
    /// Notes who watches from this move on, or does not any more.
    fn follows(&self, user: &str, m: &Move) {
        match m {
            Move::Watch => drop(lock(&self.watching).insert(user.into())),
            Move::Leave => drop(lock(&self.watching).remove(user)),
            _ => {}
        }
    }
    /// Whether this user plays here. Somebody without a seat has nothing to say in the game.
    fn sits(&self, user: &str) -> Result<(), String> {
        if lock(&self.seats).iter().any(|s| s.2.is_none() && s.0 == user) { Ok(()) } else { Err("you do not sit at this table".into()) }
    }
    /// Whether this user may see anything of the game.
    fn is_for(&self, user: &str) -> Result<(), String> {
        if self.watchable || lock(&self.seats).iter().any(|s| s.0 == user) { Ok(()) } else { Err(CLOSED.into()) }
    }
}

/// Writes down the moves of a game that is played by the new protocol. They are made of what the
/// players choose, on the way, so nobody else knows of them.
struct Scribe {
    table: Weak<Table>,
    work: Arc<Work>,
    /// When the move that is being made was begun.
    from: Mutex<Instant>,
}
impl live::Scribe for Scribe {
    fn before(&self, user: &str, m: &Move, lap: Option<&Lap>, at: u64) {
        let Some(t) = self.table.upgrade() else { return };
        // They may have been shown the game since the last move.
        t.settle();
        let mut diary = lock(&t.diary);
        let mut s = lock(&t.stand);
        if let Some(d) = &mut *diary {
            d.note(user, m, lap, at, s.mark());
        }
        s.making = true;
        *lock(&self.from) = Instant::now();
    }
    fn after(&self, mark: u32, over: bool, late: bool) {
        self.work.made(*lock(&self.from));
        if let Some(t) = self.table.upgrade() {
            t.made(mark, over, late);
        }
    }
}

/// What the threads that play the games are doing, for `status`.
struct Work {
    began: Instant,
    /// For each thread, when it took what it is doing, in microseconds, or nothing if it waits.
    since: Vec<AtomicU64>,
    /// Microseconds spent on what is done.
    spent: AtomicU64,
    queued: AtomicUsize,
    /// The longest wait for a thread and the longest move, in microseconds, since last looked at.
    waited: AtomicU64,
    slowest: AtomicU64,
    moves: AtomicU64,
    /// Now and then: the time, what was spent by then, and the two longest since the one before.
    seen: Mutex<VecDeque<[u64; 4]>>,
}
/// How many of those are kept, two a second.
const SEEN: usize = 20;
impl Work {
    fn new(threads: usize) -> Work {
        Work {
            began: Instant::now(), since: (0..threads).map(|_| AtomicU64::new(0)).collect(), spent: Default::default(), queued: Default::default(),
            waited: Default::default(), slowest: Default::default(), moves: Default::default(), seen: Default::default(),
        }
    }
    fn now(&self) -> u64 {
        self.began.elapsed().as_micros() as u64 + 1
    }
    /// A move is made that was begun then.
    fn made(&self, from: Instant) {
        self.moves.fetch_add(1, Ordering::Relaxed);
        self.slowest.fetch_max(from.elapsed().as_micros() as u64, Ordering::Relaxed);
    }
    fn does(&self, thread: usize, asked: u64, job: Job) {
        let from = self.now();
        self.queued.fetch_sub(1, Ordering::Relaxed);
        self.waited.fetch_max(from.saturating_sub(asked), Ordering::Relaxed);
        self.since[thread].store(from, Ordering::Relaxed);
        let _ = catch_unwind(AssertUnwindSafe(job));
        self.since[thread].store(0, Ordering::Relaxed);
        self.spent.fetch_add(self.now() - from, Ordering::Relaxed);
    }
    fn look(&self) {
        let now = self.now();
        let on: u64 = self.since.iter().map(|s| s.load(Ordering::Relaxed)).filter(|s| *s > 0).map(|s| now.saturating_sub(s)).sum();
        let mut seen = lock(&self.seen);
        seen.push_back([now, self.spent.load(Ordering::Relaxed) + on, self.waited.swap(0, Ordering::Relaxed), self.slowest.swap(0, Ordering::Relaxed)]);
        if seen.len() > SEEN {
            seen.pop_front();
        }
    }
    /// How busy the threads were lately, from 0 to 1, and the longest wait and move in milliseconds.
    fn lately(&self) -> (f64, f64, f64) {
        let seen = lock(&self.seen);
        let (Some(a), Some(b)) = (seen.front(), seen.back()) else { return (0.0, 0.0, 0.0) };
        let load = b[1].saturating_sub(a[1]) as f64 / (b[0] - a[0]).max(1) as f64 / self.since.len() as f64;
        let most = |i: usize| seen.iter().map(|s| s[i]).max().unwrap_or(0) as f64 / 1000.0;
        (load.min(1.0), most(2), most(3))
    }
}

/// Memory in use by this process, in bytes.
fn memory() -> Option<u64> {
    let kb = |t: &str| t.trim().trim_end_matches("kB").trim().parse::<u64>().ok();
    if let Ok(s) = std::fs::read_to_string("/proc/self/status") {
        return s.lines().find_map(|l| kb(l.strip_prefix("VmRSS:")?)).map(|n| n * 1024);
    }
    let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output().ok()?;
    kb(&String::from_utf8_lossy(&out.stdout)).map(|n| n * 1024)
}

/// Games on their way back.
#[derive(Default)]
struct Returning {
    ready: VecDeque<Arc<Table>>,
    /// Those the server went down with while they were coming back. They go last and one at a time,
    /// so that if it happens again it is known which it was.
    suspects: VecDeque<Arc<Table>>,
    busy: usize,
}

pub struct Server {
    prog: Arc<Program>,
    config: Config,
    work: Arc<Work>,
    line: Mutex<Sender<(u64, Job)>>,
    diaries: Option<Diaries>,
    returning: Mutex<Returning>,
    peers: Mutex<Vec<(u64, Out)>>,
    /// The number of the last connection.
    peer: AtomicU64,
    /// How many connections there are by the new protocol.
    pub clients: AtomicUsize,
    /// No new tables are taken, so that this engine can be stopped when the last game is over.
    closing: AtomicBool,
    users: Mutex<HashSet<String>>,
    tables: Mutex<HashMap<String, Arc<Table>>>,
    /// Which table a game is at.
    games: Mutex<HashMap<String, Arc<Table>>>,
    /// How many seeds were given out, if the configuration has a first one.
    seeded: AtomicU64,
    /// What became of the last games that are gone, by the old protocol.
    fates: Mutex<VecDeque<(String, String)>>,
    messages: AtomicU64,
    room: String,
}

/// The table that a request to start a game has led to. One without a name may be any.
fn asked_for(all: &HashMap<String, Arc<Table>>, token: &str) -> Option<Arc<Table>> {
    all.values().find(|t| t.keys.as_ref().is_some_and(|k| !token.is_empty() && k.token == token)).cloned()
}
pub fn text<'a>(r: &'a Value, key: &str) -> Result<&'a str, String> {
    r.get(key).and_then(Value::as_str).ok_or_else(|| format!("missing {key}"))
}
fn number(r: &Value, key: &str) -> Option<i64> {
    r.get(key).and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
}

/// A deck as convoke sends it, and the names in it that no card has.
fn deck(p: &Program, d: &Value) -> Result<(Deck, Vec<String>), String> {
    let all = ["cards", "sideboard"].into_iter().filter_map(|k| d.get(k)?.as_array()).flatten();
    if game::is_too_much(all.map(|c| number(c, "amount").unwrap_or(1).max(0) as u64)) {
        return Err("that is too many cards".into());
    }
    let mut missing = vec![];
    let mut read = |key: &str| -> Result<Vec<Line>, String> {
        let mut out = vec![];
        for c in d.get(key).and_then(Value::as_array).into_iter().flatten() {
            let some = |k: &str| c.get(k).and_then(Value::as_str).filter(|x| !x.is_empty()).map(str::to_string);
            let l = Line { count: number(c, "amount").unwrap_or(1).max(0) as u32, name: text(c, "name")?.to_string(), set: some("set").map(|s| s.to_uppercase()), number: some("number") };
            if game::printing(p, &l).is_none() {
                missing.push(l.name.clone());
            }
            out.push(l);
        }
        Ok(out)
    };
    // XMage finds commanders in the sideboard.
    let (cards, commanders) = (read("cards")?, read("sideboard")?);
    Ok((Deck { cards, commanders, stickers: vec![] }, missing))
}

impl Server {
    /// Fails if it cannot have the diaries, as when another server is using them, or cannot tell which there are.
    pub fn new(prog: Arc<Program>, config: Config) -> Result<Arc<Server>, String> {
        let diaries = config.diary.as_ref().map(|d| Diaries::hold(&d.join(if config.name.is_empty() { "engine".into() } else { format!("engine-{}", config.name) }))).transpose()?;
        let (tx, rx) = channel::<(u64, Job)>();
        let rx = Arc::new(Mutex::new(rx));
        let work = Arc::new(Work::new(config.threads));
        for i in 0..config.threads {
            let (rx, work): (Arc<Mutex<Receiver<(u64, Job)>>>, _) = (rx.clone(), work.clone());
            // Cards call each other deeply. The stack is only paid for where it is used.
            let run = move || loop {
                let job = lock(&rx).recv();
                let Ok((asked, job)) = job else { return };
                work.does(i, asked, job);
            };
            std::thread::Builder::new().name(format!("game-{i}")).stack_size(512 << 20).spawn(run).unwrap();
        }
        let s = Server {
            prog, config, work, line: Mutex::new(tx), returning: Default::default(), peers: Default::default(), peer: Default::default(), clients: Default::default(), users: Default::default(),
            tables: Default::default(), games: Default::default(), seeded: Default::default(), fates: Default::default(), room: ids::new(""),
            closing: AtomicBool::new(diaries.as_ref().map_or(Ok(false), Diaries::is_closing)?),
            // Still going up after a restart, as clients tell questions apart by it.
            messages: AtomicU64::new(live::now() * 1_000_000),
            diaries,
        };
        if let Some(d) = &s.diaries {
            *lock(&s.fates) = d.fates()?;
        }
        let s = Arc::new(s);
        s.find()?;
        let weak = Arc::downgrade(&s);
        let mut beat = Instant::now();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(500));
            let Some(s) = weak.upgrade() else { return };
            s.work.look();
            let all: Vec<Arc<Table>> = lock(&s.tables).values().cloned().collect();
            if beat.elapsed() > BEAT {
                beat = Instant::now();
                s.beat(&all);
            }
            for t in all {
                let still = lock(&t.touched).elapsed();
                s.look_after(&t, still);
            }
        });
        Ok(s)
    }
    /// Says that the server runs, and writes down what could not be written before.
    fn beat(&self, all: &[Arc<Table>]) {
        let Some(d) = &self.diaries else { return };
        // To the next server a game that is left to it is no older than it is now. Others only seem younger.
        if !all.iter().any(|t| t.is_for_next()) {
            d.beat();
        }
        d.catch_up(&lock(&self.fates));
        all.iter().for_each(|t| lock(&t.diary).iter_mut().for_each(Diary::catch_up));
        // Whoever asks how many there are does not wait for the disk.
        let done = lock(&d.done).clone();
        done.iter().filter(|(path, to)| aside(path, to).is_ok()).for_each(|x| lock(&d.done).retain(|y| y != x));
    }
    /// Nothing has happened at this table for so long.
    fn look_after(self: &Arc<Server>, t: &Arc<Table>, still: Duration) {
        if t.away() {
            self.put_off(t);
        } else if (still > self.config.idle || still > AFTER && t.over.load(Ordering::Relaxed)) && !t.is_for_next() {
            if lock(&t.game).is_some() && !t.over.load(Ordering::Relaxed) {
                self.stopped(t, ABANDONED);
            }
            self.note(t, fate::DROPPED);
            self.close(t);
        } else if still >= self.config.sleep {
            self.doze(t);
        }
    }

    /// Puts every game that was on when the last server went down at its table again, and has them
    /// made one after another. Fails if nobody can tell which those are.
    fn find(self: &Arc<Server>) -> Result<(), String> {
        let Some(diaries) = &self.diaries else { return Ok(()) };
        let mut found = vec![];
        for path in diaries.all()? {
            let lost = |why: &str| {
                eprintln!("[engine] {} cannot be brought back: {why}", path.display());
                self.away_with(&path, "lost");
            };
            let later = |why: &dyn std::fmt::Display| {
                eprintln!("[engine] {why}. {LATER}");
                lock(&diaries.unread).push(path.clone());
            };
            let l = match diary::left(&path) {
                Ok(l) => l,
                Err(Fault::Disk(e)) => {
                    later(&e);
                    continue;
                }
                Err(Fault::Game(e)) => {
                    lost(&e);
                    continue;
                }
            };
            // Nobody could play while the server was down, so that does not count.
            let age = l.last.elapsed().unwrap_or_default().saturating_sub(diaries.down);
            // One that has ended is made again so that whoever was away can still see how, if that is no
            // trouble.
            if age > self.config.idle || l.over && (age > AFTER || l.tries > 0) {
                let why = if l.over { "it had ended".into() } else { format!("nobody has played for {} hours", age.as_secs() / 3600) };
                eprintln!("[engine] {}: {why}, so it is not brought back", path.display());
                if l.place.keys.is_none() {
                    self.became(&l.place.game, fate::DROPPED);
                }
                self.done_with(&path);
                continue;
            }
            // Twice at the same move is no accident.
            if l.doing == Some(0) || l.doing.is_none() && l.tries > STOPS {
                lost("the server went down whenever it was made again");
                continue;
            }
            let mut d = Diary::at(path.clone());
            d.ended = l.over;
            l.doing.iter().for_each(|i| d.cut(*i));
            // The next server cannot know how long there was none before this one.
            diary::touched(&path, std::time::SystemTime::now().checked_sub(age).unwrap_or(l.last));
            // Without what was just written it would do the same again.
            match d.size() {
                Ok(size) => found.push((d, l, age, size)),
                Err(e) => later(&e),
            }
        }
        // Not before all of them are told, or the rest would be as old as they look to the next one.
        diaries.beat();
        // Once the last game is over the engine is stopped, and the next one is there for new games. One
        // that cannot be read may still be on.
        if lock(&diaries.unread).is_empty() && found.iter().all(|f| f.1.over) {
            self.drain(false)?;
        }
        // What was touched last is most likely waited for, unless it has ended.
        found.sort_by_key(|f| (f.1.over, f.2));
        for (d, l, age, size) in found {
            let computers = l.start.seats.iter().filter(|s| s.skill.is_some()).count();
            let mut t = Table::new(l.place.clone(), l.start.rules, l.start.seats.len(), computers, String::new());
            let careful = l.tries > 0 && l.doing.is_none();
            t.started = AtomicBool::new(true);
            t.over = AtomicBool::new(l.over);
            t.game = Mutex::new(Some(l.place.game.clone()));
            t.diary = Mutex::new(Some(d));
            t.away = AtomicBool::new(true);
            t.left = Mutex::new(Some(Left { size, careful }));
            t.told = AtomicU64::new(0);
            lock(&t.inbox).busy = true;
            t.touched = Mutex::new(Instant::now().checked_sub(age).unwrap_or_else(Instant::now));
            if l.place.keys.is_none() {
                // It is here again, whatever had become of it: its diary could not be taken away.
                lock(&self.fates).retain(|f| f.0 != l.place.game);
                lock(&self.users).extend(l.start.seats.iter().filter(|s| s.skill.is_none()).map(|s| s.name.clone()));
            }
            t.seats = Mutex::new(l.start.seats.into_iter().map(|s| (s.name, Deck::default(), s.skill)).collect());
            let t = Arc::new(t);
            lock(&self.tables).insert(t.id.clone(), t.clone());
            lock(&self.games).insert(l.place.game, t.clone());
            let mut r = lock(&self.returning);
            if careful { r.suspects.push_back(t) } else { r.ready.push_back(t) }
        }
        // One thread is left for games that begin.
        (1..self.config.threads.max(2)).for_each(|_| self.bring_back());
        Ok(())
    }
    /// Takes no new tables from now on, or takes them again.
    fn drain(&self, on: bool) -> Result<(), String> {
        self.diaries.iter().try_for_each(|d| d.close(on))?;
        self.closing.store(on, Ordering::Relaxed);
        Ok(())
    }
    /// How many games are not back yet.
    pub fn returning(&self) -> usize {
        lock(&self.tables).values().filter(|t| t.away()).count()
    }
    /// Has a thread bring back the next game, and then the one after.
    fn bring_back(self: &Arc<Server>) {
        let s = self.clone();
        self.later(Box::new(move || {
            let mut r = lock(&s.returning);
            let next = r.ready.pop_front().or_else(|| if r.busy == 0 { r.suspects.pop_front() } else { None });
            let Some(t) = next else { return };
            r.busy += 1;
            drop(r);
            // Whatever happens to this one, the next is to have its turn.
            if let Err(down) = catch_unwind(AssertUnwindSafe(|| s.restore(&t))) {
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    *lock(&t.live) = None;
                    s.lost(&t, &Fault::of(down));
                }));
            }
            lock(&s.returning).busy -= 1;
            s.bring_back();
            s.go_on(&t);
        }));
    }
    fn restore(self: &Arc<Server>, t: &Arc<Table>) {
        let (size, careful) = lock(&t.left).as_ref().map(|l| (l.size, l.careful)).unwrap();
        // There is no diary if the table was removed in the meantime, or the start was given up.
        let note = |f: &dyn Fn(&mut Diary)| if let Some(d) = &mut *lock(&t.diary) { f(d) };
        note(&|d| d.again());
        let mut live = lock(&t.live);
        match self.again(t, size, careful) {
            Ok(l) => {
                self.returned(t, live.insert(l));
                note(&|d| d.back());
            }
            Err(e) => self.lost(t, &e),
        }
    }
    /// The number of the last connection so far. Later ones have missed what is sent now.
    fn newest(&self) -> u64 {
        let _all = lock(&self.peers);
        self.peer.load(Ordering::SeqCst)
    }
    /// Shows everyone a game that is back.
    fn returned(&self, t: &Table, l: &mut Live) {
        t.ended(l.is_over());
        if l.is_over() {
            // There is still time to hear how it ended.
            *lock(&t.touched) = Instant::now();
        }
        self.reveal(t, || l.loud());
    }
    /// Opens a game that is back, and has it shown to everyone who is there. As `send` looks at the same
    /// lock, an answer either comes before all of that and is refused, or is to what they see now.
    fn reveal(&self, t: &Table, show: impl FnOnce()) {
        *lock(&t.first) = Some(vec![]);
        show();
        let first = lock(&t.first).take().unwrap_or_default();
        let mut kept = t.kept();
        t.told.store(self.newest(), Ordering::SeqCst);
        t.away.store(false, Ordering::SeqCst);
        first.iter().for_each(|[user, method, data]| self.put(&mut kept, t, user, method, data));
        drop(kept);
        self.arrived(t);
    }
    /// Answers whoever waited for a game that was away and is not any more.
    fn arrived(&self, t: &Table) {
        let waiting = std::mem::take(&mut *lock(&t.waiting));
        waiting.into_iter().for_each(|w| self.tell(t, &w.user, w.router, w.reply));
    }
    /// Tells whoever has waited long enough for a game that there is nothing to be seen yet.
    fn put_off(&self, t: &Table) {
        let mut waiting = lock(&t.waiting);
        // If it is open by now, this would come after the question, and they are about to be answered.
        let _kept = t.kept();
        if t.away() {
            // Not in the order in which they have begun to wait: some did so at a router.
            let (late, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *waiting).into_iter().partition(|w| w.since.elapsed() >= PATIENCE);
            *waiting = rest;
            late.into_iter().for_each(|w| (w.reply)(Ok(if w.router { of_fate(fate::ON) } else { NOTHING.into() })));
        }
    }
    /// Answers whoever waited for a game that is gone.
    fn turn_away(&self, t: &Table, why: &str) {
        let game = lock(&t.game).clone().unwrap_or_default();
        let waiting = std::mem::take(&mut *lock(&t.waiting));
        waiting.into_iter().for_each(|w| (w.reply)(if w.router { Ok(of_fate(&self.fate_of(&game))) } else { Err(why.into()) }));
    }
    /// Puts away the diary of a game that this server cannot have any more, because of this. One that
    /// is left to the next server stays with its table, so that whoever ends the game still does so for good.
    fn put_away(&self, t: &Table, why: &Fault) {
        let mut its = lock(&t.diary);
        // There is none if its table was removed or its start was given up, and then nothing is lost.
        let Some(d) = its.as_mut() else { return };
        let game = lock(&t.game).clone().unwrap_or_default();
        match why {
            Fault::Disk(_) => {
                eprintln!("[engine] game {game} cannot be had now: {why}. {LATER}");
                t.for_next.store(!d.ended, Ordering::Relaxed);
                return d.called_off();
            }
            Fault::Game(_) if d.ended => {
                eprintln!("[engine] game {game} had ended, and is not shown again: {why}");
                if t.keys.is_none() {
                    self.became(&game, fate::DROPPED);
                }
                self.done_with(&d.path);
            }
            Fault::Game(_) => {
                eprintln!("[engine] game {game} is lost: {why}");
                self.away_with(&d.path, "lost");
            }
        }
        *its = None;
    }
    fn lost(&self, t: &Arc<Table>, why: &Fault) {
        self.put_away(t, why);
        // Before anybody is answered. A router that hears of it from an answer tells everybody itself.
        self.stopped(t, LOST);
        t.away.store(false, Ordering::SeqCst);
        if lock(&t.diary).is_some() {
            return self.arrived(t);
        }
        self.turn_away(t, "this game could not be brought back");
        self.drop_table(t);
    }
    /// Tells everyone that a game ends here, and why. That is because its table was removed if it was,
    /// whatever happened to the game afterwards. By the old protocol the players do not hear of that.
    fn stopped(&self, t: &Table, why: &str) {
        t.over.store(true, Ordering::Relaxed);
        let removed = self.is_removed(t);
        if t.keys.is_some() {
            return lock(&t.desk).gone(if removed { STOPPED } else { why });
        }
        if removed {
            return;
        }
        let people: Vec<String> = lock(&t.seats).iter().filter(|x| x.2.is_none()).map(|x| x.0.clone()).collect();
        // Whoever comes to watch does so before all of this, and is told now, or after it, and finds why.
        let mut kept = t.kept();
        *lock(&t.why) = Some(why.into());
        let mut all = lock(&t.watching).clone();
        all.extend(people);
        all.iter().for_each(|u| self.put(&mut kept, t, u, "GAME_OVER", &ended(why)));
    }
    fn is_removed(&self, t: &Table) -> bool {
        !lock(&self.tables).contains_key(&t.id)
    }
    /// Makes a game again from the first `size` bytes of its diary, leaving out what the engine
    /// cannot do. What comes after those is still in line, and made after this.
    fn again(self: &Arc<Server>, t: &Arc<Table>, mut size: u64, careful: bool) -> Result<Live, Fault> {
        t.away.store(true, Ordering::SeqCst);
        *lock(&t.first) = None;
        loop {
            let of = AtomicUsize::new(0);
            match catch_unwind(AssertUnwindSafe(|| self.remake(t, size, careful, &of))).map_err(Fault::of) {
                Ok(_) if self.is_removed(t) => {
                    // Nobody is to be shown it any more. Whoever removed it may not be done with that.
                    self.drop_table(t);
                    return Err(GONE.into());
                }
                Ok(r) => return r,
                // No move is to blame, and it was tried for long enough.
                Err(Fault::Disk(e)) => return Err(Fault::Disk(e)),
                // Without its last moves it would not be over.
                Err(e) if t.had_ended() => return Err(e),
                Err(Fault::Game(_)) => {}
            }
            let (at, falls) = {
                let mut s = lock(&t.stand);
                s.falls += 1;
                (s.made, s.falls)
            };
            if falls >= FALLS || at + BACK < of.into_inner() {
                return Err(format!("the engine fails at move {}", at + 1).into());
            }
            size = self.take_back(t, Some(at))?;
        }
    }
    /// Forgets the moves from this one on, also those in line, but for those that hold whatever is asked.
    /// Gives how long the diary is then, as another move may be written in it before it is read.
    fn take_back(&self, t: &Table, from: Option<usize>) -> Result<u64, Fault> {
        let mut d = lock(&t.diary);
        // Those that stay are made with the rest of the diary, and not once more after that.
        lock(&t.inbox).jobs.retain(|j| !j.noted);
        let d = d.as_mut().ok_or(GONE)?;
        from.iter().for_each(|i| d.cut(*i));
        d.size()
    }
    fn remake(self: &Arc<Server>, t: &Arc<Table>, size: u64, careful: bool, of: &AtomicUsize) -> Result<Live, Fault> {
        let past = lock(&t.diary).as_ref().ok_or(GONE)?.past(size)?;
        // If this fails, whoever watches hears of it as well, and nobody waits for those who have left.
        for x in &past.moves {
            t.follows(&x.user, &x.m);
            match x.m {
                Move::Watch => drop(lock(&self.users).insert(x.user.clone())),
                Move::Leave if t.sits(&x.user).is_ok() => drop(lock(&t.gone).insert(x.user.clone())),
                _ => {}
            }
        }
        of.store(past.answers(), Ordering::Relaxed);
        *t.kept() = Kept::default();
        {
            let mut s = lock(&t.stand);
            *s = s.anew();
        }
        let mut l = self.deal(t, &past.start)?;
        l.call(lock(&t.game).clone().unwrap_or_default());
        self.relive(t, &mut l, past, careful)?;
        Ok(l)
    }
    /// Has a game that was dealt again go the way it went.
    fn relive(&self, t: &Table, l: &mut Live, past: Past, careful: bool) -> Result<(), String> {
        let (n, went) = (past.answers(), past.went());
        l.quiet();
        l.recalls(went.start());
        l.at(Some(past.start.at));
        l.start();
        self.begun(t, l);
        let mut marks = vec![l.mark()];
        for (i, x) in past.moves.into_iter().enumerate() {
            if let Some(why) = x.differs(&marks) {
                return Err(format!("{why}; was it played on another version?"));
            }
            if let Some(d) = lock(&t.diary).as_mut().filter(|_| careful && i + BACK >= n) {
                d.doing(i);
            }
            l.at(x.at);
            if t.keys.is_some() {
                lock(&t.desk).at_lap(x.lap.as_ref());
            }
            lock(&t.stand).making = true;
            l.recalls(x.recall(i, &went));
            x.m.make(l, &x.user);
            let late = l.was_late() && !x.late;
            t.made(l.mark(), l.is_over(), late);
            marks.push(l.mark());
        }
        // No move came after the last one, to say what that had come to.
        if t.had_ended() && !l.is_over() {
            return Err("it had ended, and now it would not have".into());
        }
        l.recalls(Recall::default());
        Ok(())
    }
    /// The thread went down with this game, because of this. Has it again as it was before.
    fn fell(self: &Arc<Server>, t: &Arc<Table>, live: &mut Option<Live>, mut why: Fault) {
        *live = None;
        if lock(&t.diary).as_ref().is_some_and(|d| d.called_off) {
            return;
        }
        let (at, falls) = {
            let mut s = lock(&t.stand);
            let falls = match why {
                Fault::Game(_) => {
                    s.falls += 1;
                    s.falls
                }
                // That is not the game's fault, and only counts for as long as it gets no further.
                Fault::Disk(_) => {
                    s.stuck = (s.made, if s.stuck.0 == s.made { s.stuck.1 + 1 } else { 1 });
                    s.stuck.1
                }
            };
            (std::mem::take(&mut s.making).then_some(s.made), falls)
        };
        // The players may have heard of an end that is taken back now.
        t.over.store(t.had_ended(), Ordering::Relaxed);
        if lock(&t.diary).is_some() && falls < FALLS {
            // From here on nobody can send anything, until it is back. What `send` has taken is in line.
            let kept = t.kept();
            t.away.store(true, Ordering::SeqCst);
            drop(kept);
            match self.take_back(t, at).and_then(|size| self.again(t, size, false)) {
                Ok(l) => {
                    let data = quoted(live::FAILED);
                    let l = live.insert(l);
                    self.returned(t, l);
                    if t.keys.is_some() {
                        return l.sorry(live::FAILED);
                    }
                    lock(&t.seats).clone().iter().filter(|x| x.2.is_none()).for_each(|x| self.callback(t, &x.0, "GAME_ERROR", &data));
                    return;
                }
                Err(e) => why = e,
            }
        } else if let (Fault::Disk(_), Some(at)) = (&why, at) {
            // The next server may not have the file either, and is to have the game all the same.
            lock(&t.diary).iter_mut().for_each(|d| d.cut(at));
        }
        self.give_up(t, &why);
    }
    /// Nothing about that game can be relied on now. The others know nothing of it.
    fn give_up(&self, t: &Arc<Table>, why: &Fault) {
        self.put_away(t, why);
        self.stopped(t, &format!("{} in the rules engine", live::BROKEN));
        t.away.store(false, Ordering::SeqCst);
        self.arrived(t);
        if lock(&t.game).is_none() {
            // It never began, and never will.
            self.drop_table(t);
        }
    }

    pub fn listen(self: &Arc<Server>, on: TcpListener) {
        let s = self.clone();
        listen("engine", on, move |socket| s.clone().serve(socket));
    }
    fn serve(self: Arc<Server>, socket: TcpStream) {
        let _ = socket.set_nodelay(true);
        let Ok(out) = socket.try_clone() else { return };
        let mut from = BufReader::new(socket);
        match door::speaks(&mut from, &out) {
            Some(true) => return door::serve(self, from, out),
            Some(false) => {}
            None => return,
        }
        let Some(first) = admit("engine", &mut from, &out, self.config.key.as_deref()) else { return };
        let Some(out) = sender(&out, b"\n") else { return };
        let n = {
            let mut peers = lock(&self.peers);
            let n = self.peer.fetch_add(1, Ordering::SeqCst) + 1;
            peers.push((n, out.clone()));
            n
        };
        for r in first.into_iter().chain(requests(from)) {
            let mut due = Due(Some((r.get("id").cloned().unwrap_or(Value::Null), out.clone())));
            if r["op"] == "hello" {
                if r["events"] == false {
                    lock(&self.peers).retain(|p| p.0 != n);
                }
                due.say(Ok("{}".into()));
                continue;
            }
            self.handle(n, r, Box::new(move |r| due.say(r)));
        }
        lock(&self.peers).retain(|p| p.0 != n);
    }

    pub fn later(&self, job: Job) {
        self.work.queued.fetch_add(1, Ordering::Relaxed);
        let _ = lock(&self.line).send((self.work.now(), job));
    }
    /// Jobs of one table are done one at a time and in order, on whichever thread is free.
    pub fn at(self: &Arc<Server>, t: &Arc<Table>, job: impl FnOnce(&mut Option<Live>) + Send + 'static) {
        self.line_up(t, false, job);
    }
    fn line_up(self: &Arc<Server>, t: &Arc<Table>, noted: bool, job: impl FnOnce(&mut Option<Live>) + Send + 'static) {
        *lock(&t.touched) = Instant::now();
        let mut inbox = lock(&t.inbox);
        inbox.asleep = false;
        let act = Box::new(|live: &mut Option<Live>| {
            if let Some(l) = live {
                l.wake();
            }
            job(live);
        });
        inbox.jobs.push_back(Task { noted, act });
        if !std::mem::replace(&mut inbox.busy, true) {
            self.turn(t);
        }
    }
    /// Writes a game that nothing is happening in down as bytes.
    fn doze(self: &Arc<Server>, t: &Arc<Table>) {
        let mut inbox = lock(&t.inbox);
        if inbox.busy || std::mem::replace(&mut inbox.asleep, true) {
            return;
        }
        inbox.busy = true;
        let it = t.clone();
        let act = Box::new(move |live: &mut Option<Live>| {
            if let Some(l) = live {
                l.sleep();
            }
            it.kept().close();
        });
        inbox.jobs.push_back(Task { noted: false, act });
        self.turn(t);
    }
    fn turn(self: &Arc<Server>, t: &Arc<Table>) {
        let (s, t) = (self.clone(), t.clone());
        self.later(Box::new(move || {
            let job = lock(&t.inbox).jobs.pop_front();
            if let Some(job) = job {
                let mut live = lock(&t.live);
                live.iter_mut().for_each(Live::begins);
                let act = catch_unwind(AssertUnwindSafe(|| (job.act)(&mut live))).map_err(Fault::of);
                if let Err(down) = act.or_else(|why| catch_unwind(AssertUnwindSafe(|| s.fell(&t, &mut live, why)))) {
                    *live = None;
                    let _ = catch_unwind(AssertUnwindSafe(|| s.give_up(&t, &Fault::of(down))));
                }
                if live.as_ref().is_some_and(Live::has_more) {
                    lock(&t.inbox).jobs.push_back(Task { noted: false, act: Box::new(|live| live.iter_mut().for_each(Live::carry_on)) });
                }
            }
            s.go_on(&t);
        }));
    }
    /// One job, then back in line, so that a busy game does not hold up the others.
    fn go_on(self: &Arc<Server>, t: &Arc<Table>) {
        let mut inbox = lock(&t.inbox);
        if inbox.jobs.is_empty() {
            inbox.busy = false;
            drop(inbox);
            if self.config.sleep.is_zero() {
                self.doze(t);
            }
        } else {
            self.turn(t);
        }
    }

    /// Sends a line to every connection with one of these numbers.
    fn broadcast(&self, to: impl RangeBounds<u64>, line: Arc<str>) {
        let line: Arc<[u8]> = line.into();
        lock(&self.peers).iter().filter(|p| to.contains(&p.0)).for_each(|p| (p.1)(line.clone()));
    }
    /// A message of XMage's for one user.
    fn message(&self, t: &Table, user: &str, method: &str, data: &str) -> Arc<str> {
        let n = self.messages.fetch_add(1, Ordering::Relaxed);
        let game = lock(&t.game).clone().unwrap_or_default();
        let (object, more) = match method {
            "CHATMESSAGE" => (t.chat.as_str(), format!(",\"gameId\":\"{game}\"")),
            "START_GAME" | "JOINED_TABLE" => (t.id.as_str(), String::new()),
            _ => (game.as_str(), String::new()),
        };
        format!("{{\"event\":\"callback\",\"user\":{},\"method\":\"{method}\",\"objectId\":\"{object}\",\"messageId\":{n},\"data\":{data}{more}}}", quoted(user)).into()
    }
    /// Sends one user a message, and keeps what a returning client will need.
    fn callback(&self, t: &Table, user: &str, method: &str, data: &str) {
        // Held until it is sent, so that nobody is sent something older after it.
        let mut kept = t.kept();
        // Once a game has been given up they have heard how it ended, and nothing comes after that.
        if lock(&t.why).is_none() {
            self.put(&mut kept, t, user, method, data);
        }
    }
    fn put(&self, kept: &mut Kept, t: &Table, user: &str, method: &str, data: &str) {
        let line = self.message(t, user, method, data);
        let mine = kept.open().shown.entry(user.to_string()).or_default();
        if matches!(method, "GAME_INIT" | "GAME_UPDATE") {
            mine.view = Some(data.into());
        } else if asks(method) || matches!(method, "GAME_UPDATE_AND_INFORM" | "GAME_OVER") {
            // A question, or that there is none.
            // The view came with the question, so the question is where it is read from. If it has none,
            // the last one still is what there is to see.
            let view = if data.contains("\"gameView\":{") { None } else { mine.seen() };
            *mine = Shown { view, prompt: Some(line.clone()), answered: false };
        }
        if method == "GAME_OVER" {
            // Before anybody hears it, so that whoever then asks is told the same.
            t.over.store(true, Ordering::Relaxed);
        }
        self.broadcast(.., line);
    }

    /// The engine this is on, if it is not this one.
    fn elsewhere<'a>(&self, id: &'a str) -> Option<&'a str> {
        ids::engine(id).filter(|n| *n != self.config.name)
    }
    /// Says that there is no such table or game, and where it would be.
    pub fn none(&self, what: &str, id: &str) -> String {
        match self.elsewhere(id) {
            Some(n) => format!("{what} {id} is on {}, and this is {}", ids::called(n), ids::called(&self.config.name)),
            None => format!("no {what} {id}"),
        }
    }
    fn table(&self, r: &Value) -> Result<Arc<Table>, String> {
        let id = text(r, "tableId")?;
        lock(&self.tables).get(id).filter(|t| t.keys.is_none()).cloned().ok_or_else(|| self.none("table", id))
    }
    fn game(&self, r: &Value) -> Result<Arc<Table>, String> {
        let id = text(r, "gameId")?;
        lock(&self.games).get(id).filter(|t| t.keys.is_none()).cloned().ok_or_else(|| self.none("game", id))
    }
    fn user(&self, r: &Value) -> Result<String, String> {
        let u = text(r, "user")?;
        if lock(&self.users).contains(u) { Ok(u.into()) } else { Err(format!("not logged in: {u}")) }
    }
    /// Notes what becomes of a game that is about to go, or that the next server will not have, unless that
    /// is known already.
    fn note(&self, t: &Table, fate: &str) {
        let game = lock(&t.game).clone().filter(|_| t.keys.is_none());
        // Somebody may have missed how it ended, whatever becomes of its table after that.
        let fate = if t.over.load(Ordering::Relaxed) { fate::DROPPED } else { fate };
        game.iter().for_each(|g| self.became(g, fate));
    }
    /// The next server is asked as well, so it is written down where the diaries are.
    fn became(&self, game: &str, fate: &str) {
        let mut all = lock(&self.fates);
        if all.iter().any(|f| f.0 == game) {
            return;
        }
        all.push_back((game.into(), fate.into()));
        if all.len() > FATES {
            all.pop_front();
        }
        if let Some(d) = &self.diaries {
            d.note(&all);
        }
    }
    /// What has become of a game that is not here.
    fn fate_of(&self, game: &str) -> String {
        lock(&self.fates).iter().find(|f| f.0 == game).map_or(fate::LOST, |f| &f.1).into()
    }
    pub fn drop_table(&self, t: &Arc<Table>) {
        let was = lock(&self.tables).remove(&t.id).is_some();
        t.for_next.store(false, Ordering::Relaxed);
        let gone = match lock(&t.game).clone() {
            Some(game) => Some(game).filter(|g| lock(&self.games).remove(g).is_some()),
            None => Some(t.id.clone()).filter(|_| was),
        };
        if let Some(id) = gone.filter(|_| t.keys.is_none()) {
            // For routers, which have many clients that know of the game, or of the table if its match had not
            // started. It is not for its players.
            self.broadcast(.., removed(&id).into());
        }
        if let Some(d) = lock(&t.diary).take() {
            self.done_with(&d.path);
        }
        // Its game was coming back, and need not any more.
        self.turn_away(t, GONE);
    }
    /// Takes a table away with whatever is at it. If its game is still in line to begin, it does, and
    /// what comes of that is taken away as well.
    pub fn close(self: &Arc<Server>, t: &Arc<Table>) {
        self.note(t, fate::REMOVED);
        self.drop_table(t);
        let (s, it) = (self.clone(), t.clone());
        self.at(t, move |live| {
            *live = None;
            s.note(&it, fate::REMOVED);
            s.drop_table(&it);
        });
    }
    /// Ends a game that this server has no table for, as its diary could not be read. Says whether there is
    /// such a game.
    pub fn forget(&self, game: &str) -> bool {
        let Some(d) = &self.diaries else { return false };
        let path = d.of(game);
        let mut unread = lock(&d.unread);
        let Some(i) = unread.iter().position(|p| *p == path) else { return false };
        unread.remove(i);
        drop(unread);
        self.became(game, fate::REMOVED);
        self.done_with(&path);
        true
    }
    /// Notes that a game has begun. If its start was given up it is over, and there is nothing to bring
    /// back: how far it came by then cannot be found out again, and another time it might not even end.
    pub fn begun(&self, t: &Table, l: &mut Live) {
        if l.was_late() {
            if let Some(d) = lock(&t.diary).take() {
                self.done_with(&d.path);
            }
            // The next server is asked by whoever missed that.
            self.note(t, fate::DROPPED);
        }
        t.begun(l);
    }
    fn done_with(&self, diary: &std::path::Path) {
        self.away_with(diary, if self.config.keep { "over" } else { "" });
    }
    /// The next server is not to have this diary, see `aside`. If that fails, it is tried again later.
    fn away_with(&self, diary: &std::path::Path, to: &'static str) {
        if let Err(e) = aside(diary, to) {
            eprintln!("[engine] {} cannot be taken away now: {e}. If the engine stops before it is, the next one has this game again", diary.display());
            self.diaries.iter().for_each(|d| lock(&d.done).push((diary.into(), to)));
        }
    }

    fn handle(self: &Arc<Server>, peer: u64, r: Value, reply: Reply) {
        let op = r.get("op").and_then(Value::as_str).unwrap_or("").to_string();
        match op.as_str() {
            // Work for a thread with the stack for it.
            "resolveDeck" | "joinTable" => {
                let s = self.clone();
                self.later(Box::new(move || reply(if op == "joinTable" { s.join(&r) } else { s.resolve(&r) }.map(|v| v.to_string()))));
            }
            "startMatch" => {
                let (u, t) = match self.user(&r).and_then(|u| Ok((u, self.table(&r)?))) {
                    Ok(x) => x,
                    Err(e) => return reply(Err(e)),
                };
                if t.owner != u {
                    return reply(Ok(json!({"done": false, "error": "only the owner of a table can start its match"}).to_string()));
                }
                let (s, it) = (self.clone(), t.clone());
                self.at(&t, move |live| match s.start(&it, live) {
                    Ok(()) => {
                        reply(Ok("{\"done\":true}".into()));
                        let l = live.as_mut().unwrap();
                        l.start();
                        l.at(None);
                        s.begun(&it, l);
                    }
                    Err(e) => reply(Ok(json!({"done": false, "error": e}).to_string())),
                });
            }
            "leaveTable" => match self.user(&r).and_then(|u| Ok((u, self.table(&r)?))) {
                Ok((u, t)) => self.leave(u, t, false, reply),
                Err(e) => reply(Err(e)),
            },
            "removeTable" => match self.user(&r).and_then(|u| Ok((u, self.table(&r)?))) {
                Ok((u, t)) if t.owner != u => reply(Ok(json!({"done": false, "error": "only the owner of a table can remove it"}).to_string())),
                Ok((_, t)) => {
                    // It may be about to begin, and nobody is to hear of that after they hear that it is gone.
                    let begun = lock(&t.game).is_some();
                    self.close(&t);
                    let done = || Ok("{\"done\":true}".into());
                    if begun {
                        return reply(done());
                    }
                    self.at(&t, move |_| reply(done()));
                }
                Err(e) => reply(Err(e)),
            },
            "snapshot" => self.snapshot(peer, &r, reply),
            "fate" => self.fate(peer, &r, reply),
            "watch" | "stopWatching" => self.look_on(op == "watch", &r, reply),
            "send" => reply(self.send(peer, &r).map(|v| v.to_string())),
            _ => reply(self.dispatch(&op, &r).map(|v| v.to_string())),
        }
    }

    /// Somebody without a seat comes to watch a game, or goes.
    fn look_on(self: &Arc<Server>, comes: bool, r: &Value, reply: Reply) {
        let no = |why: &str| Ok(json!({"done": false, "error": why}).to_string());
        let (u, t) = match self.user(r).and_then(|u| Ok((u, self.game(r)?))) {
            Ok(x) => x,
            Err(e) => return reply(Err(e)),
        };
        if !t.watchable {
            return reply(no(CLOSED));
        }
        let sits = lock(&t.seats).iter().any(|s| s.0 == u);
        // Held until all is sent, so that nobody hears that the game is on after they heard how it ended,
        // or hears that twice from `stopped`. Whoever asks again while the last move is made may hear it
        // from that and once more, as nobody knows whether the first got through.
        let mut kept = t.kept();
        if t.away() {
            return reply(no(COMING));
        }
        // A player has a seat to leave, which is something else.
        if !comes && sits {
            return reply(Ok("{\"done\":true}".into()));
        }
        self.make(&t, u.clone(), if comes { Move::Watch } else { Move::Leave });
        // A router has to know who hears nothing more of the game.
        reply(Ok(if comes { json!({"done": true, "over": t.over.load(Ordering::Relaxed)}) } else { json!({"done": true, "left": true}) }.to_string()));
        let why = lock(&t.why).clone().filter(|_| comes);
        if let Some(why) = why {
            self.put(&mut kept, &t, &u, "GAME_OVER", &ended(&why));
        }
    }

    /// Somebody gets up from a table, which is giving up once its match has started. `waited` if its
    /// game was only just being dealt when they asked for it.
    fn leave(self: &Arc<Server>, u: String, t: Arc<Table>, waited: bool, reply: Reply) {
        let done = || Ok("{\"done\":true}".into());
        {
            let mut seats = lock(&t.seats);
            if !t.started.load(Ordering::Relaxed) {
                seats.retain(|s| s.0 != u);
                drop(seats);
                return reply(done());
            }
        }
        if let Err(e) = t.sits(&u) {
            return reply(Err(e));
        }
        if lock(&t.game).is_none() {
            if waited {
                return reply(Err(GONE.into()));
            }
            // It is about to begin, or fails to, and can be left after that.
            let (s, it) = (self.clone(), t.clone());
            return self.at(&t, move |_| s.leave(u, it, true, reply));
        }
        self.make(&t, u.clone(), Move::Leave);
        self.make(&t, u.clone(), Move::Act(intern("CONCEDE"), None));
        let (it, s) = (t.clone(), self.clone());
        self.at(&t, move |live| {
            let mut gone = lock(&it.gone);
            gone.insert(u);
            if live.as_ref().is_none_or(|l| l.is_over()) && lock(&it.seats).iter().all(|x| x.2.is_some() || gone.contains(&x.0)) {
                *live = None;
                s.note(&it, fate::DROPPED);
                s.drop_table(&it);
            }
        });
        reply(done())
    }

    fn dispatch(self: &Arc<Server>, op: &str, r: &Value) -> Res {
        let done = || Ok(json!({"done": true}));
        match op {
            "ping" => Ok(json!({})),
            "status" => Ok(self.status()),
            "drain" => {
                self.drain(r.get("on") != Some(&Value::Bool(false)))?;
                Ok(self.status())
            }
            "login" => {
                let u = text(r, "user")?;
                if !game::is_name(u) {
                    return Err(NAME.into());
                }
                lock(&self.users).insert(u.into());
                Ok(json!({"user": u, "roomId": self.room}))
            }
            "logout" => {
                lock(&self.users).remove(text(r, "user")?);
                Ok(json!({}))
            }
            "gameTypes" => {
                self.user(r)?;
                let games: Vec<Value> = game::GAMES.iter().map(|g| json!({"name": g.0, "minPlayers": g.2, "maxPlayers": g.3})).collect();
                Ok(json!({"gameTypes": games, "deckTypes": game::DECKS.iter().map(|d| d.0).collect::<Vec<_>>()}))
            }
            "createTable" => self.create(r),
            "chat" => {
                let (u, t, m) = (self.user(r)?, self.game(r)?, text(r, "message")?.to_string());
                t.is_for(&u)?;
                self.at(&t, move |live| {
                    if let Some(l) = live {
                        l.talk(&u, &m);
                    }
                });
                done()
            }
            _ => Err(format!("unknown op {op}")),
        }
    }

    /// How many games the next server may have that are not on here: this one could not go on with them, or
    /// cannot take their diaries away just now.
    fn for_next(&self) -> usize {
        let here = self.diaries.as_ref().map_or(0, |d| lock(&d.unread).len() + lock(&d.done).len());
        here + lock(&self.tables).values().filter(|t| t.is_for_next()).count()
    }
    /// How much is going on here, for whoever decides where the next table goes or looks after this
    /// machine. Nobody has to be logged in for it.
    fn status(&self) -> Value {
        let all: Vec<Arc<Table>> = lock(&self.tables).values().cloned().collect();
        let on: Vec<&Arc<Table>> = all.iter().filter(|t| lock(&t.game).is_some() && !t.over.load(Ordering::Relaxed)).collect();
        let (load, waited, slowest) = self.work.lately();
        json!({
            "name": self.config.name,
            "closing": self.closing.load(Ordering::Relaxed),
            "version": env!("CARGO_PKG_VERSION"),
            "cards": self.prog.data.cards().by_name.len(),
            "uptime": self.work.began.elapsed().as_secs(),
            "tables": all.len(),
            "games": on.len(),
            "asleep": on.iter().filter(|t| lock(&t.inbox).asleep).count(),
            "returning": on.iter().filter(|t| t.away()).count(),
            "players": on.iter().map(|t| t.size - t.computers).sum::<usize>(),
            "computers": on.iter().map(|t| t.computers).sum::<usize>(),
            "connections": lock(&self.peers).len() + self.clients.load(Ordering::Relaxed),
            "threads": self.config.threads,
            "load": (load * 1000.0).round() / 1000.0,
            "queued": self.work.queued.load(Ordering::Relaxed),
            "longestWaitMs": waited,
            "longestMoveMs": slowest,
            "moves": self.work.moves.load(Ordering::Relaxed),
            "memory": memory(),
            "forNext": self.for_next(),
            "recovers": self.diaries.is_some(),
        })
    }

    fn resolve(&self, r: &Value) -> Res {
        let d = r.get("deck").ok_or("missing deck")?;
        let (found, missing) = deck(&self.prog, d)?;
        let all = self.prog.data.cards();
        let list = |lines: &[Line]| -> Vec<Value> {
            let known = lines.iter().filter_map(|l| Some((l, &all.cards[game::printing(&self.prog, l)? as usize])));
            known.map(|(l, c)| json!({"cardName": c.name, "cardNumber": c.number, "setCode": all.sets[c.set as usize].code, "amount": l.count})).collect()
        };
        let name = d.get("name").and_then(Value::as_str).unwrap_or("convoke deck");
        Ok(json!({"deck": {"name": name, "cards": list(&found.cards), "sideboard": list(&found.commanders)}, "unresolved": missing}))
    }

    fn create(&self, r: &Value) -> Res {
        let owner = self.user(r)?;
        if self.closing.load(Ordering::Relaxed) {
            return Err(FULL.into());
        }
        let kind = text(r, "gameType")?;
        let Some(g) = game::GAMES.iter().find(|g| g.0 == kind) else { return Err(format!("no game type {kind}")) };
        let deck = text(r, "deckType")?;
        if !game::DECKS.iter().any(|d| d.0 == deck) {
            return Err(format!("no deck type {deck}"));
        }
        let seats = r.get("seats").and_then(Value::as_array).ok_or("missing seats")?;
        if let Some(s) = seats.iter().find(|s| !matches!(s.as_str(), Some("human" | "ai"))) {
            return Err(format!("unknown player type {s}"));
        }
        let computers = seats.iter().filter(|s| s.as_str() == Some("ai")).count();
        if computers == seats.len() {
            return Err("a table needs at least one person".into());
        }
        if !(g.2..=g.3).contains(&seats.len()) {
            return Err(format!("{kind} is for {} to {} players", g.2, g.3));
        }
        if number(r, "winsNeeded").is_some_and(|n| n != 1) {
            return Err("only single games are supported yet".into());
        }
        let new = || ids::new(&self.config.name);
        let place = Place { table: new(), game: String::new(), chat: new(), owner, watchable: r.get("spectators").and_then(Value::as_bool).unwrap_or(true), keys: None };
        let rules = Rules { name: text(r, "name")?.into(), game: kind.into(), deck: deck.into(), free_mulligans: number(r, "freeMulligans").unwrap_or((seats.len() > 2) as i64) as i32, plain: false };
        let mut t = Table::new(place, rules, seats.len(), computers, r.get("password").and_then(Value::as_str).unwrap_or("").into());
        t.seed = self.deals();
        let id = t.id.clone();
        lock(&self.tables).insert(id.clone(), Arc::new(t));
        Ok(json!({"tableId": id}))
    }

    fn join(&self, r: &Value) -> Res {
        let (u, t) = (self.user(r)?, self.table(r)?);
        let skill = match r.get("playerType").and_then(Value::as_str) {
            None | Some("human") => None,
            Some("ai") => Some(number(r, "skill").unwrap_or(1).clamp(1, 10) as i32),
            Some(p) => return Err(format!("unknown player type {p}")),
        };
        // The table's owner brings the computers, under names of their own.
        let name = if skill.is_some() { text(r, "seatName")?.to_string() } else { u.clone() };
        if !game::is_name(&name) {
            return Err(NAME.into());
        }
        let refuse = |why: &str| {
            let data = json!(["Join Table", why]).to_string();
            self.callback(&t, &u, "SHOW_USERMESSAGE", &data);
            Ok(json!({"joined": false, "error": why}))
        };
        if skill.is_some() && t.owner != u {
            return refuse("Only the owner of a table can bring a computer to it.");
        }
        let (deck, missing) = deck(&self.prog, r.get("deck").ok_or("missing deck")?)?;
        if !missing.is_empty() {
            return Ok(json!({"joined": false, "unresolved": missing}));
        }
        if !t.password.is_empty() && r.get("password").and_then(Value::as_str) != Some(&t.password) {
            return refuse("Wrong password.");
        }
        let faults = game::faults(&self.prog, &t.rules.deck, &deck)?;
        if !faults.is_empty() {
            return refuse(&format!("This deck does not fit {}. {}", t.rules.deck, faults.join(". ")));
        }
        let mut seats = lock(&t.seats);
        if seats.iter().any(|s| s.0 == name) {
            drop(seats);
            return refuse(if skill.is_some() { "That name is taken at this table." } else { "You can join a table only one time." });
        }
        let taken = seats.iter().filter(|s| s.2.is_some() == skill.is_some()).count();
        if t.started.load(Ordering::Relaxed) || taken >= if skill.is_some() { t.computers } else { t.size - t.computers } {
            drop(seats);
            return refuse("No available seats.");
        }
        seats.push((name, deck, skill));
        drop(seats);
        if skill.is_some() {
            return Ok(json!({"joined": true}));
        }
        let data = json!({"roomId": self.room, "currentTableId": t.id, "time": 0, "flag": false}).to_string();
        self.callback(&t, &u, "JOINED_TABLE", &data);
        Ok(json!({"joined": true}))
    }

    /// What the next table is dealt by. With a seed for the server that is one after another, so it is asked
    /// for in the order in which a connection asks for tables.
    pub fn deals(&self) -> u64 {
        self.config.seed.map_or_else(random, |first| first.wrapping_add(self.seeded.fetch_add(1, Ordering::Relaxed)))
    }

    /// Deals the game and tells everyone it is on. It starts with the first question.
    pub fn start(self: &Arc<Server>, t: &Arc<Table>, live: &mut Option<Live>) -> Result<(), String> {
        let seats = {
            // Nobody sits down or gets up from here on.
            let seats = lock(&t.seats);
            if seats.len() < t.size {
                return Err(format!("{} of {} seats are taken", seats.len(), t.size));
            }
            if t.started.swap(true, Ordering::Relaxed) {
                return Err("this match has already started".into());
            }
            seats.clone()
        };
        let users: Vec<String> = seats.iter().filter(|s| s.2.is_none()).map(|s| s.0.clone()).collect();
        let start = self.start_of(t, seats.into_iter().map(|(name, deck, skill)| Seat { name, deck, skill }).collect());
        let mut l = self.deal(t, &start).inspect_err(|_| t.started.store(false, Ordering::Relaxed))?;
        let id = ids::new(&self.config.name);
        l.call(id.clone());
        let newest = self.newest();
        [&t.told, &t.began].iter().for_each(|x| x.store(newest, Ordering::SeqCst));
        l.at(Some(start.at));
        if let Some(all) = &self.diaries {
            *lock(&t.diary) = Some(Diary::begin(all.of(&id), &t.place(&id), &start));
        }
        // The game has the cards now.
        lock(&t.seats).iter_mut().for_each(|s| s.1 = Deck::default());
        lock(&self.games).insert(id.clone(), t.clone());
        for u in users.iter().filter(|_| t.keys.is_none()) {
            self.callback(t, u, "START_GAME", &started(t, &id, &l, u).to_string());
        }
        // Whoever finds it here can rely on that everyone was told.
        *lock(&t.game) = Some(id);
        *live = Some(l);
        Ok(())
    }

    /// What the game at a table begins with, now that these sit there.
    fn start_of(&self, t: &Table, seats: Vec<Seat>) -> Start {
        Start { rules: t.rules.clone(), seats, seed: t.seed, secret: random() | 1, room: self.config.room, think: self.config.think, at: live::now() }
    }
    fn deal(self: &Arc<Server>, t: &Arc<Table>, start: &Start) -> Result<Live, String> {
        if t.keys.is_none() {
            return start.deal(&self.prog, self.sender(t));
        }
        let mut l = start.deal_at(&self.prog, t.desk.clone())?;
        l.scribe = Some(Box::new(Scribe { table: Arc::downgrade(t), work: self.work.clone(), from: Mutex::new(Instant::now()) }));
        Ok(l)
    }

    // What `door` needs.
    pub fn config(&self) -> &Config {
        &self.config
    }
    pub fn program(&self) -> &Arc<Program> {
        &self.prog
    }
    pub fn is_closing(&self) -> bool {
        self.closing.load(Ordering::Relaxed)
    }
    /// A number for a new connection.
    pub fn peer(&self) -> u64 {
        self.peer.fetch_add(1, Ordering::SeqCst) + 1
    }
    pub fn about(&self) -> crate::proto::Status {
        let games = lock(&self.tables).values().filter(|t| lock(&t.game).is_some() && !t.over.load(Ordering::Relaxed)).count();
        let (up, mb) = (self.work.began.elapsed().as_secs() as u32, memory().unwrap_or(0) >> 20);
        crate::proto::Status { games: games as u32, seconds_up: up, memory_mb: mb as u32, draining: self.is_closing(), for_next: self.for_next() as u32, ..Default::default() }
    }
    /// A game that is played by the new protocol.
    pub fn played(&self, game: &str) -> Option<Arc<Table>> {
        lock(&self.games).get(game).filter(|t| t.keys.is_some()).cloned()
    }
    /// Whether a game is being played on at this moment, by the computers at it or by an answer's doing.
    pub fn at_work(&self, t: &Table) -> bool {
        !t.away() && lock(&t.inbox).busy
    }
    /// Someone wants to see this game, so if it is still to come back it goes before the others.
    pub fn wanted(&self, t: &Arc<Table>) {
        let ready = &mut lock(&self.returning).ready;
        if let Some(t) = ready.iter().position(|x| Arc::ptr_eq(x, t)).and_then(|i| ready.remove(i)) {
            ready.push_front(t);
        }
    }
    /// The table of a request to start a game, by what its host called it, if there was one.
    pub fn table_of(&self, token: &str) -> Option<Arc<Table>> {
        asked_for(&lock(&self.tables), token)
    }
    /// A table where everyone sits already. If there is one for the same request, it is that one, and
    /// not new. Else it is dealt by this seed.
    pub fn table_for(&self, rules: Rules, seats: Vec<Seat>, keys: Keys, seed: u64) -> (Arc<Table>, bool) {
        let new = || ids::new(&self.config.name);
        let place = Place { table: new(), game: String::new(), chat: String::new(), owner: String::new(), watchable: false, keys: Some(keys) };
        let computers = seats.iter().filter(|s| s.skill.is_some()).count();
        let mut t = Table::new(place, rules, seats.len(), computers, String::new());
        t.seed = seed;
        *lock(&t.seats) = seats.into_iter().map(|s| (s.name, s.deck, s.skill)).collect();
        let mut all = lock(&self.tables);
        if let Some(t) = t.keys.as_ref().and_then(|k| asked_for(&all, &k.token)) {
            return (t, false);
        }
        let t = Arc::new(t);
        all.insert(t.id.clone(), t.clone());
        (t, true)
    }

    /// Where a game sends its messages.
    fn sender(self: &Arc<Server>, t: &Arc<Table>) -> live::Send {
        let (s, it) = (Arc::downgrade(self), Arc::downgrade(t));
        Arc::new(move |user, method, data| {
            let (Some(s), Some(t)) = (s.upgrade(), it.upgrade()) else { return };
            if method == "CHATMESSAGE" {
                // Everyone gets the same lines, so they are kept once.
                let mut kept = t.kept();
                let log = &mut kept.open().log;
                if t.owner == user {
                    log.push_back(data.into());
                    if log.len() > LOG_KEPT {
                        log.pop_front();
                    }
                }
            }
            // While it is made again, a game only says what it has said before, or what came of a move that
            // was in line. That is in the log that comes with a snapshot.
            if !t.away() {
                s.callback(&t, user, method, data);
            } else if let Some(first) = &mut *lock(&t.first) {
                first.push([user, method, data].map(String::from));
            }
        })
    }

    /// Whoever sits there gives up a game that is left to the next server, which has it without them. Says
    /// whether it is.
    pub fn concede(self: &Arc<Server>, t: &Arc<Table>, seat: usize) -> bool {
        let user = lock(&t.seats).get(seat).map(|s| s.0.clone());
        let Some(user) = user.filter(|_| t.is_for_next()) else { return false };
        self.make(t, user, Move::Act(intern("CONCEDE"), None));
        true
    }
    /// Writes a move down and makes it, when the game gets to it.
    fn make(self: &Arc<Server>, t: &Arc<Table>, user: String, m: Move) {
        t.follows(&user, &m);
        let mut diary = lock(&t.diary);
        let at = live::now();
        // The next server is only told what does not depend on the game, as who has left.
        if let Some(d) = diary.as_mut().filter(|d| !d.called_off || m.holds()) {
            let mark = lock(&t.stand).mark().filter(|_| !t.away() && !d.called_off);
            d.note(&user, &m, None, at, mark);
        }
        let (s, it) = (self.clone(), t.clone());
        self.line_up(t, true, move |live| {
            if matches!(m, Move::Leave) && it.sits(&user).is_err() {
                // There is nothing to show them again.
                it.kept().open().shown.remove(&user);
            }
            let Some(l) = live.as_mut() else { return };
            lock(&it.stand).making = true;
            let from = Instant::now();
            // The log says when this was asked for, which is also what the diary says.
            l.at(Some(at));
            m.make(l, &user);
            l.at(None);
            it.made(l.mark(), l.is_over(), l.was_late());
            s.work.made(from);
        });
    }

    fn send(self: &Arc<Server>, peer: u64, r: &Value) -> Res {
        let (u, t) = (self.user(r)?, self.game(r)?);
        t.sits(&u)?;
        let m = Move::read(r)?;
        if matches!(m, Move::Watch | Move::Leave | Move::Settings(_)) {
            return Err("unknown send kind".into());
        }
        // Held until the move is in line. Meanwhile nothing is shown to anybody, and the game does not go
        // away, see `reveal` and `fell`.
        let mut kept = t.kept();
        if t.away() {
            return Err(COMING.into());
        }
        if peer > t.told.load(Ordering::SeqCst) {
            // It may be the answer to a question that has been answered since.
            drop(kept);
            self.show_again(&t);
            return Err(UNSEEN.into());
        }
        // Answered, so there is nothing to show again until the next question. If this came too late, how
        // the game has ended still is.
        if !matches!(m, Move::Act(..)) {
            if let Some(mine) = kept.open().shown.get_mut(&u) {
                mine.answered = !mine.prompt.as_ref().is_some_and(|p| p.contains(OVER));
            }
        }
        self.make(&t, u, m);
        drop(kept);
        Ok(json!({"done": true}))
    }
    /// Sends the connections that came after it what everyone was last sent.
    fn show_again(&self, t: &Table) {
        // Reading it opens it, so it is to be closed again.
        lock(&t.inbox).asleep = false;
        // Held to the end, so that nothing newer is sent before this.
        let mut kept = t.kept();
        let (from, to) = (t.told.load(Ordering::SeqCst), self.newest());
        for (u, x) in &kept.open().shown {
            self.last(t, u, x).into_iter().for_each(|l| self.broadcast(from + 1..=to, l));
        }
        // They can answer once they have the question.
        t.told.store(to, Ordering::SeqCst);
    }
    /// What this user was last sent, or what they see if they have answered that.
    fn last(&self, t: &Table, user: &str, x: &Shown) -> Option<Arc<str>> {
        x.asked().cloned().or_else(|| Some(self.message(t, user, "GAME_UPDATE", &x.seen()?)))
    }

    /// Shows a user their game.
    fn snapshot(&self, peer: u64, r: &Value, reply: Reply) {
        // It may have been with a router already, while this engine was away.
        let waited = Duration::from_millis(r["waited"].as_u64().unwrap_or(0)).min(PATIENCE);
        let since = Instant::now().checked_sub(waited).unwrap_or_else(Instant::now);
        match self.user(r).and_then(|u| Ok((u, self.game(r)?))).and_then(|x| x.1.is_for(&x.0).map(|()| x)) {
            Ok((u, t)) => self.look(peer, &t, Waiting { since, user: u, router: false, reply }),
            Err(e) => reply(Err(e)),
        }
    }
    /// Tells a router what has become of a game, or of a table, which it asks about in the same way.
    fn fate(self: &Arc<Server>, peer: u64, r: &Value, reply: Reply) {
        let (u, id) = match self.user(r).and_then(|u| Ok((u, text(r, "gameId")?))) {
            Ok(x) => x,
            Err(e) => return reply(Err(e)),
        };
        let t = lock(&self.games).get(id).cloned();
        let table = lock(&self.tables).get(id).filter(|t| t.keys.is_none()).cloned();
        match (t, table) {
            (Some(t), _) if t.keys.is_some() || t.is_for(&u).is_err() => reply(Ok(of_fate(fate::CLOSED))),
            // They know how it ended, and are not shown that once more.
            (Some(t), _) if r["over"] == true && t.over.load(Ordering::Relaxed) => reply(Ok(of_fate(fate::OVER))),
            (Some(t), _) => self.look(peer, &t, Waiting { since: Instant::now(), user: u, router: true, reply }),
            (None, Some(t)) if t.started.load(Ordering::Relaxed) => self.has_begun(peer, &t, u, reply),
            (None, Some(_)) => reply(Ok(of_fate(fate::ON))),
            // Only the engine it was on knows that.
            (None, None) if self.elsewhere(id).is_some() => reply(Err(self.none("game", id))),
            (None, None) if self.diaries.as_ref().is_some_and(|d| lock(&d.unread).contains(&d.of(id))) => reply(Ok(of_fate(fate::ON))),
            (None, None) => reply(Ok(of_fate(&self.fate_of(id)))),
        }
    }
    /// Tells a router of a match that has started. If this player has missed that, as their connection is
    /// newer, it comes with what they were sent then, and they are shown the game.
    fn has_begun(self: &Arc<Server>, peer: u64, t: &Arc<Table>, user: String, reply: Reply) {
        self.wanted(t);
        let (s, it) = (self.clone(), t.clone());
        // It may still be dealt, or be on its way back.
        self.at(t, move |live| {
            let game = lock(&it.game).clone();
            // It could not be dealt. Unless that took the table with it, it can be started again.
            let Some(game) = game else { return reply(Ok(of_fate(&if s.is_removed(&it) { s.fate_of(&it.id) } else { fate::ON.into() }))) };
            let Some(l) = live else { return s.fate(peer, &json!({"user": user, "gameId": game}), reply) };
            let missed = peer > it.began.load(Ordering::SeqCst) && it.sits(&user).is_ok();
            let start = missed.then(|| started(&it, &game, l, &user));
            // Held until it is sent, as in `callback`.
            let mut kept = it.kept();
            reply(Ok(json!({"fate": fate::BEGUN, "start": start}).to_string()));
            if !missed {
                return;
            }
            if peer > it.told.load(Ordering::SeqCst) {
                drop(kept);
                return s.show_again(&it);
            }
            // The game was shown there already, but before this player knew of it.
            let line = kept.open().shown.get(&user).and_then(|x| s.last(&it, &user, x));
            line.into_iter().for_each(|l| s.broadcast(peer..=peer, l));
        });
    }
    fn look(&self, peer: u64, t: &Arc<Table>, w: Waiting) {
        let mut waiting = lock(&t.waiting);
        if t.away() {
            waiting.push(w);
            return self.wanted(t);
        }
        drop(waiting);
        self.tell(t, &w.user, w.router, w.reply);
        // A router is shown the game this way too, for its client.
        if peer > t.told.load(Ordering::SeqCst) {
            self.show_again(t);
        }
    }
    /// Answers with what this user was last shown, and a router with what has become of the game.
    fn tell(&self, t: &Table, user: &str, router: bool, reply: Reply) {
        if !router {
            // Reading it opens it, so it is to be closed again.
            lock(&t.inbox).asleep = false;
        }
        // Held until it is sent, as in `callback`.
        let mut kept = t.kept();
        let over = t.over.load(Ordering::Relaxed);
        reply(Ok(if router { of_fate(if over { fate::OVER } else { fate::ON }) } else { shown(kept.open(), user, over) }));
    }
}

/// What a user was last shown. A router looks for `over` at the start of this.
fn shown(kept: &Kept, user: &str, over: bool) -> String {
    let mine = kept.shown.get(user).cloned().unwrap_or_default();
    let log = kept.log.iter().map(|l| l.to_string()).collect::<Vec<_>>().join(",");
    format!("{{\"over\":{over},\"view\":{},\"prompt\":{},\"log\":[{log}]}}", mine.seen().as_deref().unwrap_or("null"), mine.asked().map_or("null", |p| p))
}
/// What is told of the end of a game that has nothing more to show.
fn ended(why: &str) -> String {
    json!({"message": why}).to_string()
}
/// What a player is sent when their match starts.
fn started(t: &Table, game: &str, l: &Live, user: &str) -> Value {
    json!({"currentTableId": t.id, "gameId": game, "playerId": l.player(user), "time": 0, "flag": false})
}
fn of_fate(what: &str) -> String {
    format!("{{\"fate\":\"{what}\"}}")
}
/// The reply to the request with this id.
fn replied(id: &Value, r: Result<String, String>) -> String {
    match r {
        Ok(v) => format!("{{\"id\":{id},\"result\":{v},\"ok\":true}}"),
        Err(e) => format!("{{\"id\":{id},\"ok\":false,\"error\":{}}}", quoted(&e)),
    }
}

/// Where a server keeps the diaries of its games. Nobody else can read them, and no other server
/// can use them for as long as this one runs.
struct Diaries {
    dir: PathBuf,
    /// What says so. It was last written to when the server was last known to run.
    held: std::fs::File,
    /// How long there was no server.
    down: Duration,
    /// What became of the last games could not be written down.
    owed: AtomicBool,
    /// Those that could not be read, and are left to the next server.
    unread: Mutex<Vec<PathBuf>>,
    /// Those that could not be taken away yet, and where they are to go.
    done: Mutex<Vec<(PathBuf, &'static str)>>,
}
impl Diaries {
    fn hold(dir: &std::path::Path) -> Result<Diaries, String> {
        let e = |e: std::io::Error| format!("{}: {e}", dir.display());
        diary::enclose(dir).map_err(e)?;
        let held = diary::open(&dir.join("lock")).map_err(e)?;
        match held.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => return Err(format!("another engine of this name is using {}", dir.display())),
            Err(std::fs::TryLockError::Error(x)) => return Err(e(x)),
        }
        // Its date stays as it is until the games know how long there was no server. If there was none before,
        // it is from now.
        let last = held.metadata().and_then(|m| m.modified()).map_err(e)?;
        Ok(Diaries { dir: dir.into(), held, down: last.elapsed().unwrap_or_default(), owed: Default::default(), unread: Default::default(), done: Default::default() })
    }
    /// Where that of a game is.
    fn of(&self, game: &str) -> PathBuf {
        self.dir.join(format!("{game}.jsonl"))
    }
    /// The files there are.
    fn all(&self) -> Result<Vec<PathBuf>, String> {
        let mut all = disk::all(&self.dir).map_err(|e| format!("{}: {e}", self.dir.display()))?;
        all.retain(|p| p.extension().is_some_and(|x| x == "jsonl"));
        Ok(all)
    }
    /// Whether the last server had been told to take no new tables.
    fn is_closing(&self) -> Result<bool, String> {
        self.closing(|path| disk::patiently(|| path.try_exists()))
    }
    fn close(&self, on: bool) -> Result<(), String> {
        self.closing(|path| if on { diary::create(path).map(drop) } else { std::fs::remove_file(path).or_else(unless_missing) })
    }
    /// Does this with the file that is there for as long as the engine takes no new tables.
    fn closing<T>(&self, f: impl FnOnce(&std::path::Path) -> std::io::Result<T>) -> Result<T, String> {
        let path = self.dir.join("closing");
        f(&path).map_err(|e| format!("{}: {e}", path.display()))
    }
    /// The server runs. If there is one that it could not read, the date stays as it is, as in
    /// `Server::beat`.
    fn beat(&self) {
        if lock(&self.unread).is_empty() {
            let _ = self.held.set_modified(std::time::SystemTime::now());
        }
    }
    /// Writes down what became of the games that are gone, each on a line.
    fn note(&self, fates: &VecDeque<(String, String)>) {
        let (path, new) = (self.dir.join("fates"), self.dir.join("fates.new"));
        let all: String = fates.iter().map(|(game, fate)| format!("{game} {fate}\n")).collect();
        // What was there stays if this cannot be written to its end.
        let r = diary::create(&new).and_then(|mut f| f.write_all(all.as_bytes())).and_then(|_| std::fs::rename(&new, &path));
        // Said once, and not for every game from here on.
        let owed = self.owed.swap(r.is_err(), Ordering::Relaxed);
        match (r, owed) {
            (Err(e), false) => eprintln!("[engine] {}: {e}. If the engine stops now, the next one does not know what became of the last games", path.display()),
            (Ok(()), true) => eprintln!("[engine] {}: written down again, with what was missing", path.display()),
            _ => {}
        }
    }
    fn catch_up(&self, fates: &VecDeque<(String, String)>) {
        if self.owed.load(Ordering::Relaxed) {
            self.note(fates);
        }
    }
    fn fates(&self) -> Result<VecDeque<(String, String)>, String> {
        let path = self.dir.join("fates");
        let all = disk::read(&path).map_err(|e| format!("{}: {e}", path.display()))?.unwrap_or_default();
        Ok(all.lines().filter_map(|l| l.split_once(' ')).map(|(g, f)| (g.into(), f.into())).collect())
    }
}

/// Says that a game is not here any more, or a table whose match had not started.
pub fn removed(id: &str) -> String {
    format!("{{\"event\":\"removed\",\"method\":\"{TABLE_REMOVED}\",\"objectId\":\"{id}\"}}")
}

/// Moves a diary out of the way, into a directory of this name beside it, or removes it if there is no
/// name. There is none if nothing could be written all the while.
fn aside(diary: &std::path::Path, to: &str) -> std::io::Result<()> {
    if to.is_empty() {
        return std::fs::remove_file(diary).or_else(unless_missing);
    }
    let dir = diary.with_file_name(to);
    diary::enclose(&dir)?;
    std::fs::rename(diary, dir.join(diary.file_name().unwrap_or_default())).or_else(unless_missing)
}
fn unless_missing(e: std::io::Error) -> std::io::Result<()> {
    if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }
}

/// The view inside a question that was sent.
fn view_in(line: &str) -> Option<Arc<str>> {
    let v: Value = serde_json::from_str(line).ok()?;
    v.get("data")?.get("gameView").filter(|v| !v.is_null()).map(|v| v.to_string().into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto;
    use std::io::{BufRead, Write};

    #[test]
    fn what_was_shown_is_kept_through_a_sleep() {
        let mut k = Kept::default();
        k.shown.insert("a".into(), Shown { view: Some("{\"é\":1}".into()), ..Default::default() });
        k.shown.insert("b".into(), Shown { prompt: Some("".into()), answered: true, ..Default::default() });
        k.shown.insert("c".into(), Shown::default());
        k.log = ["one", "", "three"].map(Arc::from).into();
        let show = |k: &Kept| (k.shown.iter().map(|(u, s)| (u.clone(), (s.view.clone(), s.prompt.clone(), s.answered))).collect::<std::collections::BTreeMap<_, _>>(), k.log.clone());
        let was = show(&k);
        k.close();
        assert!(k.shown.is_empty() && k.log.is_empty() && k.small.is_some());
        k.close();
        assert_eq!(show(k.open()), was);
        let mut none = Kept::default();
        none.close();
        assert!(none.open().shown.is_empty());
    }

    #[test]
    fn work_is_measured_while_it_goes_on() {
        let w = Arc::new(Work::new(2));
        w.queued.store(2, Ordering::Relaxed);
        w.look();
        let (it, asked) = (w.clone(), w.now());
        let long = std::thread::spawn(move || it.does(0, asked, Box::new(|| std::thread::sleep(Duration::from_millis(300)))));
        std::thread::sleep(Duration::from_millis(150));
        w.look();
        let (load, ..) = w.lately();
        assert!((0.25..=0.5).contains(&load), "one of two threads is busy, and the load is {load}");
        long.join().unwrap();
        // One that goes down is counted too, and the thread goes on.
        w.does(1, asked, Box::new(|| panic!("as it should")));
        w.look();
        let (load, waited, _) = w.lately();
        assert!((0.3..=0.5).contains(&load) && waited >= 250.0 && w.queued.load(Ordering::Relaxed) == 0, "{load} {waited}");
        let _files = lock(&FILES);
        assert!(memory().is_none_or(|m| m > 1 << 20));
    }

    #[test]
    fn with_a_seed_each_table_is_dealt_by_the_next() {
        let seeds = |seed| {
            let s = Server::new(Program::new(&[]), Config { threads: 1, seed, ..Default::default() }).unwrap();
            let dealt = |t: &Table| s.start_of(t, vec![]).seed;
            let new = [(); 2].map(|_| dealt(&s.table_for(Rules::commander(2), vec![], Keys { open: false, seats: vec![], watch: String::new(), token: String::new() }, s.deals()).0));
            lock(&s.users).insert("ann".into());
            let old = s.create(&json!({"user": "ann", "name": "x", "gameType": Rules::commander(2).game, "deckType": game::FREEFORM, "seats": ["human", "human"]})).unwrap();
            let old = dealt(&lock(&s.tables)[old["tableId"].as_str().unwrap()]);
            [new[0], new[1], old]
        };
        assert_eq!(seeds(Some(5)), [5, 6, 7]);
        let any = seeds(None);
        assert!(any[0] != any[1] && any[1] != any[2]);
    }

    #[test]
    fn a_connection_gets_its_seeds_in_the_order_in_which_it_asks() {
        let s = Server::new(Program::new(&[]), Config { threads: 1, seed: Some(5), ..Default::default() }).unwrap();
        let on = TcpListener::bind("127.0.0.1:0").unwrap();
        let (at, it) = (on.local_addr().unwrap().to_string(), s.clone());
        std::thread::spawn(move || it.listen(on));
        // Nothing is dealt meanwhile, so whatever is counted by then was counted as the requests were read.
        let (go, wait) = channel::<()>();
        s.later(Box::new(move || assert!(wait.recv().is_err())));
        let mut c = crate::client::Caller::with(&at, "").unwrap();
        for _ in 0..2 {
            c.tell(proto::Start::default()).unwrap();
        }
        assert!(c.ask(proto::Stop { game: "none".into(), ..Default::default() }).is_err());
        assert_eq!(s.deals(), 7);
        drop(go);
    }

    #[test]
    fn whoever_follows_a_game_that_was_given_up_hears_of_it() {
        let s = Server::new(Program::new(&[]), Config { threads: 1, ..Default::default() }).unwrap();
        let on = TcpListener::bind("127.0.0.1:0").unwrap();
        let (at, it) = (on.local_addr().unwrap().to_string(), s.clone());
        std::thread::spawn(move || it.listen(on));
        let keys = Keys { open: false, seats: vec!["ann's".into(), "bob's".into()], watch: "watch".into(), token: String::new() };
        let place = Place { table: ids::new(""), game: ids::new(""), chat: String::new(), owner: String::new(), watchable: false, keys: Some(keys) };
        let id = place.game.clone();
        let t = Arc::new(Table::new(place, Rules::commander(2), 2, 0, String::new()));
        lock(&t.desk).begin(&[1, 2], &["ann".into(), "bob".into()], 0);
        lock(&t.desk).tell(proto::event::Kind::KIND_LOG, "the last line", None);
        lock(&s.games).insert(id.clone(), t.clone());
        // Something is still being done at the table, and there is no game at it any more.
        let (go, wait) = channel::<()>();
        s.at(&t, move |_| wait.recv().unwrap());
        lock(&t.desk).gone("broken");
        assert!(s.at_work(&t));
        let mut c = crate::client::Caller::with(&at, "").unwrap();
        c.ask(proto::Follow { r#as: 1, game: id.clone(), key: "ann's".into(), ..Default::default() }).unwrap();
        go.send(()).unwrap();
        let told = |c: &mut crate::client::Caller| {
            let Some(proto::packet::What::Update(u)) = c.packet(Instant::now() + Duration::from_secs(10)).unwrap() else { panic!("nothing is said") };
            (u.game, u.over.text.clone(), u.events.iter().flat_map(|e| &e.words).map(|w| w.text.clone()).collect::<String>())
        };
        let last = |game: u32| (game, "broken".to_string(), "the last line".to_string());
        assert_eq!(told(&mut c), last(1));
        // The same for whoever comes when nothing is being done there any more, and for who comes back.
        while s.at_work(&t) {
            std::thread::yield_now();
        }
        for (r#as, key) in [(2, "bob's"), (3, "ann's")] {
            c.ask(proto::Follow { r#as, game: id.clone(), key: key.into(), ..Default::default() }).unwrap();
            assert_eq!(told(&mut c), last(r#as));
        }
        // There is nothing to be told of a game that never began.
        let never = Arc::new(Table::new(Place { game: ids::new(""), table: ids::new(""), chat: String::new(), owner: String::new(), watchable: false, keys: t.keys.clone() }, Rules::commander(2), 2, 0, String::new()));
        let id = "never".to_string();
        lock(&s.games).insert(id.clone(), never);
        assert!(c.ask(proto::Follow { r#as: 4, game: id, key: "ann's".into(), ..Default::default() }).is_err());
    }

    /// Held by a test that has a server say how it is, or that holds diaries itself. The former may start a
    /// program, which has all the files of this process for a moment, and with them their locks.
    static FILES: Mutex<()> = Mutex::new(());

    #[test]
    fn everybody_may_do_what_they_have_the_key_for() {
        use crate::client::Caller;
        use proto::Code;
        let _files = lock(&FILES);
        let serve = |players: bool| {
            let s = Server::new(Program::new(&[]), Config { threads: 1, key: Some("host's".into()), players, ..Default::default() }).unwrap();
            let on = TcpListener::bind("127.0.0.1:0").unwrap();
            let (at, it) = (on.local_addr().unwrap().to_string(), s.clone());
            std::thread::spawn(move || it.listen(on));
            (s, at)
        };
        // Without its key nobody comes in, unless players may.
        let (_alone, at) = serve(false);
        assert!(Caller::with(&at, "").is_err() && Caller::with(&at, "ann's").is_err() && Caller::with(&at, "host's").is_ok());
        let (s, at) = serve(true);
        assert!(Caller::with(&at, "ann's").is_err());
        let [mut host, mut player] = ["host's", ""].map(|key| Caller::with(&at, key).unwrap());
        assert!(host.welcome.host && !player.welcome.host);

        let little = live::tests::Little::new("keys");
        let keys = Keys { open: false, seats: vec!["ann's".into(), "bob's".into()], watch: "watch".into(), token: String::new() };
        let place = Place { table: ids::new(""), game: ids::new(""), chat: String::new(), owner: String::new(), watchable: false, keys: Some(keys) };
        let id = place.game.clone();
        let t = Arc::new(Table::new(place, Rules::commander(2), 2, 0, String::new()));
        let mut l = Live::at_desk(little.game(), &[Some("ann".into()), Some("bob".into())], t.desk.clone());
        l.start();
        s.begun(&t, &mut l);
        *lock(&t.live) = Some(l);
        lock(&s.games).insert(id.clone(), t.clone());

        /// Why this is refused, if it is.
        fn no(c: &mut Caller, what: impl Into<proto::request::What>) -> Option<Code> {
            let r = c.reply(what, Duration::from_secs(20)).unwrap();
            r.error.is_set().then(|| r.error.code.as_known().unwrap())
        }
        // What a host may do. None of this comes to anything, but for other reasons.
        assert_eq!((no(&mut host, proto::GetStatus::default()), no(&mut player, proto::GetStatus::default())), (None, Some(Code::CODE_NOT_ALLOWED)));
        let check = || proto::Check { deck_type: "none".into(), ..Default::default() };
        assert_eq!((no(&mut host, check()), no(&mut player, check())), (Some(Code::CODE_BAD_REQUEST), Some(Code::CODE_NOT_ALLOWED)));
        assert_eq!((no(&mut host, proto::Start::default()), no(&mut player, proto::Start::default())), (Some(Code::CODE_BAD_REQUEST), Some(Code::CODE_NOT_ALLOWED)));
        let stop = |game: &str| proto::Stop { game: game.into(), ..Default::default() };
        assert_eq!((no(&mut host, stop("none")), no(&mut player, stop(&id))), (Some(Code::CODE_NO_GAME), Some(Code::CODE_NOT_ALLOWED)));

        // Who follows a game from where: a host names a seat, and anybody else has its key.
        let follow = |r#as: u32, seat: Option<u32>, key: &str| proto::Follow { r#as, game: id.clone(), seat, key: key.into(), ..Default::default() };
        for (seat, key, may) in [(None, "", false), (None, "eve's", false), (Some(1), "", false), (Some(0), "", false), (Some(1), "bob's", true), (None, "watch", true), (None, "ann's", true)] {
            assert_eq!(no(&mut player, follow(1, seat, key)), if may { None } else { Some(Code::CODE_NOT_ALLOWED) }, "{seat:?} {key}");
        }
        for (r#as, seat, why) in [(1, 1, None), (2, 0, None), (2, 3, Some(Code::CODE_BAD_REQUEST))] {
            assert_eq!(no(&mut host, follow(r#as, Some(seat), "")), why);
        }
        // Ann's key is for playing, and the one for watching is not.
        assert_eq!(no(&mut player, follow(2, None, "watch")), None);
        for (game, why) in [(1, None), (2, Some(Code::CODE_NOT_ALLOWED)), (3, Some(Code::CODE_NO_GAME))] {
            assert_eq!(no(&mut player, proto::Attend { game, ..Default::default() }), why);
            assert_eq!(no(&mut player, proto::Settings { game, ..Default::default() }), why);
        }
        // This is no answer to what she is asked now, but she may give one, and may give up.
        for (game, answer, concede) in [(2, Some(Code::CODE_NOT_ALLOWED), Some(Code::CODE_NOT_ALLOWED)), (1, Some(Code::CODE_TOO_LATE), None)] {
            assert_eq!((no(&mut player, proto::Answer { game, ..Default::default() }), no(&mut player, proto::Concede { game, ..Default::default() })), (answer, concede));
        }
        // A player follows so many games and no more, and may still follow one of those anew.
        for (r#as, player_may) in (3..=door::FOLLOWS as u32).map(|n| (n, true)).chain([(door::FOLLOWS as u32 + 1, false), (1, true)]) {
            assert_eq!(no(&mut player, follow(r#as, None, "watch")), if player_may { None } else { Some(Code::CODE_FULL) }, "{as}", as = r#as);
            assert_eq!(no(&mut host, follow(r#as, Some(0), "")), None);
        }
        // The host stops it, which is news to whoever follows it.
        assert_eq!(no(&mut host, stop(&id)), None);
        let over = loop {
            match player.packet(Instant::now() + Duration::from_secs(20)).unwrap().expect("nobody says that it is over") {
                proto::packet::What::Update(u) if u.over.is_set() => break u.over.text.clone(),
                _ => {}
            }
        };
        assert_eq!(over, STOPPED);
    }

    /// A server without cards, with a table where ann and bob play, by the old protocol.
    fn seated() -> (Arc<Server>, Arc<Table>, String) {
        seated_with(Program::new(&[]))
    }
    fn seated_with(cards: Arc<Program>) -> (Arc<Server>, Arc<Table>, String) {
        let s = Server::new(cards, Config { threads: 1, ..Default::default() }).unwrap();
        let (t, game) = seated_at(&s, None);
        (s, t, game)
    }
    fn seated_at(s: &Server, keys: Option<Keys>) -> (Arc<Table>, String) {
        let new = || ids::new(&s.config.name);
        let place = Place { table: new(), game: new(), chat: String::new(), owner: "ann".into(), watchable: true, keys };
        let game = place.game.clone();
        let mut t = Table::new(place, Rules::commander(2), 2, 0, String::new());
        t.seats = Mutex::new(["ann", "bob"].map(|u| (u.into(), Deck::default(), None)).into());
        t.started = AtomicBool::new(true);
        let t = Arc::new(t);
        *lock(&t.game) = Some(game.clone());
        lock(&s.tables).insert(t.id.clone(), t.clone());
        lock(&s.games).insert(game.clone(), t.clone());
        lock(&s.users).extend(["ann", "bob", "eve"].map(String::from));
        (t, game)
    }

    /// Another connection, and what it is sent.
    fn overheard(s: &Server) -> Arc<Mutex<Vec<Value>>> {
        let said: Arc<Mutex<Vec<Value>>> = Default::default();
        let out = said.clone();
        lock(&s.peers).push((s.peer(), Arc::new(move |b: Arc<[u8]>| lock(&out).push(serde_json::from_slice(&b).unwrap()))));
        said
    }
    /// What a user is shown of a game.
    fn seen(t: &Table, user: &str) -> Value {
        serde_json::from_str(&shown(t.kept().open(), user, false)).unwrap()
    }
    /// What a router is told of a game.
    fn fate_for(s: &Arc<Server>, user: &str, game: &str) -> String {
        fate_by(s, 0, user, game, false)
    }
    /// The same by a connection of this number, and whether that user has heard of the end.
    fn fate_by(s: &Arc<Server>, peer: u64, user: &str, game: &str, over: bool) -> String {
        let (said, done) = channel();
        s.fate(peer, &json!({"user": user, "gameId": game, "over": over}), Box::new(move |r| said.send(r).unwrap()));
        let said: Value = serde_json::from_str(&done.recv().unwrap().unwrap()).unwrap();
        said["fate"].as_str().unwrap().into()
    }
    /// What somebody is told who comes to watch a game, or goes, and whether a move could be shown at
    /// that moment.
    fn looks_on(s: &Arc<Server>, op: &str, user: &str, t: &Arc<Table>) -> (Value, bool) {
        let ((said, done), it) = (channel(), t.clone());
        let reply = move |r: Result<String, String>| said.send((r.unwrap(), it.kept.try_lock().is_ok())).unwrap();
        s.handle(0, json!({"op": op, "user": user, "gameId": *lock(&t.game)}), Box::new(reply));
        let (r, open) = done.recv().unwrap();
        (serde_json::from_str(&r).unwrap(), open)
    }
    /// Waits until what is in line at a table is done.
    fn settled(s: &Arc<Server>, t: &Arc<Table>) {
        let (go, on) = channel();
        s.at(t, move |_| go.send(()).unwrap());
        on.recv().unwrap();
    }

    #[test]
    fn an_answer_that_comes_too_late_leaves_the_end_of_the_game_to_be_shown() {
        let (s, t, game) = seated();
        for (method, stays) in [("GAME_ASK", false), ("GAME_OVER", true)] {
            s.callback(&t, "ann", method, "{}");
            s.send(0, &json!({"user": "ann", "gameId": game, "kind": "boolean", "value": true})).unwrap();
            assert_eq!(seen(&t, "ann")["prompt"]["method"] == method, stays);
        }
    }

    #[test]
    fn a_question_without_a_view_leaves_the_last_one() {
        let (s, t, game) = seated();
        let (said, seen) = (overheard(&s), || seen(&t, "ann"));
        // There has been none yet.
        s.callback(&t, "ann", "GAME_ASK", r#"{"gameView":null,"message":"a"}"#);
        assert!(seen()["view"].is_null() && seen()["prompt"]["data"]["message"] == "a");
        let answered = || {
            s.send(0, &json!({"user": "ann", "gameId": game, "kind": "boolean", "value": true})).unwrap();
            lock(&said).clear();
            t.told.store(0, Ordering::SeqCst);
            s.show_again(&t);
            lock(&said).iter().map(|e| (e["method"].as_str().unwrap().to_string(), e["data"]["turn"].as_i64())).collect::<Vec<_>>()
        };
        assert_eq!(answered(), []);
        for (method, data, turn) in [
            ("GAME_UPDATE", r#"{"turn":1}"#, 1), ("GAME_ASK", r#"{"gameView":null,"message":"b"}"#, 1),
            ("GAME_ASK", r#"{"message":"c","gameView":{"turn":2}}"#, 2), ("GAME_CHOOSE_ABILITY", r#"{"choices":{},"gameView":null}"#, 2),
        ] {
            s.callback(&t, "ann", method, data);
            assert_eq!(seen()["view"]["turn"], turn, "{method} {data}");
        }
        // And it is what they see again once they have answered.
        assert_eq!(answered(), [("GAME_UPDATE".to_string(), Some(2))]);
    }

    #[test]
    fn whoever_stops_watching_is_not_shown_the_game_again() {
        let (s, t, _) = seated();
        let said = overheard(&s);
        ["ann", "bob", "eve", "max"].iter().for_each(|u| s.callback(&t, u, "GAME_UPDATE", "{}"));
        let again = || {
            settled(&s, &t);
            lock(&said).clear();
            t.told.store(0, Ordering::SeqCst);
            s.show_again(&t);
            let mut to: Vec<String> = lock(&said).iter().map(|e| e["user"].as_str().unwrap().into()).collect();
            to.sort();
            to
        };
        assert_eq!(again(), ["ann", "bob", "eve", "max"]);
        // Ann and Bob play, and are shown the game for as long as there is one, though Bob gives it up.
        for (u, said) in [("ann", json!({"done": true})), ("eve", json!({"done": true, "left": true}))] {
            assert_eq!(looks_on(&s, "stopWatching", u, &t).0, said);
        }
        s.leave("bob".into(), t.clone(), false, Box::new(|r| assert!(r.is_ok())));
        assert_eq!(again(), ["ann", "bob", "max"]);
    }

    #[test]
    fn whoever_comes_or_goes_does_so_though_the_game_is_taken_back() {
        let (s, t, game) = seated();
        let dir = std::env::temp_dir().join(format!("diaries-back-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let start = Start { rules: Rules::commander(2), seats: vec![], seed: 1, secret: 1, room: 5, think: 0, at: 7 };
        *lock(&t.diary) = Some(Diary::begin(dir.join("g.jsonl"), &t.place(&game), &start));
        // The first move takes long, and brings the game down in the end.
        let ((go, wait), (go_on, back)) = (channel::<()>(), channel());
        let (it, me) = (t.clone(), s.clone());
        s.at(&t, move |_| {
            wait.recv().unwrap();
            let moves = || lock(&it.inbox).jobs.iter().filter(|j| j.noted).count();
            let before = moves();
            let size = me.take_back(&it, Some(0)).unwrap();
            go_on.send((size, before, moves())).unwrap();
        });
        let answers = |u: &str| s.send(0, &json!({"user": u, "gameId": game, "kind": "boolean", "value": true})).unwrap();
        ["bob", "bob"].iter().for_each(|u| drop(answers(u)));
        looks_on(&s, "watch", "eve", &t);
        let (said, done) = channel();
        s.leave("ann".into(), t.clone(), false, Box::new(move |r| said.send(r).unwrap()));
        assert!(done.recv().unwrap().is_ok());
        go.send(()).unwrap();
        // What the game is made again from has all who came and went. Bob's second answer was to a question
        // that may not be open any more.
        let of = |m: &Move| match m { Move::Watch => "watch", Move::Leave => "leave", Move::Act(what, _) => what.str(), _ => "something else" };
        let made = |size: u64| lock(&t.diary).as_ref().unwrap().past(size).unwrap().moves.iter().map(|x| format!("{} {}", x.user, of(&x.m))).collect::<Vec<_>>();
        let (size, before, after) = back.recv().unwrap();
        assert_eq!(made(size), ["eve watch", "ann leave", "ann CONCEDE"]);
        // And nobody does so once more after that.
        assert_eq!((before, after), (5, 0));
        settled(&s, &t);
        assert!(lock(&t.gone).iter().eq(["ann"]));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_router_that_asks_about_a_game_is_shown_it_if_its_connection_is_newer() {
        let (s, t, game) = seated();
        let first = overheard(&s);
        s.callback(&t, "ann", "GAME_ASK", "{\"message\":\"a\"}");
        t.told.store(s.newest(), Ordering::SeqCst);
        lock(&first).clear();
        let next = overheard(&s);
        let heard = |x: &Mutex<Vec<Value>>| std::mem::take(&mut *lock(x)).iter().map(|e| (e["user"].clone(), e["method"].clone(), e["data"]["message"].clone())).collect::<Vec<_>>();
        let asks = |peer: u64, over: bool| (fate_by(&s, peer, "ann", &game, over), heard(&first), heard(&next));
        let of = |method: &str, text: &str| (json!("ann"), json!(method), json!(text));
        // The one that was there has the question already, and so has the other after that.
        for (peer, shown) in [(1, vec![]), (2, vec![of("GAME_ASK", "a")]), (2, vec![])] {
            assert_eq!(asks(peer, false), (fate::ON.into(), vec![], shown), "{peer}");
        }
        // Whoever has heard that it is over is shown it if it is not, and only then.
        t.told.store(1, Ordering::SeqCst);
        assert_eq!(asks(2, true), (fate::ON.into(), vec![], vec![of("GAME_ASK", "a")]));
        s.callback(&t, "ann", "GAME_OVER", "{\"message\":\"b\"}");
        t.told.store(1, Ordering::SeqCst);
        (heard(&first), heard(&next));
        assert_eq!(asks(2, true), (fate::OVER.into(), vec![], vec![]));
        assert_eq!(asks(2, false), (fate::OVER.into(), vec![], vec![of("GAME_OVER", "b")]));
    }

    #[test]
    fn a_router_hears_whether_a_game_is_over_or_gone() {
        let (s, t, game) = seated();
        let said = overheard(&s);
        s.callback(&t, "ann", "GAME_UPDATE", "{\"turn\":3}");
        for over in [false, true] {
            if over {
                s.callback(&t, "ann", "GAME_OVER", "{\"gameView\":{\"turn\":3}}");
            }
            let (say, done) = channel();
            s.snapshot(0, &json!({"user": "ann", "gameId": game}), Box::new(move |r| say.send(replied(&json!(1), r)).unwrap()));
            let whole = done.recv().unwrap();
            assert!(crate::router::is_over(whole.as_bytes()) == over && whole.contains("\"view\":{\"turn\":3}"), "{whole}");
            assert_eq!(looks_on(&s, "watch", "eve", &t).0, json!({"done": true, "over": over}));
            assert_eq!(fate_for(&s, "ann", &game), if over { fate::OVER } else { fate::ON });
        }
        // It asks about a table in the same way.
        let waits = Arc::new(Table::new(Place { game: String::new(), table: ids::new(""), chat: String::new(), owner: "ann".into(), watchable: true, keys: None }, Rules::commander(2), 2, 0, String::new()));
        lock(&s.tables).insert(waits.id.clone(), waits.clone());
        assert_eq!(fate_for(&s, "ann", &waits.id), fate::ON);
        lock(&said).clear();
        [(); 2].iter().for_each(|()| s.drop_table(&waits));
        assert_eq!(std::mem::take(&mut *lock(&said)), [serde_json::from_str::<Value>(&removed(&waits.id)).unwrap()]);
        assert_eq!(fate_for(&s, "ann", &waits.id), fate::LOST);
        s.close(&t);
        s.drop_table(&t);
        assert_eq!(*lock(&said), [serde_json::from_str::<Value>(&removed(&game)).unwrap()]);
        // It had ended before that, which one of its players may have missed.
        assert_eq!(fate_for(&s, "ann", &game), fate::DROPPED);
        // This engine cannot speak for another one, nor to somebody it does not know.
        for (user, id) in [("ann", ids::new("west")), ("zoe", game)] {
            s.fate(0, &json!({"user": user, "gameId": id}), Box::new(|r| assert!(r.is_err())));
        }
    }

    #[test]
    fn a_router_hands_what_is_asked_to_the_engine_that_has_the_game() {
        use crate::{client::Caller, wire::Wire};
        let listening = || {
            let on = TcpListener::bind("127.0.0.1:0").unwrap();
            let at = on.local_addr().unwrap().to_string();
            (on, at)
        };
        // The router asks for the key itself, whether its engines do or not. Where they do, players may come.
        for its in [Some("the key"), None] {
            let engine = |name: &str| {
                let s = Server::new(Program::new(&[]), Config { threads: 1, name: name.into(), key: its.map(String::from), players: its.is_some(), ..Default::default() }).unwrap();
                let ((on, at), it) = (listening(), s.clone());
                std::thread::spawn(move || it.listen(on));
                (s, at)
            };
            let ((east, one), (west, two), (on, at)) = (engine("east"), engine("west"), listening());
            // It hears of them once, and asks them nothing by itself.
            let r = Arc::new(crate::router::Router::of(vec![one, two], Some("the key".into()), Duration::from_secs(60)));
            ["east", "west"].iter().enumerate().for_each(|(i, name)| r.heard(i, json!({"name": name})).unwrap());
            std::thread::spawn(move || r.listen(on));

            // By the old protocol.
            for key in [None, Some("no")] {
                assert!(Wire::with(&at, key, false).is_err());
            }
            let mut ann = Wire::with(&at, Some("the key"), false).unwrap();
            let status = ann.ask(json!({"op": "status"})).unwrap();
            assert_eq!((&status["router"], &status["up"], &status["games"]), (&json!(true), &json!(2), &json!(0)));
            ann.ask(json!({"op": "login", "user": "ann"})).unwrap();
            for (s, turn) in [(&east, 3), (&west, 4)] {
                let (t, game) = seated_at(s, None);
                s.callback(&t, "ann", "GAME_UPDATE", &format!("{{\"turn\":{turn}}}"));
                assert_eq!(ann.ask(json!({"op": "snapshot", "user": "ann", "gameId": game})).unwrap()["view"], json!({"turn": turn}));
            }
            for (name, why) in [("west", "no game"), ("north", "is on engine north, which is not one of these")] {
                let id = ids::new(name);
                let said = ann.ask(json!({"op": "snapshot", "user": "ann", "gameId": id})).unwrap_err();
                assert!(said.contains(&id) && said.contains(why), "{said}");
            }

            // By the new one.
            assert!(Caller::with(&at, "no").is_err());
            let player = Caller::with(&at, "");
            assert_eq!(player.is_ok(), its.is_some());
            if let Ok(mut c) = player {
                assert!(!c.welcome.host && c.ask(proto::GetStatus::default()).is_err());
                assert!(c.ask(proto::Start::default()).is_err_and(|e| e == door::HOSTS));
            }
            let mut host = Caller::with(&at, "the key").unwrap();
            assert!(host.welcome.host && host.welcome.engine.is_empty());
            let keys = || Some(Keys { open: false, seats: vec!["ann's".into(), "bob's".into()], watch: "watch".into(), token: String::new() });
            let games = [&east, &west].map(|s| seated_at(s, keys()).1);
            let there = || [&east, &west].iter().zip(&games).map(|(s, g)| lock(&s.games).contains_key(g)).collect::<Vec<_>>();
            assert_eq!(there(), [true, true]);
            host.ask(proto::Stop { game: games[1].clone(), ..Default::default() }).unwrap();
            assert_eq!(there(), [true, false]);
            let none = ids::new("east");
            assert_eq!(host.ask(proto::Stop { game: none.clone(), ..Default::default() }), Err(format!("no game {none}")));
            host.ask(proto::Stop { game: games[0].clone(), ..Default::default() }).unwrap();
            assert_eq!(there(), [false, false]);

            // Neither has anything to do, so the first is asked. It is draining, which the router does not know
            // yet, and the other says what is wrong with this request.
            let mut start = || host.ask(proto::Start { token: "one".into(), ..Default::default() }).unwrap_err();
            east.drain(true).unwrap();
            assert!(start().contains("is for 2 to 2 players"));
            west.drain(true).unwrap();
            assert_eq!(start(), "no engine takes new tables now");
        }
    }

    #[test]
    fn nobody_hears_that_a_game_is_on_after_they_heard_how_it_ended() {
        let (s, t, _) = seated();
        // Nothing else is sent while they are answered.
        assert_eq!(looks_on(&s, "watch", "eve", &t), (json!({"done": true, "over": false}), false));
    }

    #[test]
    fn whoever_comes_to_watch_as_a_game_is_given_up_is_told_once() {
        let (s, t, game) = seated();
        let said = overheard(&s);
        // They are known to watch, and their move is not written down yet.
        let diary = lock(&t.diary);
        let (me, it) = (s.clone(), t.clone());
        let comes = std::thread::spawn(move || looks_on(&me, "watch", "eve", &it));
        while !lock(&t.watching).contains("eve") {
            std::thread::yield_now();
        }
        let ((me, it), (tell, told)) = ((s.clone(), t.clone()), channel());
        let stops = std::thread::spawn(move || (me.stopped(&it, "a fault"), tell.send(()).unwrap()));
        // Long enough to tell everybody, if that did not wait.
        assert!(told.recv_timeout(Duration::from_millis(100)).is_err());
        drop(diary);
        assert_eq!(comes.join().unwrap().0["done"], true);
        stops.join().unwrap();
        let ends = lock(&said).iter().filter(|e| e["user"] == "eve" && e["method"] == "GAME_OVER" && e["objectId"] == game).count();
        assert_eq!(ends, 1);
    }

    #[test]
    fn whoever_comes_to_watch_a_game_that_was_given_up_is_told_why() {
        let (s, t, _) = seated();
        let said = overheard(&s);
        let told = || {
            settled(&s, &t);
            std::mem::take(&mut *lock(&said)).iter().map(|e| (e["user"].clone(), e["method"].clone(), e["data"]["message"].clone())).collect::<Vec<_>>()
        };
        looks_on(&s, "watch", "eve", &t);
        assert_eq!(told(), []);
        s.stopped(&t, "a fault");
        let mut all = told();
        all.sort_by_key(|x| x.0.to_string());
        let how = |u: &str| (json!(u), json!("GAME_OVER"), json!("a fault"));
        assert_eq!(all, ["ann", "bob", "eve"].map(how));
        lock(&s.users).insert("max".into());
        assert_eq!(looks_on(&s, "watch", "max", &t).0, json!({"done": true, "over": true}));
        assert_eq!(told(), [how("max")]);
        // Whoever goes is not.
        looks_on(&s, "stopWatching", "max", &t);
        assert_eq!(told(), []);
        // Nor does anybody hear more of the game itself.
        s.callback(&t, "ann", "GAME_INIT", "{}");
        assert_eq!(told(), []);
    }

    #[test]
    fn whoever_has_waited_at_a_router_does_not_wait_as_long_again() {
        let (s, t, game) = seated();
        t.away.store(true, Ordering::SeqCst);
        // Most of five seconds, all of them, and what nobody means.
        for (waited, answered) in [(json!(4000), 0), (json!(5000), 1), (json!(u64::MAX), 1), (json!("x"), 0)] {
            let (say, said) = channel();
            // A router has asked before that, and waits here only.
            s.fate(0, &json!({"user": "ann", "gameId": game}), Box::new(|_| {}));
            s.snapshot(0, &json!({"user": "ann", "gameId": game, "waited": waited}), Box::new(move |r| say.send(r).unwrap()));
            s.put_off(&t);
            assert_eq!(said.try_iter().filter(|r| r.as_deref() == Ok(NOTHING)).count(), answered, "{waited}");
            assert_eq!(std::mem::take(&mut *lock(&t.waiting)).len(), 2 - answered);
        }
    }

    #[test]
    fn whoever_waits_for_a_game_hears_nothing_older_than_the_question() {
        let (s, t, game) = seated();
        // What is said, and whether a question could come up at the same moment.
        let said: Arc<Mutex<Vec<(String, bool)>>> = Default::default();
        // Ann waits for her game, and a router asks what has become of it. Both have waited long enough.
        let ask = || {
            let say = || -> Reply { let (out, t) = (said.clone(), t.clone()); Box::new(move |r| lock(&out).push((r.unwrap_or_else(|e| e), t.kept.try_lock().is_ok()))) };
            s.snapshot(0, &json!({"user": "ann", "gameId": game}), say());
            s.fate(0, &json!({"user": "ann", "gameId": game}), say());
            lock(&t.waiting).iter_mut().for_each(|w| w.since = Instant::now().checked_sub(PATIENCE).unwrap());
        };
        let heard = || std::mem::take(&mut *lock(&said));
        let on = of_fate(fate::ON);
        t.away.store(true, Ordering::SeqCst);
        ask();
        s.put_off(&t);
        assert_eq!(heard(), [(NOTHING.into(), false), (on.clone(), false)]);
        // Once the game is open it is too late for that, and they hear all there is.
        ask();
        t.away.store(false, Ordering::SeqCst);
        s.put_off(&t);
        assert!(heard().is_empty());
        s.arrived(&t);
        let all = shown(t.kept().open(), "ann", false);
        assert_eq!(heard(), [(all, false), (on, false)]);
        // And if there is none any more, what became of it.
        t.away.store(true, Ordering::SeqCst);
        ask();
        s.close(&t);
        assert_eq!(heard().into_iter().map(|x| x.0).collect::<Vec<_>>(), [GONE, &of_fate(fate::REMOVED)]);
    }

    #[test]
    fn what_became_of_a_game_is_known_to_the_next_server_too() {
        let dir = std::env::temp_dir().join(format!("fates-{}", std::process::id()));
        let config = Config { threads: 1, diary: Some(dir.clone()), idle: Duration::from_secs(3600), ..Default::default() };
        // The last one may take a moment to let go of the diaries.
        let start = || {
            let s = (0..1000).find_map(|_| Server::new(Program::new(&[]), config.clone()).inspect_err(|_| std::thread::sleep(Duration::from_millis(5))).ok()).unwrap();
            // A router tells it first who asks.
            lock(&s.users).extend(["ann", "eve"].map(String::from));
            s
        };
        let place = |watchable| Place { table: ids::new(""), game: ids::new(""), chat: String::new(), owner: "ann".into(), watchable, keys: None };
        let fates = |s: &Arc<Server>, of: &[&String]| of.iter().map(|g| fate_for(s, "ann", g)).collect::<Vec<_>>();
        let s = start();
        let sit = |watchable| {
            let place = place(watchable);
            let game = place.game.clone();
            let mut t = Table::new(place, Rules::commander(2), 1, 0, String::new());
            t.seats = Mutex::new(vec![("ann".into(), Deck::default(), None)]);
            (t.game, t.started) = (Mutex::new(Some(game.clone())), AtomicBool::new(true));
            let t = Arc::new(t);
            lock(&s.tables).insert(t.id.clone(), t.clone());
            lock(&s.games).insert(game.clone(), t.clone());
            (t, game)
        };
        // One is not for everyone, the owner of the next takes it away, and the only player of the last leaves.
        let ((_, on), (t, removed), (its, left)) = (sit(false), sit(true), sit(true));
        assert_eq!(["ann", "eve"].map(|u| fate_for(&s, u, &on)), [fate::ON, fate::CLOSED]);
        s.close(&t);
        s.leave("ann".into(), its.clone(), false, Box::new(|r| assert!(r.is_ok())));
        settled(&s, &its);
        assert_eq!(fates(&s, &[&removed, &left]), [fate::REMOVED, fate::DROPPED]);
        // Nobody sits at the games in these diaries, so they cannot be made again. The second one has not been
        // played for days, and the others had ended.
        let [lost, old, ended, stopped] = [(0, false), (48, false), (0, true), (0, true)].map(|(hours, over)| {
            let place = place(true);
            let path = dir.join("engine").join(format!("{}.jsonl", place.game));
            let mut d = Diary::begin(path.clone(), &place, &Start { rules: Rules::commander(2), seats: vec![], seed: 1, secret: 1, room: 5, think: 0, at: 7 });
            if over {
                d.over();
            }
            diary::touched(&path, std::time::SystemTime::now() - Duration::from_secs(hours * 3600));
            place.game
        });
        // The diary of this one could not be taken away, so it comes back.
        s.became(&stopped, fate::REMOVED);
        // One more goes while nothing can be written, which is made up for.
        let (more, new) = (ids::new(""), dir.join("engine/fates.new"));
        std::fs::create_dir(&new).unwrap();
        s.became(&more, fate::REMOVED);
        let written = || std::fs::read_to_string(dir.join("engine/fates")).unwrap().lines().map(|l| l.split_once(' ').unwrap().0.to_string()).collect::<Vec<_>>();
        // What was there still is.
        assert_eq!(written(), [&removed, &left, &stopped].map(String::from));
        std::fs::remove_dir(&new).unwrap();
        s.beat(&[]);
        assert_eq!(written(), [&removed, &left, &stopped, &more].map(String::from));
        // The next one cannot read this diary.
        let unread = ids::new("");
        std::fs::create_dir(dir.join(format!("engine/{unread}.jsonl"))).unwrap();
        drop(s);
        // It went down while it was writing.
        std::fs::write(&new, "").unwrap();
        let s = start();
        for _ in (0..1000).take_while(|_| !lock(&s.games).is_empty()) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(fates(&s, &[&removed, &left, &more, &old, &lost, &on]), [fate::REMOVED, fate::DROPPED, fate::REMOVED, fate::DROPPED, fate::LOST, fate::LOST]);
        assert_eq!(fates(&s, &[&ended, &stopped]), [fate::DROPPED, fate::DROPPED]);
        // And what has become of these since is written over what was left there.
        assert!([&old, &ended].iter().all(|g| written().contains(g)) && !new.exists(), "{:?}", written());
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(dir.join("engine/fates")).unwrap().permissions()) & 0o777, 0o600);
        // The one after that may, unless somebody ends the game.
        assert_eq!((fates(&s, &[&unread]), s.forget(&unread), fates(&s, &[&unread])), (vec![fate::ON.into()], true, vec![fate::REMOVED.into()]));
        // It does not remember them for ever.
        (0..FATES).for_each(|i| s.became(&format!("g{i}"), fate::REMOVED));
        assert_eq!(fates(&s, &[&removed, &"g0".to_string()]), [fate::LOST, fate::REMOVED]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_question_can_be_answered_once_it_is_shown_and_not_before() {
        let (s, t, game) = seated();
        let (say, peer) = (s.sender(&t), s.peer());
        let answer = |peer: u64| s.send(peer, &json!({"user": "ann", "gameId": game, "kind": "boolean", "value": true}));
        // Whoever answers the moment they have the question finds the game open, and only has to wait until
        // the others are sent what they see.
        let (it, heard) = (t.clone(), Arc::new(AtomicUsize::new(0)));
        let count = heard.clone();
        lock(&s.peers).push((peer, Arc::new(move |_| {
            assert!(!it.away() && it.told.load(Ordering::SeqCst) >= peer && it.kept.try_lock().is_err());
            count.fetch_add(1, Ordering::SeqCst);
        })));
        // They have seen the game before it was made again.
        t.told.store(peer, Ordering::SeqCst);
        t.away.store(true, Ordering::SeqCst);
        // What it says while it is made again is for nobody.
        say("ann", "GAME_UPDATE", "{}");
        let (tell, told) = channel();
        s.snapshot(peer, &json!({"user": "ann", "gameId": game}), Box::new(move |r| tell.send(r).unwrap()));
        s.reveal(&t, || {
            say("ann", "GAME_ASK", "{}");
            say("bob", "GAME_UPDATE", "{}");
            // Another one comes, and is sent all of it as well.
            overheard(&s);
            assert_eq!([peer, s.newest()].map(|p| answer(p).unwrap_err()), [COMING, COMING]);
        });
        assert_eq!(heard.load(Ordering::SeqCst), 2);
        // Ann has waited for it, and is answered as well.
        assert!(told.try_recv().unwrap().unwrap().contains("GAME_ASK"));
        assert!(answer(peer).is_ok() && answer(s.newest()).is_ok());
        // The next one has missed it.
        overheard(&s);
        assert_eq!(answer(s.newest()).unwrap_err(), UNSEEN);
        assert!(answer(s.newest()).is_ok());
    }

    #[test]
    fn a_game_is_shown_again_to_those_who_are_new_and_before_what_comes_next() {
        let (s, t, _) = seated();
        let first = overheard(&s);
        s.callback(&t, "ann", "GAME_ASK", r#"{"gameView":{"turn":1}}"#);
        s.callback(&t, "bob", "GAME_ASK", r#"{"gameView":{"turn":1}}"#);
        // Bob has answered, so it is only the table that he is shown.
        t.kept().open().shown.get_mut("bob").unwrap().answered = true;
        t.told.store(1, Ordering::SeqCst);
        lock(&first).clear();
        // Nothing can come up while anything is sent, or it might be sent first.
        let said: Arc<Mutex<Vec<String>>> = Default::default();
        let (out, at) = (said.clone(), t.clone());
        let held = move || assert!(at.kept.try_lock().is_err());
        let sending = held.clone();
        lock(&s.peers).push((s.peer(), Arc::new(move |b: Arc<[u8]>| {
            sending();
            let e: Value = serde_json::from_slice(&b).unwrap();
            lock(&out).push(format!("{} {}", e["user"].as_str().unwrap(), e["method"].as_str().unwrap()));
        })));
        s.show_again(&t);
        lock(&said).sort();
        assert_eq!(*lock(&said), ["ann GAME_ASK", "bob GAME_UPDATE"]);
        // The first has seen it all, and nobody has to see it twice.
        s.show_again(&t);
        assert_eq!((lock(&first).len(), lock(&said).len()), (0, 2));
        s.callback(&t, "bob", "GAME_ASK", r#"{"gameView":{"turn":2}}"#);
        assert_eq!((lock(&first).len(), lock(&said).len()), (1, 3));
        s.tell(&t, "bob", false, Box::new(move |r| {
            held();
            assert!(r.unwrap().contains(r#""view":{"turn":2}"#));
        }));
    }

    #[test]
    fn whoever_missed_the_start_of_a_match_is_told_of_it() {
        let little = live::tests::Little::new("missed");
        let (s, t, game) = seated();
        let (others, theirs) = (overheard(&s), overheard(&s));
        let peer = s.newest();
        // The first has seen the game already.
        t.told.store(peer - 1, Ordering::SeqCst);
        let ask = |user: &str| {
            let (say, done) = channel();
            let reply = Box::new(move |r: Result<String, String>| say.send(r.unwrap()).unwrap());
            // Its table may go while this waits for its turn.
            if s.is_removed(&t) {
                s.has_begun(peer, &t, user.into(), reply);
            } else {
                s.fate(peer, &json!({"user": user, "gameId": t.id}), reply);
            }
            let said: Value = serde_json::from_str(&done.recv().unwrap()).unwrap();
            settled(&s, &t);
            let shown: Vec<_> = std::mem::take(&mut *lock(&theirs)).into_iter().map(|e| (e["user"].clone(), e["method"].clone())).collect();
            (said, shown)
        };
        *lock(&t.live) = Some(Live::new(little.game(), &["ann", "bob"].map(|u| Some(u.into())), s.sender(&t)));
        ["ann", "bob", "eve"].iter().for_each(|u| s.callback(&t, u, "GAME_ASK", r#"{"gameView":{"turn":1}}"#));
        // Bob has answered, so it is only the table that he is shown.
        t.kept().open().shown.get_mut("bob").unwrap().answered = true;
        [&others, &theirs].iter().for_each(|h| lock(h).clear());
        // The first who asks has all of the game shown to this connection, and can answer it then. Bob is shown
        // it once more, as they had not heard of it before.
        let of = |user: &str, method: &str| (json!(user), json!(method));
        for (user, sees) in [("ann", vec![of("ann", "GAME_ASK"), of("bob", "GAME_UPDATE"), of("eve", "GAME_ASK")]), ("bob", vec![of("bob", "GAME_UPDATE")])] {
            let (said, mut shown) = ask(user);
            let id = lock(&t.live).as_ref().unwrap().player(user).unwrap();
            assert_eq!(said, json!({"fate": fate::BEGUN, "start": {"currentTableId": t.id, "gameId": game, "playerId": id, "time": 0, "flag": false}}));
            shown.sort_by_key(|x| x.0.to_string());
            assert_eq!((shown, t.told.load(Ordering::SeqCst)), (sees, peer));
        }
        // Eve only watches, and has no part in the start. And a connection that was there has heard of it.
        let known = (json!({"fate": fate::BEGUN, "start": null}), vec![]);
        assert_eq!(ask("eve"), known);
        t.began.store(peer, Ordering::SeqCst);
        assert_eq!(ask("ann"), known);
        assert!(lock(&others).is_empty());
        // It could not be dealt, and can be started again.
        *lock(&t.game) = None;
        assert_eq!(ask("ann"), (json!({"fate": fate::ON}), vec![]));
        *lock(&t.game) = Some(game);
        // It cannot be brought back here, but maybe by the next server.
        *lock(&t.live) = None;
        s.stopped(&t, LOST);
        lock(&theirs).clear();
        assert_eq!(ask("ann"), (json!({"fate": fate::OVER}), vec![]));
        // It is gone for good, and then without ever having been dealt.
        s.drop_table(&t);
        lock(&theirs).clear();
        assert_eq!(ask("ann"), (json!({"fate": fate::LOST}), vec![]));
        *lock(&t.game) = None;
        assert_eq!(ask("ann"), (json!({"fate": fate::LOST}), vec![]));
    }

    #[test]
    fn a_word_counts_as_told_once_its_player_has_been_told_it() {
        let little = live::tests::Little::new("owed");
        let keys = Keys { open: false, seats: vec!["ann's".into(), "bob's".into()], watch: "watch".into(), token: String::new() };
        let place = Place { table: ids::new(""), game: ids::new(""), chat: String::new(), owner: String::new(), watchable: false, keys: Some(keys) };
        let start = Start { rules: Rules::commander(2), seats: vec![], seed: 1, secret: 1, room: 5, think: 0, at: 7 };
        let path = std::env::temp_dir().join(format!("diary-owed-{}.jsonl", std::process::id()));
        let mut t = Table::new(place, Rules::commander(2), 2, 0, String::new());
        t.diary = Mutex::new(Some(Diary::begin(path.clone(), &t.place("g"), &start)));
        let t = Arc::new(t);
        let mut l = Live::at_desk(little.game(), &[Some("ann".into()), Some("bob".into())], t.desk.clone());
        let heard = crate::desk::tests::join(&mut lock(&t.desk), 0);
        t.begun(&l);
        let owed = || lock(&t.stand).mark().unwrap().owed;
        assert_eq!(owed(), [0, 0]);
        let scribe = Scribe { table: Arc::downgrade(&t), work: Arc::new(Work::new(1)), from: Mutex::new(Instant::now()) };
        let mut vm = little.game().vm;
        // This game cannot be read, so they are told without being shown it.
        let mut show = || assert!(lock(&t.desk).show(&mut vm, &crate::vm::value::V::Null, None, false, None).is_err());
        // Whether there is a word for Ann in each move, whether they are shown the game in it, or only after
        // it, and how much is owed as it has ended, which the next line of somebody else says as well.
        for (word, during, after, owes) in [(false, false, false, 0), (true, false, false, 1), (false, false, false, 2), (false, true, false, 0), (true, false, true, 1), (false, false, false, 0)] {
            live::Scribe::before(&scribe, "ann", &Move::Bool(true), None, 1);
            if word {
                lock(&t.desk).tell(proto::event::Kind::KIND_NOTICE, "a word", Some(1));
            } else {
                // This is in the log, so nobody can miss it.
                lock(&t.desk).tell(proto::event::Kind::KIND_LOG, "a line", None);
            }
            if during {
                show();
            }
            live::Scribe::after(&scribe, 7, false, false);
            assert_eq!(owed(), [owes, 0]);
            if after {
                show();
            }
        }
        assert_eq!(lock(&heard).iter().flat_map(|u| &u.events).filter(|e| crate::client::said(e) == "a word").count(), 2);
        let past = crate::diary::read(&path).unwrap();
        assert_eq!(past.moves.iter().map(|x| x.mark.as_ref().unwrap().owed.first().copied().unwrap_or(0)).collect::<Vec<_>>(), [0, 0, 1, 2, 0, 0]);
        // Bob is away. A word from when the game was made again waits for them, and Ann is told all the same.
        l.quiet();
        lock(&t.desk).tell(proto::event::Kind::KIND_NOTICE, "a word", Some(2));
        l.loud();
        for owes in [1, 2] {
            live::Scribe::before(&scribe, "ann", &Move::Bool(true), None, 1);
            lock(&t.desk).tell(proto::event::Kind::KIND_NOTICE, "a word", Some(1));
            show();
            live::Scribe::after(&scribe, 7, false, false);
            assert_eq!(owed(), [0, owes]);
        }
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_game_that_is_made_again_goes_the_way_it_went() {
        let little = live::tests::Little::new("relives");
        let (s, t, _) = seated();
        let start = Start { rules: Rules::commander(2), seats: vec![], seed: 1, secret: 1, room: 5, think: 0, at: 7 };
        let path = std::env::temp_dir().join(format!("diary-relives-{}.jsonl", std::process::id()));
        let game = || Live::new(little.game(), &["ann", "bob"].map(|u| Some(u.into())), s.sender(&t));
        *lock(&t.diary) = Some(Diary::begin(path.clone(), &t.place("g"), &start));
        let mut l = game();
        l.start();
        s.begun(&t, &mut l);
        *lock(&t.live) = Some(l);
        let make = |n: i32| {
            s.make(&t, "ann".into(), Move::Int(n));
            settled(&s, &t);
        };
        (4..7).for_each(make);
        lock(&t.stand).falls = 1;
        lock(&t.stand).stuck = (2, 1);
        // There is no time for anything this time. What is known to have ended needs none, and nothing says
        // that of the last move, so that is given up. That is written down, and holds from then on.
        for _ in 0..2 {
            let mut l = game();
            live::tests::rush(&mut l);
            s.relive(&t, &mut l, crate::diary::read(&path).unwrap(), false).unwrap();
            assert!(!l.is_over() && lock(&t.stand).mark().unwrap().after == 3);
            assert_eq!(std::fs::read_to_string(&path).unwrap().matches("\"late\":2").count(), 1);
        }
        // It ends sooner than it did, so it is another game. That one had not ended.
        let other = path.with_extension("other");
        let mut d = Diary::begin(other.clone(), &t.place("g"), &start);
        for (n, mark) in [(8, None), (5, Some(Mark { after: 1, mark: 0, owed: vec![] }))] {
            d.note("ann", &Move::Int(n), None, 1, mark);
        }
        let mine = lock(&t.diary).replace(d);
        t.away.store(true, Ordering::SeqCst);
        assert!(s.relive(&t, &mut game(), crate::diary::read(&other).unwrap(), false).unwrap_err().contains("another version"));
        assert!(!t.had_ended() && !diary::left(&other).unwrap().over);
        t.away.store(false, Ordering::SeqCst);
        std::fs::remove_file(&other).unwrap();
        *lock(&t.diary) = mine;
        // If it had ended, it is not had again without its end.
        lock(&t.diary).as_mut().unwrap().over();
        assert!(s.relive(&t, &mut game(), crate::diary::read(&path).unwrap(), false).unwrap_err().starts_with("it had ended"));
        // Until it is dealt again there is no saying how far it has come. This one cannot be.
        let size = lock(&t.diary).as_ref().unwrap().size().unwrap();
        assert!(s.remake(&t, size, false, &AtomicUsize::new(0)).is_err() && lock(&t.stand).mark().is_none());
        // What went wrong before is still known.
        let known = lock(&t.stand).anew();
        assert_eq!((known.falls, known.stuck), (1, (2, 1)));
        std::fs::remove_file(&path).unwrap();
        // If it is the start that is given up, there is nothing to make again.
        *lock(&t.diary) = Some(Diary::begin(path.clone(), &t.place("g"), &start));
        let mut l = game();
        live::tests::rush(&mut l);
        l.start();
        assert!(path.exists());
        s.begun(&t, &mut l);
        assert!(l.is_over() && !path.exists() && lock(&t.diary).is_none());
        assert_eq!(s.fate_of(lock(&t.game).as_deref().unwrap()), fate::DROPPED);
    }

    #[test]
    fn a_game_is_not_lost_if_its_table_was_removed_before_it_came_back() {
        let s = Server::new(Program::new(&[]), Config { threads: 1, ..Default::default() }).unwrap();
        let said = overheard(&s);
        let dir = std::env::temp_dir().join(format!("diaries-lost-{}", std::process::id()));
        for (removed, keys) in [(false, false), (true, false), (false, true), (true, true)] {
            let keys = keys.then(|| Keys { open: false, seats: vec!["ann's".into()], watch: "watch".into(), token: String::new() });
            let place = Place { table: ids::new(""), game: ids::new(""), chat: String::new(), owner: "ann".into(), watchable: false, keys };
            let mut t = Table::new(place, Rules::commander(2), 1, 0, String::new());
            t.seats = Mutex::new(vec![("ann".into(), Deck::default(), None)]);
            // Nobody sits at the game in this diary, so it cannot be made again.
            let start = Start { rules: Rules::commander(2), seats: vec![], seed: 1, secret: 1, room: 5, think: 0, at: 7 };
            t.diary = Mutex::new(Some(Diary::begin(dir.join("no.jsonl"), &t.place("g"), &start)));
            let t = Arc::new(t);
            for (user, m) in [("max", Move::Watch), ("eve", Move::Watch), ("max", Move::Leave)] {
                s.make(&t, user.into(), m);
            }
            // They were noted, and are found in the diary by an engine that knows of nobody.
            assert!(std::mem::take(&mut *lock(&t.watching)).iter().eq(["eve"]));
            *lock(&t.left) = Some(Left { size: lock(&t.diary).as_ref().unwrap().size().unwrap(), careful: false });
            lock(&s.tables).insert(t.id.clone(), t.clone());
            lock(&t.desk).begin(&[1], &["ann".into()], 0);
            let heard = crate::desk::tests::join(&mut lock(&t.desk), 0);
            // Somebody has asked for the game meanwhile, and is told as soon as it is known. By then the
            // players have heard it, if they are to.
            let told: Arc<Mutex<Vec<(String, usize)>>> = Default::default();
            let (out, heard_by_then) = (told.clone(), said.clone());
            lock(&t.waiting).push(Waiting { since: Instant::now(), user: "ann".into(), router: false, reply: Box::new(move |r| {
                let n = lock(&heard_by_then).iter().filter(|e| e["method"] == "GAME_OVER").count();
                lock(&out).push((r.unwrap_err(), n));
            }) });
            if removed {
                s.drop_table(&t);
                assert_eq!(*lock(&told), [(GONE.to_string(), 0)]);
            }
            s.restore(&t);
            if !removed {
                assert_eq!(*lock(&told), [("this game could not be brought back".to_string(), if t.keys.is_none() { 2 } else { 0 })]);
            }
            assert_eq!(lock(&told).len(), 1);
            assert!(t.over.load(Ordering::Relaxed) && !t.away() && lock(&s.tables).is_empty());
            // Routers hear that it is gone, by the old protocol.
            let (gone, by_old): (Vec<_>, Vec<_>) = std::mem::take(&mut *lock(&said)).into_iter().partition(|e| e["method"] == TABLE_REMOVED);
            assert_eq!(gone.len(), t.keys.is_none() as usize);
            let by_old = by_old.into_iter().map(|e| format!("{} {} {}", e["user"], e["method"], e["data"]["message"]));
            let mut all: Vec<String> = by_old.chain(lock(&heard).iter().map(|u| u.over.text.clone())).collect();
            all.sort();
            let want = match (removed, t.keys.is_some()) {
                (false, false) => ["ann", "eve"].map(|u| format!("\"{u}\" \"GAME_OVER\" \"{LOST}\"")).into(),
                // Its owner has the reply to what they asked for.
                (true, false) => vec![],
                (false, true) => vec![LOST.to_string()],
                (true, true) => vec![STOPPED.to_string()],
            };
            assert_eq!(all, want);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_diary_says_when_its_game_has_ended() {
        let little = live::tests::Little::new("ends");
        let path = std::env::temp_dir().join(format!("diary-ends-{}.jsonl", std::process::id()));
        let says = || std::fs::read_to_string(&path).unwrap().matches("\"over\"").count();
        // By either protocol.
        for keys in [None, Some(Keys { open: false, seats: vec!["ann's".into(), "bob's".into()], watch: "watch".into(), token: String::new() })] {
            let (s, mut t, _) = seated();
            let users = ["ann", "bob"].map(|u| Some(u.to_string()));
            let mut l = if keys.is_some() {
                let place = Place { table: ids::new(""), game: ids::new(""), chat: String::new(), owner: String::new(), watchable: false, keys };
                t = Arc::new(Table::new(place, Rules::commander(2), 2, 0, String::new()));
                Live::at_desk(little.game(), &users, t.desk.clone())
            } else {
                Live::new(little.game(), &users, s.sender(&t))
            };
            *lock(&t.diary) = Some(diary::tests::begun(&path));
            l.start();
            s.begun(&t, &mut l);
            *lock(&t.live) = Some(l);
            let make = |user: &str, m: Move| {
                s.make(&t, user.into(), m);
                settled(&s, &t);
            };
            make("ann", Move::Int(5));
            assert!(!t.over.load(Ordering::Relaxed) && says() == 0);
            // Somebody comes to watch after the end, which is another move.
            make("ann", Move::Int(8));
            make("eve", Move::Watch);
            assert!(t.over.load(Ordering::Relaxed) && says() == 1);
            // While it is made again it is no game that is on. How it is then is what counts.
            t.away.store(true, Ordering::SeqCst);
            t.made(1, false, false);
            assert!(t.over.load(Ordering::Relaxed) && says() == 1);
            for (over, live) in [(true, lock(&t.live).take().unwrap()), (false, Live::new(little.game(), &users, s.sender(&t)))] {
                s.returned(&t, &mut { live });
                assert!(!t.away() && t.over.load(Ordering::Relaxed) == over);
            }
            std::fs::remove_file(&path).unwrap();
        }
    }

    /// The first server that has these diaries once no other does, with games that cannot be made again,
    /// as it has no cards. By then it has tried. It keeps those it is done with.
    fn next(dir: &std::path::Path) -> Arc<Server> {
        next_with(dir, Config::default())
    }
    fn next_with(dir: &std::path::Path, more: Config) -> Arc<Server> {
        let s = loop {
            match Server::new(Program::new(&[]), Config { threads: 1, diary: Some(dir.into()), keep: true, ..more.clone() }) {
                Ok(s) => break s,
                Err(e) => assert!(e.starts_with("another engine"), "{e}"),
            }
            std::thread::yield_now();
        };
        while !lock(&s.tables).is_empty() {
            std::thread::yield_now();
        }
        s
    }
    /// A diary that a server has left there, of a game that has ended or not, so many hours ago.
    fn leave(dir: &std::path::Path, name: &str, over: bool, hours: u64) {
        let path = dir.join(format!("engine/{name}.jsonl"));
        diary::enclose(path.parent().unwrap()).unwrap();
        let mut d = diary::tests::begun(&path);
        if over {
            d.over();
        }
        diary::touched(&path, std::time::SystemTime::now() - Duration::from_secs(hours * 3600));
    }

    /// What games wait for that fail as they are dealt.
    static HOLD: Mutex<()> = Mutex::new(());

    #[test]
    fn a_diary_is_only_moved_to_the_lost_ones_if_its_game_is_lost() {
        let dir = std::env::temp_dir().join(format!("diaries-left-{}", std::process::id()));
        for (name, over, hours) in [("on", false, 0), ("over", true, 0), ("over-and-fell", true, 0), ("long-over", true, 2), ("long-on", false, 2), ("nobody-came", false, 25)] {
            leave(&dir, name, over, hours);
        }
        // The last server went down as this one was coming back.
        Diary::at(dir.join("engine/over-and-fell.jsonl")).again();
        // This one cannot be read, and that is no fault of the game's.
        std::fs::create_dir(dir.join("engine/unread.jsonl")).unwrap();
        drop(next(&dir));
        let there = |at: &str| {
            let all = std::fs::read_dir(dir.join(at)).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap());
            all.filter(|f| f.ends_with(".jsonl")).collect::<std::collections::BTreeSet<_>>()
        };
        assert!(there("engine/lost").iter().eq(["long-on.jsonl", "on.jsonl"]) && there("engine").iter().eq(["unread.jsonl"]));
        // How often a server has begun to have it again.
        let tries = |f: String| {
            let n = std::fs::read_to_string(dir.join("engine/over").join(&f)).unwrap().matches("again").count();
            (f, n)
        };
        let done: Vec<_> = there("engine/over").into_iter().map(tries).collect();
        assert_eq!(done, [("long-over.jsonl", 0), ("nobody-came.jsonl", 0), ("over-and-fell.jsonl", 1), ("over.jsonl", 1)].map(|(f, n)| (f.to_string(), n)));

        // The same if it cannot be read any more once the game is wanted, or the thread went down with it.
        let path = dir.join("engine/unread.jsonl");
        for falls in [false, true] {
            let (s, t, _) = seated();
            *lock(&t.diary) = Some(Diary::at(path.clone()));
            *lock(&t.left) = Some(Left { size: 1, careful: false });
            if falls { s.fell(&t, &mut None, "a move fails".into()) } else { s.restore(&t) }
            assert!(t.is_for_next() && !t.away() && t.over.load(Ordering::Relaxed) && path.exists());
        }
        // The same if it is a file of the cards that cannot be read as the game is made again. Later it can,
        // and there is no such game.
        let card = dir.join("cards/mage/game/match/MatchOptions.java");
        std::fs::create_dir_all(card.parent().unwrap()).unwrap();
        std::fs::write(&card, "package mage.game.match; public class MatchOptions {}").unwrap();
        let cards = Program::new(&[dir.join("cards")]);
        std::fs::rename(&card, dir.join("card")).unwrap();
        std::fs::create_dir(&card).unwrap();
        for (there, at) in [(false, "engine"), (true, "engine/lost")] {
            if there {
                std::fs::remove_dir(&card).unwrap();
                std::fs::rename(dir.join("card"), &card).unwrap();
            }
            let (s, t, _) = seated_with(cards.clone());
            let d = diary::tests::begun(&dir.join("engine/card.jsonl"));
            *lock(&t.left) = Some(Left { size: d.size().unwrap(), careful: false });
            *lock(&t.diary) = Some(d);
            s.restore(&t);
            // No move is to blame for that, and neither is the game for a file that cannot be read.
            let path = dir.join(at).join("card.jsonl");
            assert_eq!((lock(&t.stand).falls, diary::left(&path).unwrap().tries), (0, there as usize));
        }
        // The engine fails as it deals. It does not try that once more if the game had ended, as it would
        // take moves out for that.
        std::fs::write(&card, "package mage.game.match; public class MatchOptions { MatchOptions(String a, String b, boolean c) { fail(); } void fail() {} }").unwrap();
        let mut cards = Program::new(&[dir.join("cards")]);
        Arc::get_mut(&mut cards).unwrap().natives.insert((intern("mage.game.match.MatchOptions"), intern("fail")), |_, _, _| {
            drop(lock(&HOLD));
            panic!("it fails")
        });
        for (ended, falls) in [(false, FALLS), (true, 0)] {
            let (s, t, _) = seated_with(cards.clone());
            let path = dir.join(format!("engine/fails-{ended}.jsonl"));
            let mut d = diary::tests::begun(&path);
            if ended {
                d.over();
            }
            *lock(&t.left) = Some(Left { size: d.size().unwrap(), careful: false });
            *lock(&t.diary) = Some(d);
            s.restore(&t);
            assert_eq!((lock(&t.stand).falls, path.exists(), dir.join(format!("engine/lost/fails-{ended}.jsonl")).exists()), (falls, false, !ended));
        }
        // Its players have heard how it ended, and then the thread goes down with that move. So it is on.
        for ended in [false, true] {
            let (s, t, _) = seated_with(cards.clone());
            let mut d = diary::tests::begun(&dir.join("engine/goes-on.jsonl"));
            if ended {
                d.over();
            }
            *lock(&t.diary) = Some(d);
            t.over.store(true, Ordering::Relaxed);
            let hold = lock(&HOLD);
            s.at(&t, |_| panic!("a move fails"));
            while !t.away() {
                std::thread::yield_now();
            }
            assert_eq!(s.about().games, !ended as u32);
            drop(hold);
            settled(&s, &t);
        }
        // The thread goes down with it for the last time, because of the game or of a file that it needs.
        for (name, ended, why, at) in [
            ("fell", false, Fault::Game("no".into()), "engine/lost"), ("fell-ended", true, Fault::Game("no".into()), ""),
            // A file does not count, so this is had again, which fails because of the game. Unless it is always
            // the same place that it cannot get past.
            ("fell-card", false, Fault::Disk("no".into()), "engine/lost"), ("fell-ended-card", true, Fault::Disk("no".into()), ""),
            ("fell-stuck", false, Fault::Disk("no".into()), "engine"),
            // Here its diary cannot be read either.
            ("fell-unread", false, Fault::Disk("no".into()), "engine"), ("fell-ended-unread", true, Fault::Disk("no".into()), "engine"),
            // Nobody tries to, after so many times that were the game's fault.
            ("fell-again-unread", false, Fault::Game("no".into()), "engine/lost"),
        ] {
            let (s, t, _) = seated();
            let path = dir.join(format!("engine/{name}.jsonl"));
            let mut d = diary::tests::begun(&path);
            if ended {
                d.over();
            }
            *lock(&t.diary) = Some(d);
            if name.ends_with("unread") {
                std::fs::remove_file(&path).unwrap();
                std::fs::create_dir(&path).unwrap();
            }
            // It is the fourth move that it cannot make, or it was making none.
            let (stuck, file) = (name == "fell-stuck", matches!(why, Fault::Disk(_)));
            *lock(&t.stand) = Stand { made: 3, making: stuck, falls: FALLS - 1, stuck: (stuck as usize * 3, FALLS - 1), ..Default::default() };
            s.at(&t, move |_| match why {
                Fault::Disk(why) => disk::down(std::path::Path::new("a card"), &why),
                Fault::Game(why) => panic!("{why}"),
            });
            settled(&s, &t);
            let is: Vec<_> = ["engine", "engine/lost", "engine/over"].into_iter().filter(|d| dir.join(d).join(format!("{name}.jsonl")).exists()).collect();
            assert_eq!(is.join(" "), at, "{name}");
            assert_eq!(lock(&t.stand).stuck.0, file as usize * 3, "{name}");
            // The next server has it without that move, as it may not have the file either.
            assert!(!stuck || std::fs::read_to_string(&path).unwrap().contains("{\"cut\":3}\n{\"again\":false}"));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_game_whose_diary_could_not_be_read_can_be_stopped() {
        let _files = lock(&FILES);
        let dir = std::env::temp_dir().join(format!("diaries-unread-{}", std::process::id()));
        let at = |name: &str| dir.join(format!("engine/{name}.jsonl"));
        ["one", "two"].iter().for_each(|name| std::fs::create_dir_all(at(name)).unwrap());
        let s = next(&dir);
        let on = TcpListener::bind("127.0.0.1:0").unwrap();
        let (to, it) = (on.local_addr().unwrap().to_string(), s.clone());
        std::thread::spawn(move || it.listen(on));
        let mut host = crate::client::Caller::with(&to, "").unwrap();
        let mut stop = |game: &str| host.ask(proto::Stop { game: game.into(), ..Default::default() }).is_ok();
        let beats = || {
            let long_ago = std::time::SystemTime::now() - Duration::from_secs(30 * 3600);
            diary::touched(&dir.join("engine/lock"), long_ago);
            s.beat(&[]);
            std::fs::metadata(dir.join("engine/lock")).unwrap().modified().unwrap() > long_ago + Duration::from_secs(3600)
        };
        assert!(!stop("three") && s.about().for_next == 2);
        // There is a file where the directory is to be, so the next server would still have it.
        std::fs::write(dir.join("engine/over"), "").unwrap();
        assert!(stop("one") && !stop("one") && s.about().for_next == 2);
        std::fs::remove_file(dir.join("engine/over")).unwrap();
        assert!(!beats());
        assert_eq!((s.about().for_next, at("one").exists(), at("over/one").exists(), at("two").exists()), (1, false, true, true));
        // The next server has nothing to wait for any more.
        assert!(stop("two") && s.about().for_next == 0 && beats());
        drop(s);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_diary_that_could_not_be_read_is_no_older_for_the_next_server() {
        let dir = std::env::temp_dir().join(format!("diaries-older-{}", std::process::id()));
        let long_ago = || std::time::SystemTime::now() - Duration::from_secs(30 * 3600);
        let (path, away, lock_file) = (dir.join("engine/g.jsonl"), dir.join("g"), dir.join("engine/lock"));
        for (over, to) in [(false, "engine/lost/g.jsonl"), (true, "engine/over/g.jsonl")] {
            // Something was done just before the last server went down.
            leave(&dir, "g", over, 30);
            diary::create(&lock_file).unwrap().set_modified(long_ago()).unwrap();
            std::fs::rename(&path, &away).unwrap();
            std::fs::create_dir(&path).unwrap();
            assert_eq!(next(&dir).about().for_next, 1);
            std::fs::remove_dir(&path).unwrap();
            std::fs::rename(&away, &path).unwrap();
            drop(next(&dir));
            // The next one has tried to have it again, and has not thrown it away as too old.
            assert!(std::fs::read_to_string(dir.join(to)).unwrap().contains("\"again\":true"));
        }
        // The same if a server has the game until then, and cannot read it any more.
        let s = next(&dir);
        let (t, _) = seated_at(&s, None);
        let mut d = diary::tests::begun(&path);
        d.again();
        *lock(&t.diary) = Some(d);
        let beats = || {
            diary::touched(&lock_file, long_ago());
            let all: Vec<_> = lock(&s.tables).values().cloned().collect();
            s.beat(&all);
            std::fs::metadata(&lock_file).unwrap().modified().unwrap().elapsed().unwrap() < Duration::from_secs(3600)
        };
        assert!(beats());
        // Nothing can be written either, and later it can.
        diary::tests::ROOM.set(Some(9));
        s.put_away(&t, &Fault::Disk("no".into()));
        assert!(!beats() && diary::left(&path).unwrap().tries == 1);
        diary::tests::ROOM.set(None);
        assert!(!beats() && diary::left(&path).unwrap().tries == 0);
        // Once somebody has ended it, there is nothing to stay young for.
        s.drop_table(&t);
        assert!(beats());
        drop(s);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_game_that_waits_for_the_next_server_does_so_until_somebody_ends_it() {
        let _files = lock(&FILES);
        let dir = std::env::temp_dir().join(format!("diaries-stopped-{}", std::process::id()));
        // It was being played, or had not come back yet.
        for (way, back) in ["stop", "removeTable", "leaveTable", ""].into_iter().flat_map(|way| [(way, false), (way, true)]) {
            let s = next(&dir);
            let on = |keys| {
                let (t, game) = seated_at(&s, keys);
                let path = dir.join(format!("engine/{game}.jsonl"));
                *lock(&t.diary) = Some(diary::tests::begun(&path));
                (t, game, path)
            };
            let keys = Keys { open: false, seats: vec!["ann's".into(), "bob's".into()], watch: "watch".into(), token: String::new() };
            let (t, game, path) = on(Some(keys).filter(|_| way == "stop"));
            // Another one waits as well, and nobody ends that. A third one does not.
            let ((other, _, stays), (third, _, goes)) = (on(None), on(None));
            // The last one had ended, and goes when any other that has would.
            let (ended, _, shown) = on(None);
            lock(&ended.diary).as_mut().unwrap().over();
            for t in [&other, &t, &ended] {
                let why = Fault::Disk("no".into());
                if back { s.lost(t, &why) } else { s.give_up(t, &why) }
            }
            match way {
                // Nobody has come back to any of them.
                "" => for t in [&t, &other, &third] {
                    // Nothing that goes down there has anything to do with a game that was given up.
                    if t.is_for_next() {
                        s.at(t, |_| panic!("a job fails"));
                    }
                    settled(&s, t);
                    s.look_after(t, s.config.idle + Duration::from_secs(1));
                    settled(&s, t);
                },
                "stop" => {
                    let on = TcpListener::bind("127.0.0.1:0").unwrap();
                    let (to, it) = (on.local_addr().unwrap().to_string(), s.clone());
                    std::thread::spawn(move || it.listen(on));
                    let mut host = crate::client::Caller::with(&to, "").unwrap();
                    // It is still there to be followed, for how it ended.
                    host.ask(proto::Follow { r#as: 1, game: game.clone(), seat: Some(1), ..Default::default() }).unwrap();
                    host.ask(proto::Stop { game: game.clone(), ..Default::default() }).unwrap();
                }
                _ => for user in if way == "leaveTable" { &["ann", "bob"][..] } else { &["ann"] } {
                    // It waits for the last one too.
                    assert!(path.exists());
                    s.handle(0, json!({"op": way, "user": user, "tableId": t.id}), Box::new(|r| assert_eq!(r.unwrap(), "{\"done\":true}")));
                    settled(&s, &t);
                },
            }
            settled(&s, &t);
            assert!(shown.exists());
            s.look_after(&ended, AFTER + Duration::from_secs(1));
            assert!(!shown.exists());
            let over = dir.join(format!("engine/over/{game}.jsonl")).exists();
            assert_eq!((path.exists(), over, stays.exists(), goes.exists()), (way.is_empty(), !way.is_empty(), true, !way.is_empty()), "{way}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn whoever_leaves_a_game_that_waits_for_the_next_server_has_left_it_there_too() {
        let _files = lock(&FILES);
        let dir = std::env::temp_dir().join(format!("diaries-leaver-{}", std::process::id()));
        let s = next(&dir);
        let (t, game) = seated_at(&s, None);
        let d = diary::tests::begun(&dir.join(format!("engine/{game}.jsonl")));
        *lock(&t.diary) = Some(d);
        lock(&t.stand).mark = Some(5);
        s.give_up(&t, &Fault::Disk("no".into()));
        // Nobody can go on with it here.
        s.send(0, &json!({"user": "bob", "gameId": game, "kind": "boolean", "value": true})).unwrap();
        s.handle(0, json!({"op": "leaveTable", "user": "ann", "tableId": t.id}), Box::new(|r| assert_eq!(r.unwrap(), "{\"done\":true}")));
        settled(&s, &t);
        let its = lock(&t.diary);
        let d = its.as_ref().unwrap();
        let past = d.past(d.size().unwrap()).unwrap();
        assert_eq!(past.moves.iter().map(|x| (x.user.as_str(), x.m.write())).collect::<Vec<_>>(), [("ann", Move::Leave.write()), ("ann", Move::Act(intern("CONCEDE"), None).write())]);
        // How far the game has come, and who had heard of it, is not known any more.
        assert!(!std::fs::read_to_string(&d.path).unwrap().contains("mark"));
        drop(its);
        // By the new protocol they give it up. That is no use if it had ended.
        let on = TcpListener::bind("127.0.0.1:0").unwrap();
        let (to, it) = (on.local_addr().unwrap().to_string(), s.clone());
        std::thread::spawn(move || it.listen(on));
        let mut host = crate::client::Caller::with(&to, "").unwrap();
        for (r#as, over) in [(1, false), (2, true)] {
            let keys = Keys { open: false, seats: vec!["ann's".into(), "bob's".into()], watch: "watch".into(), token: String::new() };
            let (t, game) = seated_at(&s, Some(keys));
            let mut d = diary::tests::begun(&dir.join(format!("engine/{game}.jsonl")));
            if over {
                d.over();
            }
            *lock(&t.diary) = Some(d);
            s.give_up(&t, &Fault::Disk("no".into()));
            host.ask(proto::Follow { r#as, game, seat: Some(2), ..Default::default() }).unwrap();
            assert_eq!(host.ask(proto::Concede { game: r#as, ..Default::default() }).is_ok(), !over);
            settled(&s, &t);
            let past = {
                let its = lock(&t.diary);
                let d = its.as_ref().unwrap();
                d.past(d.size().unwrap()).unwrap()
            };
            let gave_up = [("bob".to_string(), Move::Act(intern("CONCEDE"), None).write())];
            assert_eq!(past.moves.iter().map(|x| (x.user.clone(), x.m.write())).collect::<Vec<_>>(), if over { &[][..] } else { &gave_up });
            // Once it is stopped there is nothing to give up, though they still follow it.
            s.close(&t);
            assert!(host.ask(proto::Concede { game: r#as, ..Default::default() }).is_err());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_game_that_does_not_come_back_is_over_and_waits_for_nobody_who_had_left() {
        let _files = lock(&FILES);
        let dir = std::env::temp_dir().join(format!("diaries-had-left-{}", std::process::id()));
        let card = dir.join("cards/mage/game/match/MatchOptions.java");
        std::fs::create_dir_all(card.parent().unwrap()).unwrap();
        std::fs::write(&card, "package mage.game.match; public class MatchOptions {}").unwrap();
        let cards = Program::new(&[dir.join("cards")]);
        std::fs::remove_file(&card).unwrap();
        std::fs::create_dir(&card).unwrap();
        let (s, t, game) = seated_with(cards);
        let path = dir.join("g.jsonl");
        let mut d = diary::tests::begun(&path);
        for (user, m) in [("ann", Move::Leave), ("max", Move::Watch), ("eve", Move::Watch), ("eve", Move::Leave)] {
            d.note(user, &m, None, 1, None);
        }
        *lock(&t.left) = Some(Left { size: d.size().unwrap(), careful: false });
        *lock(&t.diary) = Some(d);
        t.away.store(true, Ordering::SeqCst);
        // Bob asks for it before that.
        let heard: Arc<Mutex<Vec<String>>> = Default::default();
        let to = heard.clone();
        s.handle(0, json!({"op": "snapshot", "user": "bob", "gameId": game}), Box::new(move |r| lock(&to).push(r.unwrap())));
        assert_eq!((lock(&heard).len(), s.about().for_next), (0, 0));
        s.restore(&t);
        assert!(lock(&heard)[0].starts_with("{\"over\":true,") && path.exists());
        assert_eq!((s.about().games, s.about().for_next, s.status()["forNext"].as_u64()), (0, 1, Some(1)));
        // Nobody who asks for that has to wait until a diary has been read.
        let its = lock(&t.diary);
        let (it, (to, said)) = (s.clone(), channel());
        std::thread::spawn(move || to.send(it.about().for_next));
        assert_eq!(said.recv_timeout(Duration::from_secs(20)), Ok(1));
        drop(its);
        assert_eq!(*lock(&t.gone), HashSet::from(["ann".to_string()]));
        // Max is told, and can ask for it.
        assert!(lock(&s.users).contains("max") && seen(&t, "max")["prompt"]["method"] == "GAME_OVER");
        s.handle(0, json!({"op": "leaveTable", "user": "bob", "tableId": t.id}), Box::new(|r| assert_eq!(r.unwrap(), "{\"done\":true}")));
        settled(&s, &t);
        assert_eq!((path.exists(), s.about().for_next), (false, 0));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_game_that_begins_as_its_table_is_removed_goes_with_it() {
        let _files = lock(&FILES);
        let dir = std::env::temp_dir().join(format!("diaries-begins-{}", std::process::id()));
        let s = next(&dir);
        let (t, game) = seated_at(&s, None);
        *lock(&t.game) = None;
        lock(&s.games).clear();
        let path = dir.join(format!("engine/{game}.jsonl"));
        let (go, on) = channel::<()>();
        let (all, it, to) = (s.clone(), t.clone(), path.clone());
        s.at(&t, move |_| {
            on.recv().unwrap();
            *lock(&it.diary) = Some(diary::tests::begun(&to));
            lock(&all.games).insert(game.clone(), it.clone());
            *lock(&it.game) = Some(game);
        });
        s.close(&t);
        go.send(()).unwrap();
        settled(&s, &t);
        assert!(!path.exists() && lock(&s.games).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_diary_that_cannot_be_taken_away_is_tried_again() {
        let _files = lock(&FILES);
        let dir = std::env::temp_dir().join(format!("diaries-stuck-{}", std::process::id()));
        for (why, to) in [(None, "over"), (Some(Fault::Game("no".into())), "lost")] {
            let s = next(&dir);
            let (t, game) = seated_at(&s, None);
            let (path, to) = (dir.join(format!("engine/{game}.jsonl")), dir.join("engine").join(to));
            *lock(&t.diary) = Some(diary::tests::begun(&path));
            // There is a file where the directory is to be.
            std::fs::write(&to, "").unwrap();
            match &why {
                None => s.drop_table(&t),
                Some(why) => s.give_up(&t, why),
            }
            s.beat(&[]);
            // Until that is done the next server would have it again.
            assert!(path.exists() && s.about().for_next == 1);
            std::fs::remove_file(&to).unwrap();
            s.beat(&[]);
            assert!(!path.exists() && to.join(format!("{game}.jsonl")).exists() && s.about().for_next == 0);
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn games_that_are_on_come_back_before_those_that_have_ended() {
        let dir = std::env::temp_dir().join(format!("diaries-order-{}", std::process::id()));
        let s = next(&dir);
        // The one that has ended was touched last.
        leave(&dir, "ended", true, 0);
        leave(&dir, "on", false, 1);
        // The only thread is busy, so none of them is back yet.
        let (go, wait) = channel::<()>();
        s.later(Box::new(move || wait.recv().unwrap_or_default()));
        s.find().unwrap();
        assert!(lock(&s.returning).ready.iter().map(|t| t.over.load(Ordering::Relaxed)).eq([false, true]));
        drop(go);
        while !lock(&s.tables).is_empty() {
            std::thread::yield_now();
        }
        drop(s);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_request_by_the_old_protocol_is_answered_even_if_that_goes_down() {
        let dir = std::env::temp_dir().join(format!("java-replies-{}", std::process::id()));
        // What a deck is made of, and a game: neither can be read when it is wanted.
        let files = ["mage/cards/decks/Deck.java", "mage/game/match/MatchOptions.java"].map(|f| dir.join(f));
        for f in &files {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "").unwrap();
        }
        let cards = Program::new(&[dir.clone()]);
        for f in &files {
            std::fs::remove_file(f).unwrap();
            std::fs::create_dir(f).unwrap();
        }
        let (s, _, _) = seated_with(cards);
        let on = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut c = TcpStream::connect(on.local_addr().unwrap()).unwrap();
        let it = s.clone();
        std::thread::spawn(move || it.listen(on));
        let table = |seats: &[&str]| {
            let place = Place { table: ids::new(""), game: String::new(), chat: String::new(), owner: "ann".into(), watchable: true, keys: None };
            let mut t = Table::new(place, Rules::commander(2), 2, 0, String::new());
            t.seats = Mutex::new(seats.iter().map(|u| (u.to_string(), Deck::default(), None)).collect());
            let id = t.id.clone();
            lock(&s.tables).insert(id.clone(), Arc::new(t));
            id
        };
        let mut from = BufReader::new(c.try_clone().unwrap());
        c.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        for (id, r) in [
            (1, json!({"id": 1, "op": "joinTable", "user": "ann", "tableId": table(&[]), "deck": {"cards": [], "sideboard": []}})),
            (2, json!({"id": 2, "op": "startMatch", "user": "ann", "tableId": table(&["ann", "bob"])})),
        ] {
            writeln!(c, "{r}").unwrap();
            let r = std::iter::from_fn(|| {
                let mut line = String::new();
                from.read_line(&mut line).unwrap();
                Some(serde_json::from_str::<Value>(&line).unwrap())
            }).find(|r| r["id"] == id).unwrap();
            assert_eq!(r["error"], live::FAILED, "{r}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_engine_that_drains_goes_on_with_that_after_a_crash_while_games_are_on() {
        let _files = lock(&FILES);
        let dir = std::env::temp_dir().join(format!("diaries-drain-{}", std::process::id()));
        let drain = |s: &Arc<Server>, on: bool| s.dispatch("drain", &json!({"on": on})).unwrap()["closing"].clone();
        let s = next(&dir);
        assert!(!s.is_closing() && drain(&s, true) == true);
        drop(s);
        // Two crashes, and then it is stopped after the last game, for one of another version. If a diary
        // cannot be read, that may be of a game which is still on.
        let unread = dir.join("engine/unread.jsonl");
        for (over, read, closing) in [(false, true, true), (false, true, true), (true, false, true), (true, true, false), (false, true, false)] {
            leave(&dir, "g", over, 0);
            if !read {
                std::fs::create_dir(&unread).unwrap();
            }
            assert_eq!(next(&dir).is_closing(), closing);
            let _ = std::fs::remove_dir(&unread);
        }
        let s = next(&dir);
        drain(&s, true);
        assert!(drain(&s, false) == false);
        drop(s);
        leave(&dir, "g", false, 0);
        assert!(!next(&dir).is_closing());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_one_server_has_the_diaries() {
        let _files = lock(&FILES);
        let dir = std::env::temp_dir().join(format!("engine-{}", std::process::id()));
        let one = Diaries::hold(&dir).unwrap();
        assert!(Diaries::hold(&dir).map(|_| ()).unwrap_err().starts_with("another engine"));
        drop(one);
        std::fs::write(dir.join("g.jsonl"), "x").unwrap();
        aside(&dir.join("g.jsonl"), "lost").unwrap();
        assert!(dir.join("lost/g.jsonl").exists() && Diaries::hold(&dir).is_ok());
        // One that is stopped before it has looked at the games leaves the next one to find them, and so
        // does one that could not have them.
        let two = Duration::from_secs(48 * 3600);
        diary::touched(&dir.join("lock"), std::time::SystemTime::now() - two);
        let one = Diaries::hold(&dir).unwrap();
        assert!(one.down >= two && Diaries::hold(&dir).is_err());
        drop(one);
        assert!(Diaries::hold(&dir).unwrap().down >= two);
        Diaries::hold(&dir).unwrap().beat();
        assert!(Diaries::hold(&dir).unwrap().down < two);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_view_is_found_in_a_question() {
        let line = r#"{"event":"callback","data":{"gameView":{"turn":3},"message":"Mulligan?"}}"#;
        assert_eq!(view_in(line).as_deref(), Some(r#"{"turn":3}"#));
        assert_eq!(view_in(r#"{"data":null}"#), None);
    }
}
