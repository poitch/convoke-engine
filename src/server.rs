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
use crate::desk::{lock, Desk, Out};
use crate::diary::{self, Diary, Keys, Move, Place, Start};
use crate::door;
use crate::game::{self, Deck, Line, Rules, Seat};
use crate::ids::{self, random};
use crate::java::sym::intern;
use crate::json::quoted;
use crate::live::{self, Live};
use crate::post::{admit, listen, requests, sender};
use crate::vm::program::Program;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::BufReader;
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
/// How often one game may bring down the thread it is on before it is given up.
const FALLS: u32 = 3;
/// How far a game that was on may be taken back to get past an error.
const BACK: usize = 20;
/// How often the server may go down while it makes a game again, without its being known at which
/// move, before that is held against the game. It may just have been stopped a few times.
const STOPS: usize = 5;
/// How often the server notes that it is still running, for the next one to know since when it was not.
const BEAT: Duration = Duration::from_secs(60);
pub const COMING: &str = "this game is coming back; try again in a moment";
/// What it says to an answer by a connection that has not been shown the question.
pub const UNSEEN: &str = "this connection is new to the game; look at the question again";
pub const CLOSED: &str = "this game is not open to spectators";
const GONE: &str = "its table is gone";
/// What an engine tells a router that asks what has become of a game. The router does so for whoever may
/// have missed that, since the engine or the line to it was down.
pub mod fate {
    /// It is being played, or is coming back.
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
    /// It should be here, and is not.
    pub const LOST: &str = "lost";
}
/// Of so many games that are gone it is known what became of them.
const FATES: usize = 1000;
pub const LOST: &str = "This game could not be brought back after the server went down";
/// What is in every line that says how a game has ended. In a text, there would be a backslash before
/// each quote.
const OVER: &str = "\"method\":\"GAME_OVER\"";
/// What an engine calls it by the old protocol that a table is gone, whether its game was over or not.
pub const REMOVED: &str = "TABLE_REMOVED";
/// What it shows of a game that is not back yet.
pub const NOTHING: &str = "{\"over\":false,\"view\":null,\"prompt\":null,\"log\":[]}";
pub const STOPPED: &str = "The game was stopped";
pub const NAME: &str = "a player's name has up to 60 letters, and no <, > or &";
/// The questions, and the two messages that say there is none.
const PROMPTS: &[&str] = &[
    "GAME_ASK", "GAME_TARGET", "GAME_SELECT", "GAME_CHOOSE_ABILITY", "GAME_CHOOSE_PILE", "GAME_CHOOSE_CHOICE", "GAME_PLAY_MANA", "GAME_PLAY_XMANA",
    "GAME_GET_AMOUNT", "GAME_GET_MULTI_AMOUNT", "GAME_UPDATE_AND_INFORM", "GAME_OVER",
];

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
    /// Tables nobody has touched for this long are dropped.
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
    /// down. It holds the players' decks. A game that has ended is taken out.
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
    /// A move is being made, so if the thread goes down now that is why.
    making: bool,
    falls: u32,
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
    over: AtomicBool,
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
            over: Default::default(),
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
    /// The game has begun.
    pub fn begun(&self, l: &Live) {
        let mut s = lock(&self.stand);
        (s.made, s.mark, s.making) = (0, Some(l.mark()), false);
        self.over.store(l.is_over(), Ordering::Relaxed);
    }
    /// Notes where the game is after one more move, and in its diary if that was given up.
    fn made(&self, mark: u32, over: bool, late: bool) {
        let mut diary = lock(&self.diary);
        let mut s = lock(&self.stand);
        if let Some(d) = diary.as_mut().filter(|_| late) {
            d.late(s.made);
        }
        (s.made, s.mark, s.making) = (s.made + 1, Some(mark), false);
        self.over.store(over, Ordering::Relaxed);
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
    fn before(&self, user: &str, m: &Value, at: u64) {
        let Some(t) = self.table.upgrade() else { return };
        let mut diary = lock(&t.diary);
        let mut s = lock(&t.stand);
        if let Some(d) = &mut *diary {
            d.note(user, m, at, s.mark.map(|m| (s.made, m)));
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
    /// Fails if another server is using the same diaries.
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
            prog, config, work, line: Mutex::new(tx), diaries, returning: Default::default(), peers: Default::default(), peer: Default::default(), clients: Default::default(), users: Default::default(),
            tables: Default::default(), games: Default::default(), fates: Default::default(), room: ids::new(""),
            closing: AtomicBool::new(false),
            // Still going up after a restart, as clients tell questions apart by it.
            messages: AtomicU64::new(live::now() * 1_000_000),
        };
        if let Some(d) = &s.diaries {
            *lock(&s.fates) = d.fates();
        }
        let s = Arc::new(s);
        s.find();
        let weak = Arc::downgrade(&s);
        let mut beat = Instant::now();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(500));
            let Some(s) = weak.upgrade() else { return };
            s.work.look();
            let all: Vec<Arc<Table>> = lock(&s.tables).values().cloned().collect();
            if let Some(d) = s.diaries.as_ref().filter(|_| beat.elapsed() > BEAT) {
                beat = Instant::now();
                d.beat();
                d.catch_up(&lock(&s.fates));
                all.iter().for_each(|t| lock(&t.diary).iter_mut().for_each(Diary::catch_up));
            }
            for t in all {
                let still = lock(&t.touched).elapsed();
                if t.away() {
                    s.put_off(&t);
                } else if still > s.config.idle || still > AFTER && t.over.load(Ordering::Relaxed) {
                    if lock(&t.game).is_some() && !t.over.load(Ordering::Relaxed) {
                        s.stopped(&t, "Nobody has played this game for a long time");
                    }
                    s.note(&t, fate::DROPPED);
                    s.close(&t);
                } else if still >= s.config.sleep {
                    s.doze(&t);
                }
            }
        });
        Ok(s)
    }

    /// Puts every game that was on when the last server went down at its table again, and has them
    /// made one after another.
    fn find(self: &Arc<Server>) {
        let Some(diaries) = &self.diaries else { return };
        let mut found = vec![];
        for f in std::fs::read_dir(&diaries.dir).into_iter().flatten().flatten() {
            let path = f.path();
            if path.extension().is_none_or(|x| x != "jsonl") {
                continue;
            }
            let lost = |why: &str| {
                eprintln!("[engine] {} cannot be brought back: {why}", path.display());
                aside(&path, "lost");
            };
            let l = match diary::left(&path) {
                Ok(l) => l,
                Err(e) => {
                    lost(&e);
                    continue;
                }
            };
            // Nobody could play while the server was down, so that does not count.
            let age = l.last.elapsed().unwrap_or_default().saturating_sub(diaries.down);
            if age > self.config.idle {
                eprintln!("[engine] {}: nobody has played for {} hours, so it is not brought back", path.display(), age.as_secs() / 3600);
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
            l.doing.iter().for_each(|i| d.cut(*i));
            // The next server cannot know how long there was none before this one.
            diary::touched(&path, std::time::SystemTime::now().checked_sub(age).unwrap_or(l.last));
            found.push((d, l, age));
        }
        // Not before all of them are told, or the rest would be as old as they look to the next one.
        diaries.beat();
        // What was touched last is most likely waited for.
        found.sort_by_key(|f| f.2);
        for (d, l, age) in found {
            let computers = l.start.seats.iter().filter(|s| s.skill.is_some()).count();
            let mut t = Table::new(l.place.clone(), l.start.rules, l.start.seats.len(), computers, String::new());
            let size = d.size().unwrap_or(l.size);
            let careful = l.tries > 0 && l.doing.is_none();
            t.started = AtomicBool::new(true);
            t.game = Mutex::new(Some(l.place.game.clone()));
            t.diary = Mutex::new(Some(d));
            t.away = AtomicBool::new(true);
            t.left = Mutex::new(Some(Left { size, careful }));
            t.told = AtomicU64::new(0);
            lock(&t.inbox).busy = true;
            t.touched = Mutex::new(Instant::now().checked_sub(age).unwrap_or_else(Instant::now));
            if l.place.keys.is_none() {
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
            if catch_unwind(AssertUnwindSafe(|| s.restore(&t))).is_err() {
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    *lock(&t.live) = None;
                    s.lost(&t, "the engine fails when it is shown");
                }));
            }
            lock(&s.returning).busy -= 1;
            s.bring_back();
            s.go_on(&t);
        }));
    }
    fn restore(self: &Arc<Server>, t: &Arc<Table>) {
        let left = lock(&t.left).take().unwrap();
        // The diary is gone if the table was removed in the meantime.
        let note = |f: &dyn Fn(&mut Diary)| if let Some(d) = &mut *lock(&t.diary) { f(d) };
        note(&|d| d.again());
        let mut live = lock(&t.live);
        match self.again(t, left.size, left.careful) {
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
    fn lost(&self, t: &Arc<Table>, why: &str) {
        // Whoever removed its table took the diary as well, and then nothing is lost.
        if let Some(d) = lock(&t.diary).take() {
            eprintln!("[engine] game {} is lost: {why}", lock(&t.game).as_deref().unwrap_or(""));
            aside(&d.path, "lost");
        }
        // Before anybody is answered. A router that hears of it from an answer tells everybody itself.
        self.stopped(t, LOST);
        t.away.store(false, Ordering::SeqCst);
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
    fn again(self: &Arc<Server>, t: &Arc<Table>, mut size: u64, careful: bool) -> Result<Live, String> {
        t.away.store(true, Ordering::SeqCst);
        *lock(&t.first) = None;
        loop {
            let of = AtomicUsize::new(0);
            if let Ok(r) = catch_unwind(AssertUnwindSafe(|| self.remake(t, size, careful, &of))) {
                if self.is_removed(t) {
                    // Nobody is to be shown it any more. Whoever removed it may not be done with that.
                    self.drop_table(t);
                    return Err(GONE.into());
                }
                return r;
            }
            let (at, falls) = {
                let mut s = lock(&t.stand);
                s.falls += 1;
                (s.made, s.falls)
            };
            if falls >= FALLS || at + BACK < of.into_inner() {
                return Err(format!("the engine fails at move {}", at + 1));
            }
            size = self.take_back(t, Some(at))?;
        }
    }
    /// Forgets the moves from this one on, also those in line, but for those that hold whatever is asked.
    /// Gives how long the diary is then, as another move may be written in it before it is read.
    fn take_back(&self, t: &Table, from: Option<usize>) -> Result<u64, String> {
        let mut d = lock(&t.diary);
        // Those that stay are made with the rest of the diary, and not once more after that.
        lock(&t.inbox).jobs.retain(|j| !j.noted);
        let d = d.as_mut().ok_or(GONE)?;
        from.iter().for_each(|i| d.cut(*i));
        d.size().map_err(|e| format!("{}: {e}", d.path.display()))
    }
    fn remake(self: &Arc<Server>, t: &Arc<Table>, size: u64, careful: bool, of: &AtomicUsize) -> Result<Live, String> {
        let past = lock(&t.diary).as_ref().ok_or(GONE)?.past(size)?;
        // Whoever watches hears of it as well if this fails.
        past.moves.iter().for_each(|x| t.follows(&x.user, &x.m));
        let (n, ended) = (past.answers(), past.ended());
        of.store(n, Ordering::Relaxed);
        *t.kept() = Kept::default();
        lock(&t.stand).made = 0;
        let mut l = self.deal(t, &past.start)?;
        l.call(lock(&t.game).clone().unwrap_or_default());
        l.quiet(past.start_ended());
        l.at(Some(past.start.at));
        l.start();
        t.begun(&l);
        let mut marks = vec![l.mark()];
        for (i, x) in past.moves.into_iter().enumerate() {
            if let Some(why) = x.differs(&marks) {
                return Err(format!("{why}; was it played on another version?"));
            }
            if let Some(d) = lock(&t.diary).as_mut().filter(|_| careful && i + BACK >= n) {
                d.doing(i);
            }
            match x.m {
                Move::Watch => drop(lock(&self.users).insert(x.user.clone())),
                Move::Leave if l.player(&x.user).is_some() => drop(lock(&t.gone).insert(x.user.clone())),
                _ => {}
            }
            l.at(x.at);
            if t.keys.is_some() {
                lock(&t.desk).at_lap(x.lap.as_ref());
            }
            lock(&t.stand).making = true;
            l.recalls(x.pace(i, ended));
            x.m.make(&mut l, &x.user);
            let late = l.was_late() && !x.late;
            t.made(l.mark(), l.is_over(), late);
            marks.push(l.mark());
        }
        l.recalls(None);
        Ok(l)
    }
    /// The thread went down with this game. Has it again as it was before.
    fn fell(self: &Arc<Server>, t: &Arc<Table>, live: &mut Option<Live>) {
        *live = None;
        let (at, falls) = {
            let mut s = lock(&t.stand);
            s.falls += 1;
            (std::mem::take(&mut s.making).then_some(s.made), s.falls)
        };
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
                Err(e) => eprintln!("[engine] game {}: {e}", lock(&t.game).as_deref().unwrap_or("")),
            }
        }
        self.give_up(t);
    }
    /// Nothing about that game can be relied on now. The others know nothing of it.
    fn give_up(&self, t: &Arc<Table>) {
        if let Some(d) = lock(&t.diary).take() {
            aside(&d.path, "lost");
        }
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
        listen(on, move |socket| s.clone().serve(socket));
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
        let Some(first) = admit(&mut from, &out, self.config.key.as_deref()) else { return };
        let Some(out) = sender(&out, b"\n") else { return };
        let n = {
            let mut peers = lock(&self.peers);
            let n = self.peer.fetch_add(1, Ordering::SeqCst) + 1;
            peers.push((n, out.clone()));
            n
        };
        for r in first.into_iter().chain(requests(from)) {
            let (id, out) = (r.get("id").cloned().unwrap_or(Value::Null), out.clone());
            let reply = move |r: Result<String, String>| out(replied(&id, r).into_bytes().into());
            if r["op"] == "hello" {
                if r["events"] == false {
                    lock(&self.peers).retain(|p| p.0 != n);
                }
                reply(Ok("{}".into()));
                continue;
            }
            self.handle(n, r, Box::new(reply));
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
                if catch_unwind(AssertUnwindSafe(|| (job.act)(&mut live))).is_err() && catch_unwind(AssertUnwindSafe(|| s.fell(&t, &mut live))).is_err() {
                    *live = None;
                    let _ = catch_unwind(AssertUnwindSafe(|| s.give_up(&t)));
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
        } else if PROMPTS.contains(&method) {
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
    /// Notes what becomes of the game at a table that is about to go, unless that is known already.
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
        lock(&self.tables).remove(&t.id);
        let game = lock(&t.game).clone();
        if let Some(g) = game.filter(|g| lock(&self.games).remove(g).is_some() && t.keys.is_none()) {
            // For routers, which have many clients that know of the game. It is not for its players.
            self.broadcast(.., removed(&g).into());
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
    fn done_with(&self, diary: &std::path::Path) {
        if self.config.keep {
            return aside(diary, "over");
        }
        // There is none if nothing could be written all the while.
        if let Err(e) = std::fs::remove_file(diary).or_else(unless_missing) {
            eprintln!("[engine] {}: {e}", diary.display());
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
                        it.begun(l);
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
        let (m, kind) = if comes { (Move::Watch, "watch") } else { (Move::Leave, "leave") };
        self.make(&t, u.clone(), m, &json!({"kind": kind}));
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
        self.make(&t, u.clone(), Move::Leave, &json!({"kind": "leave"}));
        self.make(&t, u.clone(), Move::Act(intern("CONCEDE"), None), &json!({"kind": "action", "value": "CONCEDE"}));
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
                self.closing.store(r.get("on") != Some(&Value::Bool(false)), Ordering::Relaxed);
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
            return Err("this engine takes no new tables".into());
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
        let t = Table::new(place, rules, seats.len(), computers, r.get("password").and_then(Value::as_str).unwrap_or("").into());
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
        let start = Start {
            rules: t.rules.clone(),
            seats: seats.into_iter().map(|(name, deck, skill)| Seat { name, deck, skill }).collect(),
            seed: self.config.seed.unwrap_or_else(random),
            secret: random() | 1,
            room: self.config.room,
            think: self.config.think,
            at: live::now(),
        };
        let mut l = self.deal(t, &start).inspect_err(|_| t.started.store(false, Ordering::Relaxed))?;
        let id = ids::new(&self.config.name);
        l.call(id.clone());
        t.told.store(self.newest(), Ordering::SeqCst);
        l.at(Some(start.at));
        if let Some(Diaries { dir, .. }) = &self.diaries {
            *lock(&t.diary) = Some(Diary::begin(dir.join(format!("{id}.jsonl")), &t.place(&id), &start));
        }
        // The game has the cards now.
        lock(&t.seats).iter_mut().for_each(|s| s.1 = Deck::default());
        lock(&self.games).insert(id.clone(), t.clone());
        for u in users.iter().filter(|_| t.keys.is_none()) {
            let data = json!({"currentTableId": t.id, "gameId": id, "playerId": l.player(u), "time": 0, "flag": false}).to_string();
            self.callback(t, u, "START_GAME", &data);
        }
        // Whoever finds it here can rely on that everyone was told.
        *lock(&t.game) = Some(id);
        *live = Some(l);
        Ok(())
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
        crate::proto::Status { games: games as u32, seconds_up: up, memory_mb: mb as u32, draining: self.is_closing(), ..Default::default() }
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
    /// not new.
    pub fn table_for(&self, rules: Rules, seats: Vec<Seat>, keys: Keys) -> (Arc<Table>, bool) {
        let new = || ids::new(&self.config.name);
        let place = Place { table: new(), game: String::new(), chat: String::new(), owner: String::new(), watchable: false, keys: Some(keys) };
        let computers = seats.iter().filter(|s| s.skill.is_some()).count();
        let t = Table::new(place, rules, seats.len(), computers, String::new());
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

    /// Writes a move down and makes it, when the game gets to it.
    fn make(self: &Arc<Server>, t: &Arc<Table>, user: String, m: Move, r: &Value) {
        t.follows(&user, &m);
        let mut diary = lock(&t.diary);
        let at = live::now();
        if let Some(d) = &mut *diary {
            let s = lock(&t.stand);
            let mark = s.mark.map(|m| (s.made, m));
            drop(s);
            d.note(&user, r, at, mark.filter(|_| !t.away()));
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
        self.make(&t, u, m, r);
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
            let line = x.asked().cloned().or_else(|| Some(self.message(t, u, "GAME_UPDATE", &x.seen()?)));
            line.into_iter().for_each(|l| self.broadcast(from + 1..=to, l));
        }
        // They can answer once they have the question.
        t.told.store(to, Ordering::SeqCst);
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
    /// Tells a router what has become of a game.
    fn fate(&self, peer: u64, r: &Value, reply: Reply) {
        let (u, id) = match self.user(r).and_then(|u| Ok((u, text(r, "gameId")?))) {
            Ok(x) => x,
            Err(e) => return reply(Err(e)),
        };
        let t = lock(&self.games).get(id).cloned();
        match t {
            Some(t) if t.keys.is_some() || t.is_for(&u).is_err() => reply(Ok(of_fate(fate::CLOSED))),
            Some(t) => self.look(peer, &t, Waiting { since: Instant::now(), user: u, router: true, reply }),
            // Only the engine it was on knows that.
            None if self.elsewhere(id).is_some() => reply(Err(self.none("game", id))),
            None => reply(Ok(of_fate(&self.fate_of(id)))),
        }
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
}
impl Diaries {
    fn hold(dir: &std::path::Path) -> Result<Diaries, String> {
        let e = |e: std::io::Error| format!("{}: {e}", dir.display());
        diary::enclose(dir).map_err(e)?;
        let path = dir.join("lock");
        let last = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let held = diary::create(&path).map_err(e)?;
        match held.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => return Err(format!("another engine of this name is using {}", dir.display())),
            Err(std::fs::TryLockError::Error(x)) => return Err(e(x)),
        }
        // As it was, until the games know how long there was no server.
        if let Some(last) = last {
            held.set_modified(last).map_err(e)?;
        }
        Ok(Diaries { dir: dir.into(), held, down: last.and_then(|t| t.elapsed().ok()).unwrap_or_default(), owed: Default::default() })
    }
    /// The server runs.
    fn beat(&self) {
        let _ = self.held.set_modified(std::time::SystemTime::now());
    }
    /// Writes down what became of the games that are gone, each on a line.
    fn note(&self, fates: &VecDeque<(String, String)>) {
        let (path, new) = (self.dir.join("fates"), self.dir.join("fates.new"));
        let all: String = fates.iter().map(|(game, fate)| format!("{game} {fate}\n")).collect();
        // What was there stays if this cannot be written to its end.
        let r = std::fs::write(&new, all).and_then(|_| std::fs::rename(&new, &path));
        self.owed.store(r.is_err(), Ordering::Relaxed);
        if let Err(e) = r {
            eprintln!("[engine] {}: {e}", path.display());
        }
    }
    fn catch_up(&self, fates: &VecDeque<(String, String)>) {
        if self.owed.load(Ordering::Relaxed) {
            self.note(fates);
        }
    }
    fn fates(&self) -> VecDeque<(String, String)> {
        let all = std::fs::read_to_string(self.dir.join("fates")).unwrap_or_default();
        all.lines().filter_map(|l| l.split_once(' ')).map(|(g, f)| (g.into(), f.into())).collect()
    }
}

/// Says that a game is not here any more.
pub fn removed(game: &str) -> String {
    format!("{{\"event\":\"removed\",\"method\":\"{REMOVED}\",\"objectId\":\"{game}\"}}")
}

/// Moves a diary out of the way, into a directory of this name beside it.
fn aside(diary: &std::path::Path, to: &str) {
    let dir = diary.with_file_name(to);
    let r = diary::enclose(&dir).and_then(|_| std::fs::rename(diary, dir.join(diary.file_name().unwrap_or_default())));
    if let Err(e) = r.or_else(unless_missing) {
        eprintln!("[engine] {}: {e}", diary.display());
    }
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
        assert!(memory().is_none_or(|m| m > 1 << 20));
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
        let mut c = crate::caller::Caller::with(&at, "").unwrap();
        c.ask(proto::Follow { r#as: 1, game: id.clone(), key: "ann's".into(), ..Default::default() }).unwrap();
        go.send(()).unwrap();
        let told = |c: &mut crate::caller::Caller| {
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

    /// A server without cards, with a table where ann and bob play, by the old protocol.
    fn seated() -> (Arc<Server>, Arc<Table>, String) {
        let s = Server::new(Program::new(&[]), Config { threads: 1, ..Default::default() }).unwrap();
        let place = Place { table: ids::new(""), game: ids::new(""), chat: String::new(), owner: "ann".into(), watchable: true, keys: None };
        let game = place.game.clone();
        let mut t = Table::new(place, Rules::commander(2), 2, 0, String::new());
        t.seats = Mutex::new(["ann", "bob"].map(|u| (u.into(), Deck::default(), None)).into());
        t.started = AtomicBool::new(true);
        let t = Arc::new(t);
        *lock(&t.game) = Some(game.clone());
        lock(&s.tables).insert(t.id.clone(), t.clone());
        lock(&s.games).insert(game.clone(), t.clone());
        lock(&s.users).extend(["ann", "bob", "eve"].map(String::from));
        (s, t, game)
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
    fn fate_for(s: &Server, user: &str, game: &str) -> String {
        let (said, done) = channel();
        s.fate(0, &json!({"user": user, "gameId": game}), Box::new(move |r| said.send(r).unwrap()));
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
        for u in ["ann", "eve"] {
            looks_on(&s, "stopWatching", u, &t);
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
        lock(&said).clear();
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
        let fates = |s: &Server, of: &[&String]| of.iter().map(|g| fate_for(s, "ann", g)).collect::<Vec<_>>();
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
        // played for days.
        let [lost, old] = [0, 48].map(|hours| {
            let place = place(true);
            let path = dir.join("engine").join(format!("{}.jsonl", place.game));
            Diary::begin(path.clone(), &place, &Start { rules: Rules::commander(2), seats: vec![], seed: 1, secret: 1, room: 5, think: 0, at: 7 });
            diary::touched(&path, std::time::SystemTime::now() - Duration::from_secs(hours * 3600));
            place.game
        });
        // One more goes while nothing can be written, which is made up for.
        let (more, new) = (ids::new(""), dir.join("engine/fates.new"));
        std::fs::create_dir(&new).unwrap();
        s.became(&more, fate::REMOVED);
        std::fs::remove_dir(&new).unwrap();
        s.diaries.as_ref().unwrap().catch_up(&lock(&s.fates));
        drop(s);
        // It went down while it was writing.
        std::fs::write(&new, "").unwrap();
        let s = start();
        for _ in (0..1000).take_while(|_| !lock(&s.games).is_empty()) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(fates(&s, &[&removed, &left, &more, &old, &lost, &on]), [fate::REMOVED, fate::DROPPED, fate::REMOVED, fate::DROPPED, fate::LOST, fate::LOST]);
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
            for (user, m, kind) in [("max", Move::Watch, "watch"), ("eve", Move::Watch, "watch"), ("max", Move::Leave, "leave")] {
                s.make(&t, user.into(), m, &json!({"kind": kind}));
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
                let n = lock(&heard_by_then).len();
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
            let by_old = std::mem::take(&mut *lock(&said)).into_iter().map(|e| format!("{} {} {}", e["user"], e["method"], e["data"]["message"]));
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
    fn only_one_server_has_the_diaries() {
        let dir = std::env::temp_dir().join(format!("engine-{}", std::process::id()));
        let one = Diaries::hold(&dir).unwrap();
        assert!(Diaries::hold(&dir).map(|_| ()).unwrap_err().starts_with("another engine"));
        drop(one);
        std::fs::write(dir.join("g.jsonl"), "x").unwrap();
        aside(&dir.join("g.jsonl"), "lost");
        assert!(dir.join("lost/g.jsonl").exists() && Diaries::hold(&dir).is_ok());
        // One that is stopped before it has looked at the games leaves the next one to find them.
        let two = Duration::from_secs(48 * 3600);
        diary::touched(&dir.join("lock"), std::time::SystemTime::now() - two);
        assert!(Diaries::hold(&dir).unwrap().down >= two && Diaries::hold(&dir).unwrap().down >= two);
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
