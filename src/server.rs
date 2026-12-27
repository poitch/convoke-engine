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
use crate::squash::{squash, unsquash};
use crate::desk::{lock, Desk};
use crate::diary::{self, Diary, Keys, Move, Place, Start};
use crate::door;
use crate::game::{self, Deck, Line, Rules, Seat};
use crate::ids::{self, random};
use crate::java::sym::intern;
use crate::live::{self, Live};
use crate::vm::program::Program;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::net::{TcpListener, TcpStream};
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
const COMING: &str = "this game is coming back after the server went down; try again in a moment";
/// The questions, and the two messages that say there is none.
const PROMPTS: &[&str] = &[
    "GAME_ASK", "GAME_TARGET", "GAME_SELECT", "GAME_CHOOSE_ABILITY", "GAME_CHOOSE_PILE", "GAME_CHOOSE_CHOICE", "GAME_PLAY_MANA", "GAME_PLAY_XMANA",
    "GAME_GET_AMOUNT", "GAME_GET_MULTI_AMOUNT", "GAME_UPDATE_AND_INFORM", "GAME_OVER",
];
/// What a player may do besides answering.
const ACTIONS: &[&str] = &[
    "PASS_PRIORITY_UNTIL_MY_NEXT_TURN", "PASS_PRIORITY_UNTIL_TURN_END_STEP", "PASS_PRIORITY_UNTIL_NEXT_MAIN_PHASE", "PASS_PRIORITY_UNTIL_NEXT_TURN",
    "PASS_PRIORITY_UNTIL_NEXT_TURN_SKIP_STACK", "PASS_PRIORITY_UNTIL_STACK_RESOLVED", "PASS_PRIORITY_UNTIL_END_STEP_BEFORE_MY_NEXT_TURN", "PASS_PRIORITY_CANCEL_ALL_ACTIONS",
    "TRIGGER_AUTO_ORDER_ABILITY_FIRST", "TRIGGER_AUTO_ORDER_NAME_FIRST", "TRIGGER_AUTO_ORDER_ABILITY_LAST", "TRIGGER_AUTO_ORDER_NAME_LAST", "TRIGGER_AUTO_ORDER_RESET_ALL",
    "UNDO", "CONCEDE", "MANA_AUTO_PAYMENT_ON", "MANA_AUTO_PAYMENT_OFF", "MANA_AUTO_PAYMENT_RESTRICTED_ON", "MANA_AUTO_PAYMENT_RESTRICTED_OFF",
    "USE_FIRST_MANA_ABILITY_ON", "USE_FIRST_MANA_ABILITY_OFF", "RESET_AUTO_SELECT_REPLACEMENT_EFFECTS", "REQUEST_AUTO_ANSWER_ID_YES", "REQUEST_AUTO_ANSWER_ID_NO",
    "REQUEST_AUTO_ANSWER_TEXT_YES", "REQUEST_AUTO_ANSWER_TEXT_NO", "REQUEST_AUTO_ANSWER_RESET_ALL", "HOLD_PRIORITY", "UNHOLD_PRIORITY",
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
    view: Option<Arc<str>>,
    prompt: Option<Arc<str>>,
}

/// What a returning client is sent.
#[derive(Default)]
struct Kept {
    shown: HashMap<String, Shown>,
    log: VecDeque<Arc<str>>,
    /// All of that written small, while the game sleeps.
    small: Option<Box<[u8]>>,
}
impl Kept {
    fn close(&mut self) {
        if self.small.is_some() {
            return;
        }
        let mut all = vec![];
        let mut put = |x: Option<&str>| {
            all.extend(x.map_or(u32::MAX, |x| x.len() as u32).to_le_bytes());
            all.extend(x.unwrap_or("").as_bytes());
        };
        // Views next to views, so that each is written as what is new since the one before.
        self.shown.keys().for_each(|u| put(Some(u)));
        put(None);
        self.shown.values().for_each(|x| {
            put(x.view.as_deref());
            put(x.prompt.as_deref());
        });
        self.log.iter().for_each(|l| put(Some(l)));
        *self = Kept { small: Some(squash(&all)), ..Default::default() };
    }
    fn open(&mut self) -> &mut Kept {
        let Some(z) = self.small.take() else { return self };
        let all = unsquash(&z);
        let mut b = &all[..];
        let mut next = || {
            let (n, rest) = b.split_first_chunk::<4>()?;
            let n = u32::from_le_bytes(*n);
            let (x, rest) = rest.split_at(if n == u32::MAX { 0 } else { n as usize });
            b = rest;
            Some((n != u32::MAX).then(|| Arc::<str>::from(std::str::from_utf8(x).unwrap())))
        };
        let users: Vec<Arc<str>> = std::iter::from_fn(|| next().unwrap()).collect();
        self.shown = users.iter().map(|u| (u.to_string(), Shown { view: next().unwrap(), prompt: next().unwrap() })).collect();
        self.log = std::iter::from_fn(next).flatten().collect();
        self
    }
}

#[derive(Default)]
struct Inbox {
    jobs: VecDeque<Box<dyn FnOnce(&mut Option<Live>) + Send>>,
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

/// Someone who wants to see a game that is not back yet.
struct Waiting {
    since: Instant,
    user: String,
    reply: Reply,
}

/// What was left of a game when the server went down.
struct Left {
    size: u64,
    last: std::time::SystemTime,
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
    /// Counts how often the game was taken back. A move sent before that is not for what is there now.
    era: AtomicU64,
    /// The game is being made again, and nobody can do anything in it.
    away: AtomicBool,
    left: Mutex<Option<Left>>,
    waiting: Mutex<Vec<Waiting>>,
    /// Connections with a higher number have not been shown the game, as they came after it began
    /// or came back. What they send may answer a question from before.
    told: AtomicU64,
    over: AtomicBool,
    inbox: Mutex<Inbox>,
    kept: Mutex<Kept>,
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
            era: Default::default(),
            away: Default::default(),
            left: Default::default(),
            waiting: Default::default(),
            told: Default::default(),
            over: Default::default(),
            inbox: Default::default(),
            kept: Default::default(),
            gone: Default::default(),
            touched: Mutex::new(Instant::now()),
        }
    }
    fn place(&self, game: &str) -> Place {
        Place { table: self.id.clone(), game: game.into(), chat: self.chat.clone(), owner: self.owner.clone(), watchable: self.watchable, keys: self.keys.clone() }
    }
    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn away(&self) -> bool {
        self.away.load(Ordering::SeqCst)
    }
    /// Notes where the game is after this many moves.
    pub fn stands(&self, l: &Live, made: usize) {
        self.stand_at(made, l.mark(), l.over);
    }
    fn stand_at(&self, made: usize, mark: u32, over: bool) {
        let mut s = self.stand.lock().unwrap();
        (s.made, s.mark, s.making) = (made, Some(mark), false);
        self.over.store(over, Ordering::Relaxed);
    }
    pub fn unfollow(&self, peer: u64, game: u32) {
        lock(&self.desk).unfollow(peer, game);
    }
}

/// Writes down the moves of a game that is played by the new protocol. They are made of what the
/// players choose, on the way, so nobody else knows of them.
struct Scribe(Weak<Table>);
impl live::Scribe for Scribe {
    fn before(&self, user: &str, m: &Value, at: u64) {
        let Some(t) = self.0.upgrade() else { return };
        let diary = t.diary.lock().unwrap();
        let mut s = t.stand.lock().unwrap();
        if let Some(d) = &*diary {
            d.note(user, m, at, s.mark.map(|m| (s.made, m)));
        }
        s.making = true;
        drop((s, diary));
        if let Ok(m) = Move::read(m) {
            trip(&m);
        }
    }
    fn after(&self, mark: u32, over: bool) {
        if let Some(t) = self.0.upgrade() {
            let made = t.stand.lock().unwrap().made + 1;
            t.stand_at(made, mark, over);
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
        let mut seen = self.seen.lock().unwrap();
        seen.push_back([now, self.spent.load(Ordering::Relaxed) + on, self.waited.swap(0, Ordering::Relaxed), self.slowest.swap(0, Ordering::Relaxed)]);
        if seen.len() > SEEN {
            seen.pop_front();
        }
    }
    /// How busy the threads were lately, from 0 to 1, and the longest wait and move in milliseconds.
    fn lately(&self) -> (f64, f64, f64) {
        let seen = self.seen.lock().unwrap();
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
    /// Where this engine's diaries are, and the hold it has on them.
    diaries: Option<(PathBuf, std::fs::File)>,
    returning: Mutex<Returning>,
    peers: Mutex<Vec<(u64, Sender<Arc<str>>)>>,
    /// The number of the last connection.
    peer: AtomicU64,
    /// No new tables are taken, so that this engine can be stopped when the last game is over.
    closing: AtomicBool,
    users: Mutex<HashSet<String>>,
    tables: Mutex<HashMap<String, Arc<Table>>>,
    /// Which table a game is at.
    games: Mutex<HashMap<String, Arc<Table>>>,
    messages: AtomicU64,
    room: String,
}

fn quoted(t: &str) -> String {
    let mut out = String::new();
    crate::json::text(t, &mut out);
    out
}

fn text<'a>(r: &'a Value, key: &str) -> Result<&'a str, String> {
    r.get(key).and_then(Value::as_str).ok_or_else(|| format!("missing {key}"))
}
fn number(r: &Value, key: &str) -> Option<i64> {
    r.get(key).and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
}

/// A deck as convoke sends it, and the names in it that no card has.
fn deck(p: &Program, d: &Value) -> Result<(Deck, Vec<String>), String> {
    let mut missing = vec![];
    let mut read = |key: &str| -> Result<Vec<Line>, String> {
        let mut out = vec![];
        for c in d.get(key).and_then(Value::as_array).into_iter().flatten() {
            let some = |k: &str| c.get(k).and_then(Value::as_str).filter(|x| !x.is_empty()).map(str::to_string);
            let l = Line { count: number(c, "amount").unwrap_or(1).clamp(0, 500) as u32, name: text(c, "name")?.to_string(), set: some("set").map(|s| s.to_uppercase()), number: some("number") };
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
        let diaries = config.diary.as_ref().map(|d| hold(&d.join(if config.name.is_empty() { "engine".into() } else { format!("engine-{}", config.name) }))).transpose()?;
        let (tx, rx) = channel::<(u64, Job)>();
        let rx = Arc::new(Mutex::new(rx));
        let work = Arc::new(Work::new(config.threads));
        for i in 0..config.threads {
            let (rx, work): (Arc<Mutex<Receiver<(u64, Job)>>>, _) = (rx.clone(), work.clone());
            // Cards call each other deeply. The stack is only paid for where it is used.
            let run = move || loop {
                let job = rx.lock().unwrap().recv();
                let Ok((asked, job)) = job else { return };
                work.does(i, asked, job);
            };
            std::thread::Builder::new().name(format!("game-{i}")).stack_size(512 << 20).spawn(run).unwrap();
        }
        let s = Server {
            prog, config, work, line: Mutex::new(tx), diaries, returning: Default::default(), peers: Default::default(), peer: Default::default(), users: Default::default(),
            tables: Default::default(), games: Default::default(), room: ids::new(""),
            closing: AtomicBool::new(false),
            // Still going up after a restart, as clients tell questions apart by it.
            messages: AtomicU64::new(live::now() * 1_000_000),
        };
        let s = Arc::new(s);
        s.find();
        let weak = Arc::downgrade(&s);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(500));
            let Some(s) = weak.upgrade() else { return };
            s.work.look();
            let all: Vec<Arc<Table>> = s.tables.lock().unwrap().values().cloned().collect();
            for t in all {
                let still = t.touched.lock().unwrap().elapsed();
                if t.away() {
                    let mut w = t.waiting.lock().unwrap();
                    let late = w.iter().take_while(|w| w.since.elapsed() >= PATIENCE).count();
                    w.drain(..late).for_each(|w| (w.reply)(Ok("{\"view\":null,\"prompt\":null,\"log\":[]}".into())));
                } else if still > s.config.idle || still > AFTER && t.over.load(Ordering::Relaxed) {
                    s.drop_table(&t);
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
        let Some((dir, _)) = &self.diaries else { return };
        let mut found = vec![];
        for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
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
            let age = l.last.elapsed().unwrap_or_default();
            if age > self.config.idle {
                self.done_with(&path);
                continue;
            }
            // Twice is no accident. The second time says which move it was.
            let cut = l.tries > 1;
            if cut && l.doing.is_none_or(|i| i == 0 || Diary(path.clone()).cut(i).is_err()) {
                lost("the server went down whenever it was made again");
                continue;
            }
            found.push((path, l, age, cut));
        }
        // What was touched last is most likely waited for.
        found.sort_by_key(|f| f.2);
        for (path, l, age, cut) in found {
            let computers = l.start.seats.iter().filter(|s| s.skill.is_some()).count();
            let mut t = Table::new(l.place.clone(), l.start.rules, l.start.seats.len(), computers, String::new());
            let size = if cut { std::fs::metadata(&path).map_or(0, |m| m.len()) } else { l.size };
            let careful = l.tries == 1;
            t.started = AtomicBool::new(true);
            t.game = Mutex::new(Some(l.place.game.clone()));
            t.diary = Mutex::new(Some(Diary(path)));
            t.away = AtomicBool::new(true);
            t.left = Mutex::new(Some(Left { size, last: l.last, careful }));
            t.told = AtomicU64::new(0);
            t.inbox.lock().unwrap().busy = true;
            t.touched = Mutex::new(Instant::now().checked_sub(age).unwrap_or_else(Instant::now));
            if l.place.keys.is_none() {
                self.users.lock().unwrap().extend(l.start.seats.iter().filter(|s| s.skill.is_none()).map(|s| s.name.clone()));
            }
            t.seats = Mutex::new(l.start.seats.into_iter().map(|s| (s.name, Deck::default(), s.skill)).collect());
            let t = Arc::new(t);
            self.tables.lock().unwrap().insert(t.id.clone(), t.clone());
            self.games.lock().unwrap().insert(l.place.game, t.clone());
            let mut r = self.returning.lock().unwrap();
            if careful { r.suspects.push_back(t) } else { r.ready.push_back(t) }
        }
        // One thread is left for games that begin.
        (1..self.config.threads.max(2)).for_each(|_| self.bring_back());
    }
    /// How many games are not back yet.
    pub fn returning(&self) -> usize {
        self.tables.lock().unwrap().values().filter(|t| t.away()).count()
    }
    /// Has a thread bring back the next game, and then the one after.
    fn bring_back(self: &Arc<Server>) {
        let s = self.clone();
        self.later(Box::new(move || {
            let mut r = s.returning.lock().unwrap();
            let next = r.ready.pop_front().or_else(|| if r.busy == 0 { r.suspects.pop_front() } else { None });
            let Some(t) = next else { return };
            r.busy += 1;
            drop(r);
            s.restore(&t);
            s.returning.lock().unwrap().busy -= 1;
            s.bring_back();
        }));
    }
    fn restore(self: &Arc<Server>, t: &Arc<Table>) {
        let left = t.left.lock().unwrap().take().unwrap();
        // The diary is gone if the table was removed in the meantime.
        let note = |f: &dyn Fn(&Diary)| if let Some(d) = &*t.diary.lock().unwrap() { f(d) };
        note(&|d| d.again());
        let mut live = t.live.lock().unwrap_or_else(|e| e.into_inner());
        match self.again(t, Some(left.size), left.careful) {
            Ok(l) => {
                self.returned(t, live.insert(l));
                // As if nothing had happened, or a game that everybody has left would never end.
                note(&|d| {
                    d.back();
                    let _ = std::fs::OpenOptions::new().append(true).open(&d.0).and_then(|f| f.set_modified(left.last));
                });
            }
            Err(e) => {
                eprintln!("[engine] game {} is lost: {e}", t.game.lock().unwrap().as_deref().unwrap_or(""));
                self.lost(t);
            }
        }
        drop(live);
        self.go_on(t);
    }
    /// The number of the last connection so far. Later ones have missed what is sent now.
    fn newest(&self) -> u64 {
        let _all = self.peers.lock().unwrap();
        self.peer.load(Ordering::SeqCst)
    }
    /// Shows everyone a game that is back.
    fn returned(&self, t: &Table, l: &mut Live) {
        t.told.store(self.newest(), Ordering::SeqCst);
        // From here on, what the game sends goes out.
        t.away.store(false, Ordering::SeqCst);
        if l.over {
            // There is still time to hear how it ended.
            *t.touched.lock().unwrap() = Instant::now();
        }
        l.loud();
        for w in std::mem::take(&mut *t.waiting.lock().unwrap()) {
            (w.reply)(self.shown(t, &w.user));
        }
    }
    fn lost(&self, t: &Arc<Table>) {
        if let Some(d) = t.diary.lock().unwrap().take() {
            aside(&d.0, "lost");
        }
        t.away.store(false, Ordering::SeqCst);
        for w in std::mem::take(&mut *t.waiting.lock().unwrap()) {
            (w.reply)(Err("this game could not be brought back".into()));
        }
        self.stopped(t, "This game could not be brought back after the server went down");
        self.drop_table(t);
    }
    fn stopped(&self, t: &Table, why: &str) {
        t.over.store(true, Ordering::Relaxed);
        if t.keys.is_some() {
            return lock(&t.desk).gone(why);
        }
        let seats = t.seats.lock().unwrap().clone();
        let data = json!({"message": why}).to_string();
        seats.iter().filter(|x| x.2.is_none()).for_each(|x| self.callback(t, &x.0, "GAME_OVER", &data));
    }
    /// Makes a game again from its diary, or its first `size` bytes, leaving out what the engine
    /// cannot do.
    fn again(self: &Arc<Server>, t: &Arc<Table>, mut size: Option<u64>, careful: bool) -> Result<Live, String> {
        t.away.store(true, Ordering::SeqCst);
        loop {
            let of = AtomicUsize::new(0);
            if let Ok(r) = catch_unwind(AssertUnwindSafe(|| self.remake(t, size, careful, &of))) {
                return r;
            }
            let (at, falls) = {
                let mut s = t.stand.lock().unwrap();
                s.falls += 1;
                (s.made, s.falls)
            };
            if falls >= FALLS || at + BACK < of.into_inner() {
                return Err(format!("the engine fails at move {}", at + 1));
            }
            self.take_back(t, Some(at));
            size = None;
        }
    }
    /// Forgets the moves from this one on, and any still in line.
    fn take_back(&self, t: &Table, from: Option<usize>) {
        let d = t.diary.lock().unwrap();
        t.era.fetch_add(1, Ordering::SeqCst);
        if let (Some(d), Some(from)) = (&*d, from) {
            if let Err(e) = d.cut(from) {
                eprintln!("[engine] {}: {e}", d.0.display());
            }
        }
    }
    fn remake(self: &Arc<Server>, t: &Arc<Table>, size: Option<u64>, careful: bool, of: &AtomicUsize) -> Result<Live, String> {
        let path = t.diary.lock().unwrap().as_ref().map(|d| d.0.clone()).ok_or("its table is gone")?;
        let past = diary::read(&path, size)?;
        let n = past.moves.len();
        of.store(n, Ordering::Relaxed);
        *t.kept() = Kept::default();
        t.stand.lock().unwrap().made = 0;
        let mut l = self.deal(t, &past.start)?;
        l.name = t.game.lock().unwrap().clone().unwrap_or_default();
        l.quiet();
        l.at(Some(past.start.at));
        l.start();
        t.stands(&l, 0);
        let mut marks = vec![l.mark()];
        for (i, x) in past.moves.into_iter().enumerate() {
            if let Some((after, _)) = x.mark.filter(|m| marks.get(m.0).is_some_and(|was| *was != m.1)) {
                return Err(format!("it comes out differently after move {after} of {n}; was it played on another version?"));
            }
            if careful && i + BACK >= n {
                Diary(path.clone()).doing(i);
            }
            match x.m {
                Move::Watch => drop(self.users.lock().unwrap().insert(x.user.clone())),
                Move::Leave if l.player(&x.user).is_some() => drop(t.gone.lock().unwrap().insert(x.user.clone())),
                _ => {}
            }
            l.at(x.at);
            if t.keys.is_some() {
                lock(&t.desk).at_lap(x.lap.as_ref());
            }
            t.stand.lock().unwrap().making = true;
            trip(&x.m);
            x.m.make(&mut l, &x.user);
            t.stands(&l, i + 1);
            marks.push(l.mark());
        }
        Ok(l)
    }
    /// The thread went down with this game. Has it again as it was before.
    fn fell(self: &Arc<Server>, t: &Arc<Table>, live: &mut Option<Live>) {
        *live = None;
        let (at, falls) = {
            let mut s = t.stand.lock().unwrap();
            s.falls += 1;
            (std::mem::take(&mut s.making).then_some(s.made), s.falls)
        };
        if t.diary.lock().unwrap().is_some() && falls < FALLS {
            self.take_back(t, at);
            match self.again(t, None, false) {
                Ok(l) => {
                    let data = quoted("The rules engine could not carry that out");
                    let l = live.insert(l);
                    self.returned(t, l);
                    if t.keys.is_some() {
                        return l.sorry("The rules engine could not carry that out");
                    }
                    t.seats.lock().unwrap().clone().iter().filter(|x| x.2.is_none()).for_each(|x| self.callback(t, &x.0, "GAME_ERROR", &data));
                    return;
                }
                Err(e) => eprintln!("[engine] game {}: {e}", t.game.lock().unwrap().as_deref().unwrap_or("")),
            }
        }
        // Nothing about that game can be relied on now. The others know nothing of it.
        if let Some(d) = t.diary.lock().unwrap().take() {
            aside(&d.0, "lost");
        }
        t.away.store(false, Ordering::SeqCst);
        self.stopped(t, "Game stopped by an error in the rules engine");
        for w in std::mem::take(&mut *t.waiting.lock().unwrap()) {
            (w.reply)(self.shown(t, &w.user));
        }
    }

    pub fn listen(self: &Arc<Server>, on: TcpListener) {
        for socket in on.incoming().flatten() {
            let s = self.clone();
            std::thread::spawn(move || s.serve(socket));
        }
    }
    fn serve(self: Arc<Server>, socket: TcpStream) {
        let _ = socket.set_nodelay(true);
        let Ok(mut out) = socket.try_clone() else { return };
        let mut from = BufReader::new(socket);
        match door::speaks(&mut from, &out) {
            Some(true) => return door::serve(self, from, out),
            Some(false) => {}
            None => return,
        }
        let mut first = None;
        if let Some(key) = &self.config.key {
            // Until it has said the key it gets nothing, and not much is read of what it says.
            let mut l = String::new();
            let _ = out.set_read_timeout(Some(Duration::from_secs(10)));
            let _ = (&mut from).take(4096).read_line(&mut l);
            let _ = out.set_read_timeout(None);
            let r = serde_json::from_str::<Value>(&l).unwrap_or_default();
            if r["op"] != "hello" || !same(r["key"].as_str().unwrap_or(""), key) {
                let _ = out.write_all(format!("{{\"id\":{},\"ok\":false,\"error\":\"this engine wants its key first\"}}\n", r["id"]).as_bytes());
                return;
            }
            first = Some(Ok(l));
        }
        let (tx, rx) = channel::<Arc<str>>();
        let n = {
            let mut peers = self.peers.lock().unwrap();
            let n = self.peer.fetch_add(1, Ordering::SeqCst) + 1;
            peers.push((n, tx.clone()));
            n
        };
        std::thread::spawn(move || {
            let mut w = BufWriter::with_capacity(1 << 16, out);
            while let Ok(l) = rx.recv() {
                let mut next = Some(l);
                // Whatever has gathered goes out together.
                while let Some(l) = next {
                    if w.write_all(l.as_bytes()).and_then(|_| w.write_all(b"\n")).is_err() {
                        return;
                    }
                    next = rx.try_recv().ok();
                }
                if w.flush().is_err() {
                    return;
                }
            }
        });
        for l in first.into_iter().chain(from.lines()) {
            let Ok(l) = l else { break };
            if l.trim().is_empty() {
                continue;
            }
            let Ok(r) = serde_json::from_str::<Value>(&l) else { continue };
            let (id, tx) = (r.get("id").cloned().unwrap_or(Value::Null), tx.clone());
            let reply = move |res: Result<String, String>| {
                let _ = tx.send(match res {
                    Ok(v) => format!("{{\"id\":{id},\"result\":{v},\"ok\":true}}").into(),
                    Err(e) => format!("{{\"id\":{id},\"ok\":false,\"error\":{}}}", quoted(&e)).into(),
                });
            };
            if r["op"] == "hello" {
                if r["events"] == false {
                    self.peers.lock().unwrap().retain(|p| p.0 != n);
                }
                reply(Ok("{}".into()));
                continue;
            }
            self.handle(n, r, Box::new(reply));
        }
        self.peers.lock().unwrap().retain(|p| p.0 != n);
    }

    pub fn later(&self, job: Job) {
        self.work.queued.fetch_add(1, Ordering::Relaxed);
        let _ = self.line.lock().unwrap().send((self.work.now(), job));
    }
    /// Jobs of one table are done one at a time and in order, on whichever thread is free.
    pub fn at(self: &Arc<Server>, t: &Arc<Table>, job: impl FnOnce(&mut Option<Live>) + Send + 'static) {
        *t.touched.lock().unwrap() = Instant::now();
        let mut inbox = t.inbox.lock().unwrap();
        inbox.asleep = false;
        inbox.jobs.push_back(Box::new(|live| {
            if let Some(l) = live {
                l.wake();
            }
            job(live);
        }));
        if !std::mem::replace(&mut inbox.busy, true) {
            self.turn(t);
        }
    }
    /// Writes a game that nothing is happening in down as bytes.
    fn doze(self: &Arc<Server>, t: &Arc<Table>) {
        let mut inbox = t.inbox.lock().unwrap();
        if inbox.busy || std::mem::replace(&mut inbox.asleep, true) {
            return;
        }
        inbox.busy = true;
        let it = t.clone();
        inbox.jobs.push_back(Box::new(move |live| {
            if let Some(l) = live {
                l.sleep();
            }
            it.kept().close();
        }));
        self.turn(t);
    }
    fn turn(self: &Arc<Server>, t: &Arc<Table>) {
        let (s, t) = (self.clone(), t.clone());
        self.later(Box::new(move || {
            let job = t.inbox.lock().unwrap().jobs.pop_front();
            if let Some(job) = job {
                let mut live = t.live.lock().unwrap_or_else(|e| e.into_inner());
                live.iter_mut().for_each(Live::begins);
                if catch_unwind(AssertUnwindSafe(|| job(&mut live))).is_err() {
                    s.fell(&t, &mut live);
                }
                if live.as_ref().is_some_and(Live::has_more) {
                    t.inbox.lock().unwrap().jobs.push_back(Box::new(|live| live.iter_mut().for_each(Live::carry_on)));
                }
            }
            s.go_on(&t);
        }));
    }
    /// One job, then back in line, so that a busy game does not hold up the others.
    fn go_on(self: &Arc<Server>, t: &Arc<Table>) {
        let mut inbox = t.inbox.lock().unwrap();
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

    fn broadcast(&self, line: Arc<str>) {
        self.peers.lock().unwrap().retain(|p| p.1.send(line.clone()).is_ok());
    }
    /// Sends one user a message of XMage's, and keeps what a returning client will need.
    fn callback(&self, t: &Table, user: &str, method: &str, data: &str) {
        let n = self.messages.fetch_add(1, Ordering::Relaxed);
        let game = t.game.lock().unwrap().clone().unwrap_or_default();
        let (object, more) = match method {
            "CHATMESSAGE" => (t.chat.as_str(), format!(",\"gameId\":\"{game}\"")),
            "START_GAME" | "JOINED_TABLE" => (t.id.as_str(), String::new()),
            _ => (game.as_str(), String::new()),
        };
        let line: Arc<str> = format!("{{\"event\":\"callback\",\"user\":{},\"method\":\"{method}\",\"objectId\":\"{object}\",\"messageId\":{n},\"data\":{data}{more}}}", quoted(user)).into();
        let mut kept = t.kept();
        let mine = kept.open().shown.entry(user.to_string()).or_default();
        if matches!(method, "GAME_INIT" | "GAME_UPDATE") {
            mine.view = Some(data.into());
        } else if PROMPTS.contains(&method) {
            mine.prompt = Some(line.clone());
            // The view came with the question, so the question is where it is read from.
            mine.view = None;
        }
        drop(kept);
        self.broadcast(line);
    }

    /// Says that there is no such table or game, and where it would be.
    pub fn none(&self, what: &str, id: &str) -> String {
        match ids::engine(id).filter(|n| *n != self.config.name) {
            Some(n) => format!("{what} {id} is on {}, and this is {}", ids::called(n), ids::called(&self.config.name)),
            None => format!("no {what} {id}"),
        }
    }
    fn table(&self, r: &Value) -> Result<Arc<Table>, String> {
        let id = text(r, "tableId")?;
        self.tables.lock().unwrap().get(id).filter(|t| t.keys.is_none()).cloned().ok_or_else(|| self.none("table", id))
    }
    fn game(&self, r: &Value) -> Result<Arc<Table>, String> {
        let id = text(r, "gameId")?;
        self.games.lock().unwrap().get(id).filter(|t| t.keys.is_none()).cloned().ok_or_else(|| self.none("game", id))
    }
    fn user(&self, r: &Value) -> Result<String, String> {
        let u = text(r, "user")?;
        if self.users.lock().unwrap().contains(u) { Ok(u.into()) } else { Err(format!("not logged in: {u}")) }
    }
    pub fn drop_table(&self, t: &Arc<Table>) {
        self.tables.lock().unwrap().remove(&t.id);
        if let Some(g) = t.game.lock().unwrap().as_ref() {
            self.games.lock().unwrap().remove(g);
        }
        if t.keys.is_some() && !t.over.load(Ordering::Relaxed) && t.touched.lock().unwrap().elapsed() > self.config.idle {
            lock(&t.desk).gone("Nobody has played this game for a long time");
        }
        if let Some(d) = t.diary.lock().unwrap().take() {
            self.done_with(&d.0);
        }
    }
    fn done_with(&self, diary: &std::path::Path) {
        if self.config.keep {
            aside(diary, "over");
        } else if let Err(e) = std::fs::remove_file(diary) {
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
                let t = match self.user(&r).and_then(|_| self.table(&r)) {
                    Ok(t) => t,
                    Err(e) => return reply(Err(e)),
                };
                let (s, it) = (self.clone(), t.clone());
                self.at(&t, move |live| match s.start(&it, live) {
                    Ok(()) => {
                        reply(Ok("{\"done\":true}".into()));
                        let l = live.as_mut().unwrap();
                        l.start();
                        l.at(None);
                        it.stands(l, 0);
                    }
                    Err(e) => reply(Ok(json!({"done": false, "error": e}).to_string())),
                });
            }
            "snapshot" => self.snapshot(peer, &r, reply),
            "send" => reply(self.send(peer, &r).map(|v| v.to_string())),
            _ => reply(self.dispatch(&op, &r).map(|v| v.to_string())),
        }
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
                self.users.lock().unwrap().insert(u.into());
                Ok(json!({"user": u, "roomId": self.room}))
            }
            "logout" => {
                self.users.lock().unwrap().remove(text(r, "user")?);
                Ok(json!({}))
            }
            "gameTypes" => {
                self.user(r)?;
                let games: Vec<Value> = game::GAMES.iter().map(|g| json!({"name": g.0, "minPlayers": g.2, "maxPlayers": g.3})).collect();
                Ok(json!({"gameTypes": games, "deckTypes": game::DECKS.iter().map(|d| d.0).collect::<Vec<_>>()}))
            }
            "createTable" => self.create(r),
            "leaveTable" => {
                let (u, t) = (self.user(r)?, self.table(r)?);
                if !t.started.load(Ordering::Relaxed) {
                    t.seats.lock().unwrap().retain(|s| s.0 != u);
                    return done();
                }
                let (who, it, s) = (u.clone(), t.clone(), self.clone());
                self.make(&t, u.clone(), Move::Leave, &json!({"kind": "leave"}));
                self.make(&t, u, Move::Act(intern("CONCEDE"), None), &json!({"kind": "action", "value": "CONCEDE"}));
                self.at(&t, move |live| {
                    let mut gone = it.gone.lock().unwrap();
                    gone.insert(who);
                    if live.as_ref().is_none_or(|l| l.over) && it.seats.lock().unwrap().iter().all(|x| x.2.is_some() || gone.contains(&x.0)) {
                        *live = None;
                        s.drop_table(&it);
                    }
                });
                done()
            }
            "removeTable" => {
                let (u, t) = (self.user(r)?, self.table(r)?);
                if t.owner != u {
                    return Ok(json!({"done": false, "error": "only the owner of a table can remove it"}));
                }
                self.drop_table(&t);
                self.at(&t, |live| *live = None);
                done()
            }
            "watch" | "stopWatching" => {
                let (u, t) = (self.user(r)?, self.game(r)?);
                if !t.watchable {
                    return Ok(json!({"done": false, "error": "this game is not open to spectators"}));
                }
                if t.away() {
                    return Ok(json!({"done": false, "error": COMING}));
                }
                // A player has a seat to leave, which is something else.
                if op == "stopWatching" && t.seats.lock().unwrap().iter().any(|s| s.0 == u) {
                    return done();
                }
                let (m, kind) = if op == "watch" { (Move::Watch, "watch") } else { (Move::Leave, "leave") };
                self.make(&t, u, m, &json!({"kind": kind}));
                done()
            }
            "chat" => {
                let (u, t, m) = (self.user(r)?, self.game(r)?, text(r, "message")?.to_string());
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
        let all: Vec<Arc<Table>> = self.tables.lock().unwrap().values().cloned().collect();
        let on: Vec<&Arc<Table>> = all.iter().filter(|t| t.game.lock().unwrap().is_some() && !t.over.load(Ordering::Relaxed)).collect();
        let (load, waited, slowest) = self.work.lately();
        json!({
            "name": self.config.name,
            "closing": self.closing.load(Ordering::Relaxed),
            "version": env!("CARGO_PKG_VERSION"),
            "cards": self.prog.data.cards().by_name.len(),
            "uptime": self.work.began.elapsed().as_secs(),
            "tables": all.len(),
            "games": on.len(),
            "asleep": on.iter().filter(|t| t.inbox.lock().unwrap().asleep).count(),
            "returning": on.iter().filter(|t| t.away()).count(),
            "players": on.iter().map(|t| t.size - t.computers).sum::<usize>(),
            "computers": on.iter().map(|t| t.computers).sum::<usize>(),
            "connections": self.peers.lock().unwrap().len(),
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
        self.tables.lock().unwrap().insert(id.clone(), Arc::new(t));
        Ok(json!({"tableId": id}))
    }

    fn join(&self, r: &Value) -> Res {
        let (u, t) = (self.user(r)?, self.table(r)?);
        let skill = match r.get("playerType").and_then(Value::as_str) {
            None | Some("human") => None,
            Some("ai") => Some(number(r, "skill").unwrap_or(1).clamp(1, 10) as i32),
            Some(p) => return Err(format!("unknown player type {p}")),
        };
        // Someone at the table brings the computer, under a name of its own.
        let name = if skill.is_some() { text(r, "seatName")?.to_string() } else { u.clone() };
        let refuse = |why: &str| {
            let data = json!(["Join Table", why]).to_string();
            self.callback(&t, &u, "SHOW_USERMESSAGE", &data);
            Ok(json!({"joined": false, "error": why}))
        };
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
        let mut seats = t.seats.lock().unwrap();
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
        let seats = t.seats.lock().unwrap().clone();
        if seats.len() < t.size {
            return Err(format!("{} of {} seats are taken", seats.len(), t.size));
        }
        if t.started.swap(true, Ordering::Relaxed) {
            return Err("this match has already started".into());
        }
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
        l.name = id.clone();
        t.told.store(self.newest(), Ordering::SeqCst);
        l.at(Some(start.at));
        if let Some((dir, _)) = &self.diaries {
            let d = Diary::begin(dir.join(format!("{id}.jsonl")), &t.place(&id), &start).inspect_err(|e| eprintln!("[engine] game {id} is not written down: {e}"));
            *t.diary.lock().unwrap() = d.ok();
        }
        // The game has the cards now.
        t.seats.lock().unwrap().iter_mut().for_each(|s| s.1 = Deck::default());
        *t.game.lock().unwrap() = Some(id.clone());
        self.games.lock().unwrap().insert(id.clone(), t.clone());
        for u in users.iter().filter(|_| t.keys.is_none()) {
            let data = json!({"currentTableId": t.id, "gameId": id, "playerId": l.player(u), "time": 0, "flag": false}).to_string();
            self.callback(t, u, "START_GAME", &data);
        }
        *live = Some(l);
        Ok(())
    }

    fn deal(self: &Arc<Server>, t: &Arc<Table>, start: &Start) -> Result<Live, String> {
        if t.keys.is_none() {
            return start.deal(&self.prog, self.sender(t));
        }
        let mut l = start.deal_at(&self.prog, t.desk.clone())?;
        l.scribe = Some(Box::new(Scribe(Arc::downgrade(t))));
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
        let games = self.tables.lock().unwrap().values().filter(|t| t.game.lock().unwrap().is_some() && !t.over.load(Ordering::Relaxed)).count();
        let (up, mb) = (self.work.began.elapsed().as_secs() as u32, memory().unwrap_or(0) >> 20);
        crate::proto::Status { games: games as u32, seconds_up: up, memory_mb: mb as u32, draining: self.is_closing(), ..Default::default() }
    }
    /// A game that is played by the new protocol.
    pub fn played(&self, game: &str) -> Option<Arc<Table>> {
        self.games.lock().unwrap().get(game).filter(|t| t.keys.is_some()).cloned()
    }
    /// Whether a game is being played on at this moment, by the computers at it or by an answer's doing.
    pub fn at_work(&self, t: &Table) -> bool {
        !t.away() && t.inbox.lock().unwrap().busy
    }
    /// Someone wants to see this game, so if it is still to come back it goes before the others.
    pub fn wanted(&self, t: &Arc<Table>) {
        let ready = &mut self.returning.lock().unwrap().ready;
        if let Some(t) = ready.iter().position(|x| Arc::ptr_eq(x, t)).and_then(|i| ready.remove(i)) {
            ready.push_front(t);
        }
    }
    /// A table where everyone sits already.
    pub fn table_for(&self, rules: Rules, seats: Vec<Seat>, keys: Keys) -> Arc<Table> {
        let new = || ids::new(&self.config.name);
        let place = Place { table: new(), game: String::new(), chat: String::new(), owner: String::new(), watchable: false, keys: Some(keys) };
        let computers = seats.iter().filter(|s| s.skill.is_some()).count();
        let t = Table::new(place, rules, seats.len(), computers, String::new());
        *t.seats.lock().unwrap() = seats.into_iter().map(|s| (s.name, s.deck, s.skill)).collect();
        let t = Arc::new(t);
        self.tables.lock().unwrap().insert(t.id.clone(), t.clone());
        t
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
            // While it is made again, a game only says what it has said before.
            if !t.away() {
                s.callback(&t, user, method, data);
            }
        })
    }

    /// Writes a move down and makes it, when the game gets to it.
    fn make(self: &Arc<Server>, t: &Arc<Table>, user: String, m: Move, r: &Value) {
        let diary = t.diary.lock().unwrap();
        let at = live::now();
        if let Some(d) = &*diary {
            let s = t.stand.lock().unwrap();
            let mark = s.mark.map(|m| (s.made, m));
            drop(s);
            d.note(&user, r, at, mark.filter(|_| !t.away()));
        }
        let (s, it, era) = (self.clone(), t.clone(), t.era.load(Ordering::SeqCst));
        self.at(t, move |live| {
            let Some(l) = live.as_mut().filter(|_| it.era.load(Ordering::SeqCst) == era) else { return };
            let made = {
                let mut s = it.stand.lock().unwrap();
                s.making = true;
                s.made + 1
            };
            let from = Instant::now();
            // The log says when this was asked for, which is also what the diary says.
            l.at(Some(at));
            trip(&m);
            m.make(l, &user);
            l.at(None);
            it.stands(l, made);
            s.work.moves.fetch_add(1, Ordering::Relaxed);
            s.work.slowest.fetch_max(from.elapsed().as_micros() as u64, Ordering::Relaxed);
        });
    }

    fn send(self: &Arc<Server>, peer: u64, r: &Value) -> Res {
        let (u, t) = (self.user(r)?, self.game(r)?);
        let m = Move::read(r)?;
        if t.away() {
            return Err(COMING.into());
        }
        if peer > t.told.load(Ordering::SeqCst) {
            // It may be the answer to a question that has been answered since.
            self.show_again(&t);
            return Err("this connection is new to the game; look at the question again".into());
        }
        match &m {
            Move::Act(what, _) if !ACTIONS.contains(&what.str()) => return Err(format!("unsupported action {}", what.str())),
            Move::Watch | Move::Leave | Move::Settings(_) => return Err("unknown send kind".into()),
            Move::Act(..) => {
                self.make(&t, u, m, r);
                return Ok(json!({"done": true}));
            }
            _ => {}
        }
        // Answered, so there is nothing to show again until the next question.
        if let Some(mine) = t.kept().open().shown.get_mut(&u) {
            if let Some(p) = mine.prompt.take() {
                mine.view = mine.view.take().or_else(|| view_in(&p));
            }
        }
        self.make(&t, u, m, r);
        Ok(json!({"done": true}))
    }
    /// Sends everyone what they were last sent, for connections that came after it.
    fn show_again(&self, t: &Table) {
        t.told.store(self.newest(), Ordering::SeqCst);
        // Reading it opens it, so it is to be closed again.
        t.inbox.lock().unwrap().asleep = false;
        let shown = t.kept().open().shown.clone();
        for (u, x) in shown {
            match (x.prompt, x.view) {
                (Some(line), _) => self.broadcast(line),
                (None, Some(v)) => self.callback(t, &u, "GAME_UPDATE", &v),
                _ => {}
            }
        }
    }

    fn snapshot(&self, peer: u64, r: &Value, reply: Reply) {
        let (u, t) = match self.user(r).and_then(|u| Ok((u, self.game(r)?))) {
            Ok(x) => x,
            Err(e) => return reply(Err(e)),
        };
        let mut waiting = t.waiting.lock().unwrap();
        if t.away() {
            waiting.push(Waiting { since: Instant::now(), user: u, reply });
            return self.wanted(&t);
        }
        drop(waiting);
        reply(self.shown(&t, &u));
        // A client that only wanted to know whether the game is still there has not read that.
        if peer > t.told.load(Ordering::SeqCst) {
            self.show_again(&t);
        }
    }
    /// What this user was last shown.
    fn shown(&self, t: &Table, u: &str) -> Result<String, String> {
        // Reading it opens it, so it is to be closed again.
        t.inbox.lock().unwrap().asleep = false;
        let mut kept = t.kept();
        let kept = kept.open();
        let mine = kept.shown.get(u).cloned().unwrap_or_default();
        let view = mine.view.or_else(|| view_in(mine.prompt.as_ref()?));
        let log = kept.log.iter().map(|l| l.to_string()).collect::<Vec<_>>().join(",");
        Ok(format!("{{\"view\":{},\"prompt\":{},\"log\":[{log}]}}", view.as_deref().unwrap_or("null"), mine.prompt.as_deref().unwrap_or("null")))
    }
}

/// With TRIP=1 there are two answers that bring down the thread, or all of the server, as an error
/// in the engine might. For the crash test.
fn trip(m: &Move) {
    if let Move::Answer(crate::vm::run::Answer::Text(Some(x))) = m {
        if x.starts_with("trip ") && std::env::var_os("TRIP").is_some() {
            match x.as_str() {
                "trip thread" => panic!("tripped"),
                _ => std::process::abort(),
            }
        }
    }
}

/// Compares keys in a time that does not tell how much of one was right.
pub fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (a, b)| d | a ^ b) == 0
}

/// Makes a directory this server's own for as long as it runs.
fn hold(dir: &std::path::Path) -> Result<(PathBuf, std::fs::File), String> {
    let e = |e: std::io::Error| format!("{}: {e}", dir.display());
    std::fs::create_dir_all(dir).map_err(e)?;
    let lock = std::fs::File::create(dir.join("lock")).map_err(e)?;
    match lock.try_lock() {
        Ok(()) => Ok((dir.into(), lock)),
        Err(std::fs::TryLockError::WouldBlock) => Err(format!("another engine of this name is using {}", dir.display())),
        Err(std::fs::TryLockError::Error(x)) => Err(e(x)),
    }
}
/// Moves a diary out of the way, into a directory of this name beside it.
fn aside(diary: &std::path::Path, to: &str) {
    let dir = diary.with_file_name(to);
    let r = std::fs::create_dir_all(&dir).and_then(|_| std::fs::rename(diary, dir.join(diary.file_name().unwrap_or_default())));
    if let Err(e) = r {
        eprintln!("[engine] {}: {e}", diary.display());
    }
}

/// The view inside a question that was sent.
fn view_in(line: &str) -> Option<Arc<str>> {
    let v: Value = serde_json::from_str(line).ok()?;
    Some(v.get("data")?.get("gameView")?.to_string().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_shown_is_kept_through_a_sleep() {
        let mut k = Kept::default();
        k.shown.insert("a".into(), Shown { view: Some("{\"é\":1}".into()), prompt: None });
        k.shown.insert("b".into(), Shown { view: None, prompt: Some("".into()) });
        k.shown.insert("c".into(), Shown::default());
        k.log = ["one", "", "three"].map(Arc::from).into();
        let show = |k: &Kept| (k.shown.iter().map(|(u, s)| (u.clone(), (s.view.clone(), s.prompt.clone()))).collect::<std::collections::BTreeMap<_, _>>(), k.log.clone());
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
    fn only_one_server_has_the_diaries() {
        let dir = std::env::temp_dir().join(format!("engine-{}", std::process::id()));
        let one = hold(&dir).unwrap();
        assert!(hold(&dir).unwrap_err().starts_with("another engine"));
        drop(one);
        std::fs::write(dir.join("g.jsonl"), "x").unwrap();
        aside(&dir.join("g.jsonl"), "lost");
        assert!(dir.join("lost/g.jsonl").exists() && hold(&dir).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_view_is_found_in_a_question() {
        let line = r#"{"event":"callback","data":{"gameView":{"turn":3},"message":"Mulligan?"}}"#;
        assert_eq!(view_in(line).as_deref(), Some(r#"{"turn":3}"#));
        assert_eq!(view_in(r#"{"data":null}"#), None);
    }
}
