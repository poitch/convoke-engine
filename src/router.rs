//! One address in front of several engines, speaking what one engine speaks, so that a client need
//! not know there are more.
//!
//! A new table goes to the engine with the most to spare. Everything about a table or a game goes
//! where its id says it is. A router can be stopped and started at any time, as what matters is with the
//! engines and the clients. What it forgets is how long an engine has been away, and where it was before
//! another took its address, so that a game is waited for anew; and where a game was started last, for a
//! host that has to ask again.
//!
//! By the bridge's protocol each client has its own connection to each engine, and is not cut off
//! when one goes down: the router waits for the engine, asks it what has become of every game, which
//! also has it show the open questions again, and tells the players of one that is lost. It does the same
//! for tables whose match has not started. For the engine's own protocol see `relay`.
use crate::desk::{lock, Out};
use crate::door;
use crate::game;
use crate::ids;
use crate::post::{admit, listen, requests, sender};
use crate::relay;
use crate::server::{self, fate, FULL, NAME, PATIENCE};
use crate::wire::{dial, hello, Wire};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// An engine that says nothing for this many seconds is taken for dead.
pub const SILENT: u64 = 8;
/// Games one thread can carry with people at them, for weighing tables against load. Measured.
const PER_THREAD: f64 = 100.0;
/// How long it is known which engine a game was started on.
const STARTED: Duration = Duration::from_secs(3600);
pub const AWAY: &str = "the engine this game is on went down; try again in a moment";
pub const LOST: &str = "The game server went down and this game was lost";
/// How a game has ended whose table was gone before this client could be told.
pub const ENDED: &str = "This game is over";
/// An engine that does not say what has become of a game is asked again after this.
const AGAIN: Duration = Duration::from_secs(5);
/// What an engine sent on a connection before it hung up has been read after this.
const READ: Duration = Duration::from_secs(1);
/// What is said at a table that an engine does not have any more, or will not have again.
const NO_TABLE: &str = "This table is gone";

/// What is known of an engine.
struct Seen {
    /// Its name, once it has said it.
    name: Option<String>,
    up: bool,
    /// When the router's own connection to it was last lost, and how long there may be something to be read
    /// after that. Those of clients that are older are not to be trusted: a machine that lost its power does
    /// not hang up, and once it is back it does not know them.
    parted: Option<(Instant, Duration)>,
    /// When it came up or went down.
    since: Instant,
    /// Every reason there was since then not to use it, the latest last.
    why: Vec<String>,
    status: Value,
}
struct Engine {
    at: String,
    seen: Mutex<Seen>,
    /// Tables it was given that its status does not count yet.
    given: AtomicUsize,
}

/// Where a request to start a game went.
struct Started {
    /// The engine's name. It may move to another address, and has the game there then.
    to: String,
    at: Instant,
    /// It may have got there, so that a game may have begun.
    sent: bool,
}

pub struct Router {
    engines: Vec<Engine>,
    key: Option<String>,
    /// An engine that is away for longer has lost its games.
    wait: Duration,
    /// Held while an engine's name is compared with the others'.
    naming: Mutex<()>,
    /// Engines whose address another has now, and when they were last there. They may come up at one of which
    /// nothing was heard yet.
    ousted: Mutex<HashMap<String, Instant>>,
    /// The requests to start a game, by what their hosts call them.
    started: Mutex<HashMap<String, Started>>,
    clients: AtomicUsize,
    began: Instant,
    messages: AtomicU64,
}

/// How the router lost sight of an engine.
enum End {
    /// It hung up.
    Closed,
    Silent,
    /// It cannot be reached, or is of no use.
    Down(String),
}

/// Where a request goes.
#[derive(Debug, PartialEq)]
pub enum Place {
    At(usize),
    /// Perhaps to an engine that is not up yet, at whichever address.
    Unknown,
    Nowhere(String),
}

impl Router {
    pub fn new(engines: Vec<String>, key: Option<String>, wait: Duration) -> Arc<Router> {
        let r = Arc::new(Router::of(engines, key, wait));
        for i in 0..r.engines.len() {
            let r = r.clone();
            std::thread::spawn(move || loop {
                let why = match r.follow(i) {
                    // It may be back already. If it is not, that is the next thing to be known.
                    End::Closed => continue,
                    End::Silent => format!("nothing was heard of it for {SILENT} seconds"),
                    End::Down(why) => why,
                };
                r.down(i, why);
                std::thread::sleep(Duration::from_millis(250));
            });
        }
        r
    }
    /// Without following any of them yet.
    pub fn of(engines: Vec<String>, key: Option<String>, wait: Duration) -> Router {
        let seen = || Mutex::new(Seen { name: None, up: false, parted: None, since: Instant::now(), why: vec![], status: Value::Null });
        let engines = engines.into_iter().map(|at| Engine { at, seen: seen(), given: AtomicUsize::new(0) }).collect();
        let messages = AtomicU64::new(crate::live::now() * 1_000_000);
        Router { engines, key, wait, naming: Mutex::new(()), ousted: Default::default(), started: Default::default(), clients: AtomicUsize::new(0), began: Instant::now(), messages }
    }
    /// Asks an engine how it is doing, every second for as long as it answers.
    fn follow(&self, i: usize) -> End {
        let e = &self.engines[i];
        let mut wire = match Wire::with(&e.at, self.key.as_deref(), false) {
            Ok(w) => w,
            Err(why) => return End::Down(why),
        };
        loop {
            let given = e.given.load(Ordering::SeqCst);
            let until = Instant::now() + Duration::from_secs(SILENT);
            let status = match wire.tell(json!({"op": "status"})).and_then(|_| wire.read(until)) {
                Ok(Some(mut r)) => r["result"].take(),
                Ok(None) => return self.parted(i, End::Silent),
                Err(_) => return self.parted(i, End::Closed),
            };
            if let Err(why) = self.heard(i, status) {
                return End::Down(why);
            }
            e.given.fetch_sub(given, Ordering::SeqCst);
            // Nothing comes by itself. It is read all the same, to know at once when the engine hangs up.
            if wire.read(Instant::now() + Duration::from_secs(1)).is_err() {
                return self.parted(i, End::Closed);
            }
        }
    }
    /// The router's own connection to this engine is lost.
    fn parted(&self, i: usize, end: End) -> End {
        // Whoever waits for one that says nothing any more has waited long enough.
        let read = if matches!(end, End::Silent) { Duration::ZERO } else { READ };
        lock(&self.engines[i].seen).parted = Some((Instant::now(), read));
        end
    }
    /// The engine at this address has answered. Fails if it is of no use.
    pub fn heard(&self, i: usize, status: Value) -> Result<(), String> {
        let e = &self.engines[i];
        let name = status["name"].as_str().ok_or("it is not an engine")?.to_string();
        let one = lock(&self.naming);
        for other in self.engines.iter().filter(|o| !std::ptr::eq(*o, e)) {
            let s = lock(&other.seen);
            if s.up && s.name.as_ref() == Some(&name) {
                return Err(format!("the one at {} is {} too, and each needs its own name", other.at, ids::called(&name)));
            }
        }
        let mut s = lock(&e.seen);
        if let Some(old) = s.name.take().filter(|n| *n != name) {
            let mut all = lock(&self.ousted);
            all.retain(|_, last| last.elapsed() < self.wait);
            // It may have been at more than one address, and where it was last does not have to be this one.
            let last = if s.up { Instant::now() } else { s.since };
            all.entry(old).and_modify(|at| *at = last.max(*at)).or_insert(last);
        }
        let new = !s.up;
        if new {
            (s.up, s.since, s.why) = (true, Instant::now(), vec![]);
        }
        (s.name, s.status) = (Some(name.clone()), status);
        drop((s, one));
        if new {
            eprintln!("[router] {} is up at {}", ids::called(&name), e.at);
        }
        Ok(())
    }
    /// The engine at this address cannot be used. That is said once for every reason, until it is up again.
    fn down(&self, i: usize, why: String) {
        let e = &self.engines[i];
        let mut s = lock(&e.seen);
        if s.up {
            (s.up, s.since) = (false, Instant::now());
        }
        let known = s.why.iter().position(|w| *w == why).map(|n| s.why.remove(n)).is_some();
        s.why.push(why.clone());
        let name = s.name.as_deref().map_or("the engine".into(), ids::called);
        drop(s);
        if !known {
            eprintln!("[router] {name} at {} is down: {why}", e.at);
        }
    }

    /// The engine that has this table or game. If two addresses have had it, the one that is up, or that
    /// was last. One that has been away for too long will not have it again.
    pub fn find(&self, id: &str) -> Place {
        let Some(name) = ids::engine(id) else { return Place::Nowhere(format!("no table or game {id}")) };
        match self.named(name) {
            Place::Nowhere(why) => Place::Nowhere(format!("{id} is on {why}")),
            place => place,
        }
    }
    /// The engine of this name.
    fn named(&self, name: &str) -> Place {
        let (mut down, mut unknown): (Option<(Instant, usize)>, _) = (None, false);
        for (i, e) in self.engines.iter().enumerate() {
            let s = lock(&e.seen);
            match &s.name {
                Some(n) if n == name && s.up => return Place::At(i),
                Some(n) if n == name => down = down.max(Some((s.since, i))),
                None => unknown |= s.since.elapsed() < self.wait,
                _ => {}
            }
        }
        let ousted = lock(&self.ousted).get(name).copied().filter(|last| last.elapsed() < self.wait);
        match down {
            // It had moved on from there, and lost the next address to another since.
            Some((since, _)) if ousted.is_some_and(|last| last >= since) => Place::Unknown,
            Some((since, i)) if since.elapsed() < self.wait => Place::At(i),
            Some(_) => Place::Nowhere(format!("{}, which has not come back", ids::called(name))),
            None if unknown || ousted.is_some() => Place::Unknown,
            None => Place::Nowhere(format!("{}, which is not one of these", ids::called(name))),
        }
    }
    /// The engine with the most to spare, among those that can be reached.
    pub fn choose(&self, table: bool, reached: impl Fn(usize) -> bool) -> Place {
        let (mut best, mut closing, mut away) = (None, false, false);
        for (i, e) in self.engines.iter().enumerate() {
            // Asked first, as that can take a while and everybody needs what comes next.
            if !self.is_up(i) || !reached(i) {
                away |= !self.has_lost(i);
                continue;
            }
            let s = lock(&e.seen);
            if table && s.status["closing"] == true {
                closing = true;
                continue;
            }
            // Tables that wait for a player cost little now, and will cost more.
            let tables = s.status["tables"].as_u64().unwrap_or(0) as usize + e.given.load(Ordering::SeqCst);
            let room = s.status["threads"].as_f64().unwrap_or(1.0).max(1.0) * PER_THREAD;
            let busy = s.status["load"].as_f64().unwrap_or(0.0) + tables as f64 / room;
            if best.is_none_or(|(b, _)| busy < b) {
                best = Some((busy, i));
            }
        }
        match best {
            Some((_, i)) => Place::At(i),
            // Unless one may do so in a moment.
            None if closing && !away => Place::Nowhere("no engine takes new tables now".into()),
            None => Place::Unknown,
        }
    }
    pub fn status(&self) -> Value {
        let mut all = vec![];
        let mut sums = HashMap::new();
        for e in &self.engines {
            let s = lock(&e.seen);
            let mut one = if s.up { s.status.clone() } else { json!({"name": s.name}) };
            (one["at"], one["up"]) = (json!(e.at), json!(s.up));
            if !s.up {
                (one["downFor"], one["why"]) = (json!(s.since.elapsed().as_secs()), json!(s.why.last()));
            }
            for k in ["tables", "games", "asleep", "returning", "players", "computers", "threads", "moves", "forNext"] {
                *sums.entry(k).or_insert(0) += one[k].as_u64().unwrap_or(0);
            }
            all.push(one);
        }
        let up = all.iter().filter(|e| e["up"] == true).count();
        let mut out = json!({"router": true, "up": up, "uptime": self.began.elapsed().as_secs(), "clients": self.clients.load(Ordering::Relaxed), "engines": all});
        sums.into_iter().for_each(|(k, n)| out[k] = json!(n));
        out
    }

    // What `relay` needs.
    pub fn size(&self) -> usize {
        self.engines.len()
    }
    pub fn address(&self, i: usize) -> &str {
        &self.engines[i].at
    }
    /// One more client, or one less.
    pub fn client(&self, n: isize) {
        self.clients.fetch_add(n as usize, Ordering::Relaxed);
    }
    pub fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }
    pub fn is_up(&self, i: usize) -> bool {
        lock(&self.engines[i].seen).up
    }
    /// An engine says that it takes no new tables, which its last status did not know yet.
    pub fn closes(&self, i: usize) {
        lock(&self.engines[i].seen).status["closing"] = json!(true);
    }
    /// The engine to start a game on. If the same was asked for before, that is where it may have begun,
    /// and no other will do until that one is given up.
    pub fn start(&self, token: &str) -> Place {
        let mut all = lock(&self.started);
        all.retain(|_, s| s.at.elapsed() < STARTED);
        match all.get(token).map(|s| self.named(&s.to)) {
            Some(Place::Nowhere(_)) | None => {}
            Some(place) => return place,
        }
        let place = self.choose(true, |_| true);
        if let Place::At(i) = place {
            self.engines[i].given.fetch_add(1, Ordering::SeqCst);
            if !token.is_empty() {
                all.insert(token.into(), Started { to: self.name(i), at: Instant::now(), sent: false });
            }
        }
        place
    }
    /// Whether this request may be sent to that engine now. From then on a game may begin there, whatever is
    /// heard of it. While it waited, the same may have been asked for again and be with another engine, and
    /// then this one is to end up there too.
    pub fn sends(&self, token: &str, to: usize) -> bool {
        if token.is_empty() {
            return true;
        }
        let to = self.name(to);
        let mut all = lock(&self.started);
        let may = all.get(token).is_none_or(|s| s.to == to);
        if may {
            all.insert(token.into(), Started { to, at: Instant::now(), sent: true });
        }
        may
    }
    /// What the engine at this address was called when it was last heard of.
    fn name(&self, i: usize) -> String {
        lock(&self.engines[i].seen).name.clone().unwrap_or_default()
    }
    /// No game began because of this request: this engine says so, or else it was never sent to one. If the
    /// same was asked for twice, it may be with another engine by now.
    pub fn forget(&self, token: &str, by: Option<usize>) {
        let by = by.map(|i| self.name(i));
        let mut all = lock(&self.started);
        if all.get(token).is_some_and(|s| by.as_ref().map_or(!s.sent, |by| *by == s.to)) {
            all.remove(token);
        }
    }
    /// Whether an engine has been away for so long that its games will not come back.
    fn has_lost(&self, i: usize) -> bool {
        let s = lock(&self.engines[i].seen);
        !s.up && s.since.elapsed() > self.wait
    }
    /// Whether a client's connection of that age is from before the router lost its own to this engine.
    pub fn is_stale(&self, i: usize, began: Instant) -> bool {
        lock(&self.engines[i].seen).parted.is_some_and(|(at, read)| began < at && at.elapsed() >= read)
    }

    /// Answers clients once it has tried every engine, as it would send them away for nothing.
    pub fn listen(self: &Arc<Router>, on: TcpListener) {
        soon(|| self.engines.iter().map(|e| lock(&e.seen)).all(|s| s.up || !s.why.is_empty()));
        let r = self.clone();
        listen("router", on, move |socket| r.clone().serve(socket));
    }
    fn serve(self: Arc<Router>, socket: TcpStream) {
        let _ = socket.set_nodelay(true);
        let Ok(out) = socket.try_clone() else { return };
        let mut from = BufReader::new(socket);
        match door::speaks(&mut from, &out) {
            Some(true) => return relay::serve(self, from, out),
            Some(false) => {}
            None => return,
        }
        // It gets in by the same key as at an engine, since the router uses its own from here on.
        let Some(first) = admit("router", &mut from, &out, self.key.as_deref()) else { return };
        let Some(out) = sender(&out, b"") else { return };
        self.clients.fetch_add(1, Ordering::Relaxed);
        let s = Arc::new(Client {
            lines: self.engines.iter().map(|_| Default::default()).collect(),
            router: self.clone(), out, deaf: Default::default(), users: Default::default(), games: Default::default(), waiting: Default::default(), own: Default::default(), done: Default::default(),
        });
        let starts = |f: Box<dyn FnOnce() + std::marker::Send>| std::thread::Builder::new().spawn(f).map_err(|e| eprintln!("[router] a client is turned away: {e}")).is_ok();
        let holds = (0..self.engines.len()).all(|i| {
            let s = s.clone();
            starts(Box::new(move || s.hold(i)))
        });
        let it = s.clone();
        let ticks = Box::new(move || {
            while !it.done.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(50));
                it.tick();
            }
        });
        if holds && starts(ticks) {
            // What a client says first is often about a game it knows.
            soon(|| (0..s.lines.len()).all(|i| !self.is_up(i) || lock(&s.lines[i]).out.is_some()));
            first.into_iter().chain(requests(from)).for_each(|r| s.handle(r));
            // It may have said its last and still be listening.
            soon(|| lock(&s.waiting).is_empty() && s.lines.iter().all(|l| lock(l).asked.is_empty()));
        }
        s.done.store(true, Ordering::SeqCst);
        (0..s.lines.len()).for_each(|i| s.cut(i));
        self.clients.fetch_sub(1, Ordering::Relaxed);
    }
}

/// A request that an engine has not answered yet.
enum Asked {
    /// The client's, and when it came. What is in it that only the engine needs is left out, unless another
    /// engine may be asked next.
    Client(Instant, Value),
    /// The router's own, whatever comes of it.
    Quiet,
    /// The router's own: what has become of this game or table, for this user, while the engine was not to be
    /// heard.
    Check(String, String),
}
#[derive(Default)]
struct Line {
    out: Option<TcpStream>,
    /// What the engine was called when this was made.
    name: String,
    began: Option<Instant>,
    asked: HashMap<String, Asked>,
    /// Users this engine was told of.
    known: HashSet<String>,
}
/// Whether the engine of a game is to be asked about it for somebody. It went down since it showed them the
/// game, or was away when they wanted to see it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Due {
    #[default]
    Not,
    /// From then on.
    At(Instant),
    /// It has been, and has yet to answer.
    Asked,
}
/// Somebody who hears of a game or a table.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Hears {
    due: Due,
    /// They have heard that it is over. The engine can still take that back, or leave the game to the next one,
    /// which has it on again.
    over: bool,
}
/// A game, or a table whose match has not started, and who hears of it.
#[derive(Default)]
struct Known {
    is_table: bool,
    users: BTreeMap<String, Hears>,
}
/// This user hears nothing more of this game or table. Says whether they did.
fn forget(games: &mut HashMap<String, Known>, id: &str, user: &str) -> bool {
    let Some(g) = games.get_mut(id) else { return false };
    let was = g.users.remove(user).is_some();
    if g.users.is_empty() {
        games.remove(id);
    }
    was
}
struct Client {
    router: Arc<Router>,
    out: Out,
    lines: Vec<Mutex<Line>>,
    /// It wants no events, and only hears the answers to what it asks.
    deaf: AtomicBool,
    users: Mutex<HashSet<String>>,
    /// The games this client has heard of, until they are gone, and the tables, until their matches start.
    games: Mutex<HashMap<String, Known>>,
    /// Requests that can wait for an engine, and when they came.
    waiting: Mutex<Vec<(Instant, Value)>>,
    own: AtomicU64,
    done: AtomicBool,
}

/// Waits for this, but not for long.
fn soon(is: impl Fn() -> bool) {
    let start = Instant::now();
    while !is() && start.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn text<'a>(r: &'a Value, k: &str) -> Option<&'a str> {
    r.get(k).and_then(Value::as_str)
}
/// Who asks for which game, unless no engine would tell them. One that starts again knows everybody
/// who is in its games, so that it is no matter here whether they are logged in.
fn asks(r: &Value) -> Result<(&str, &str), String> {
    let user = server::text(r, "user")?;
    if !game::is_name(user) {
        return Err(NAME.into());
    }
    Ok((user, server::text(r, "gameId")?))
}
/// Whether this reply to `snapshot` is about a game that has ended, which it says before anything else.
pub fn is_over(line: &[u8]) -> bool {
    find(&line[..line.len().min(512)], b",\"result\":{\"over\":true").is_some()
}
fn find(line: &[u8], what: &[u8]) -> Option<usize> {
    line.windows(what.len()).position(|w| w == what)
}
/// The id in a reply, as it is written there. Everything an engine sends starts with what it is, so
/// that nobody has to read a whole view to know where it goes.
fn reply_id(line: &[u8]) -> Option<&str> {
    let l = line.strip_prefix(b"{\"id\":")?;
    let l = &l[..l.len().min(256)];
    let end = [find(l, b",\"result\":"), find(l, b",\"ok\":")].into_iter().flatten().min()?;
    std::str::from_utf8(&l[..end]).ok()
}
/// What an event is called, and the table or game it is about.
fn event(line: &[u8]) -> Option<(&str, &str)> {
    let head = &line[..line.len().min(512)];
    let after = |k: &[u8]| {
        let l = &head[find(head, k)? + k.len()..];
        std::str::from_utf8(&l[..find(l, b"\"")?]).ok()
    };
    Some((after(b"\"method\":\"")?, after(b"\"objectId\":\"")?))
}
/// Who an event is for. That comes before anything that is long.
fn whose(line: &[u8]) -> Option<String> {
    let k = b"\"user\":";
    let at = find(&line[..line.len().min(512)], k)? + k.len();
    serde_json::Deserializer::from_slice(&line[at..]).into_iter().next()?.ok()
}

impl Client {
    fn say(&self, v: Value) {
        (self.out)(format!("{v}\n").into_bytes().into());
    }
    fn answer(&self, r: &Value, v: Value) {
        self.say(json!({"id": r["id"], "result": v, "ok": true}));
    }
    fn refuse(&self, r: &Value, why: &str) {
        self.say(json!({"id": r["id"], "ok": false, "error": why}));
    }

    fn handle(&self, r: Value) {
        match text(&r, "op").unwrap_or("") {
            "ping" => self.answer(&r, json!({})),
            "hello" => {
                if r["events"] == false {
                    self.deaf.store(true, Ordering::SeqCst);
                    lock(&self.games).clear();
                    // Those yet to come are told as they are made.
                    for l in &self.lines {
                        let mut l = lock(l);
                        if l.out.is_some() {
                            self.tell(&mut l, self.hello(), Asked::Quiet);
                        }
                    }
                }
                self.answer(&r, json!({}));
            }
            "status" => self.answer(&r, self.router.status()),
            // Which engine a user will play on is not known yet. It is told when it matters.
            "login" => match text(&r, "user") {
                Some(u) if !game::is_name(u) => self.refuse(&r, NAME),
                Some(u) => {
                    lock(&self.users).insert(u.into());
                    // It is told again, as another connection may have logged them out there.
                    for l in &self.lines {
                        lock(l).known.remove(u);
                    }
                    self.answer(&r, json!({"user": u, "roomId": ""}));
                }
                None => self.refuse(&r, "missing user"),
            },
            "logout" => {
                let u = text(&r, "user").unwrap_or("").to_string();
                lock(&self.users).remove(&u);
                for l in &self.lines {
                    let mut l = lock(l);
                    l.known.remove(&u);
                    // Also if it was not told of them since they last logged in here, as it has them from before.
                    if l.out.is_some() {
                        self.tell(&mut l, json!({"op": "logout", "user": u}), Asked::Quiet);
                    }
                }
                self.answer(&r, json!({}));
            }
            "drain" => self.refuse(&r, "ask the engine itself, not the router"),
            _ => self.pass(r, Instant::now()),
        }
    }
    /// Sends a request where it belongs, or keeps it until it can be.
    fn pass(&self, mut r: Value, since: Instant) {
        if text(&r, "op") == Some("snapshot") {
            // The engine lets it wait as well if the game is not back yet, but not from the start.
            r["waited"] = json!(since.elapsed().as_millis() as u64);
        }
        let op = text(&r, "op").unwrap_or("");
        let anywhere = matches!(op, "createTable" | "resolveDeck" | "gameTypes");
        let place = match text(&r, "gameId").or(text(&r, "tableId")) {
            Some(id) if !anywhere => self.router.find(id),
            _ => self.router.choose(op == "createTable", |i| lock(&self.lines[i]).out.is_some()),
        };
        match place {
            Place::Nowhere(why) => return self.refuse(&r, &why),
            Place::At(i) => {
                if op == "createTable" {
                    self.router.engines[i].given.fetch_add(1, Ordering::SeqCst);
                }
                let short = || json!({"id": r["id"], "op": op, "user": r["user"], "gameId": r["gameId"], "tableId": r["tableId"]});
                if self.forward(i, &r, Asked::Client(since, if op == "createTable" { r.clone() } else { short() })) {
                    return;
                }
            }
            Place::Unknown => {}
        }
        match op {
            _ if (anywhere || op == "snapshot") && since.elapsed() < PATIENCE => lock(&self.waiting).push((since, r)),
            // What an engine says of a game that is not back yet: it is there, and will be heard of.
            "snapshot" => match asks(&r) {
                Ok((user, game)) => {
                    self.remember(game, user, true);
                    self.answer(&r, serde_json::from_str(server::NOTHING).unwrap_or_default());
                }
                Err(e) => self.refuse(&r, &e),
            },
            _ if anywhere => self.refuse(&r, "no engine can do that just now; try again in a moment"),
            _ => self.refuse(&r, AWAY),
        }
    }
    /// This user hears of this game from now on. `check` if they may have missed something of it.
    fn remember(&self, game: &str, user: &str, check: bool) {
        self.add(game, false, user, if check { Due::At(Instant::now()) } else { Due::Not });
    }
    /// The same for a table until its match starts.
    fn remember_table(&self, table: &str, user: &str) {
        self.add(table, true, user, Due::Not);
    }
    fn add(&self, id: &str, is_table: bool, user: &str, due: Due) {
        let mut games = lock(&self.games);
        if self.deaf.load(Ordering::SeqCst) {
            return;
        }
        let g = games.entry(id.into()).or_insert(Known { is_table, ..Default::default() });
        let it = g.users.entry(user.into()).or_default();
        it.over = false;
        if due != Due::Not {
            it.due = due;
        }
    }
    /// Sends a request to this engine, unless it is away.
    fn forward(&self, i: usize, r: &Value, asked: Asked) -> bool {
        // One that hangs still takes requests, and never answers them.
        if !lock(&self.router.engines[i].seen).up {
            return false;
        }
        let mut l = lock(&self.lines[i]);
        if l.out.is_none() {
            return false;
        }
        if let Some(u) = text(r, "user") {
            let ours = matches!(asked, Asked::Check(..)) || lock(&self.users).contains(u);
            if ours && l.known.insert(u.into()) {
                self.tell(&mut l, json!({"op": "login", "user": u}), Asked::Quiet);
            }
        }
        self.tell(&mut l, r.clone(), asked);
        true
    }
    fn tell(&self, l: &mut Line, mut r: Value, asked: Asked) {
        if !matches!(asked, Asked::Client(..)) {
            r["id"] = json!(format!("router:{}", self.own.fetch_add(1, Ordering::Relaxed)));
        }
        l.asked.insert(r["id"].to_string(), asked);
        if let Some(mut out) = l.out.as_ref() {
            if out.write_all(format!("{r}\n").as_bytes()).is_err() {
                // Whoever reads from it will see to the rest.
                let _ = out.shutdown(Shutdown::Both);
            }
        }
    }
    /// What every engine is told first.
    fn hello(&self) -> Value {
        hello(self.router.key.as_deref(), !self.deaf.load(Ordering::SeqCst))
    }
    fn cut(&self, i: usize) {
        if let Some(s) = &lock(&self.lines[i]).out {
            let _ = s.shutdown(Shutdown::Both);
        }
    }

    /// Keeps a connection to this engine for as long as the client is there.
    fn hold(&self, i: usize) {
        while !self.done.load(Ordering::SeqCst) {
            // The router finds out for everybody when it is back, and whether it is the engine it should be.
            if self.router.is_up(i) {
                if let Ok(from) = self.open(i) {
                    self.read(i, from);
                    self.broke(i);
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    fn open(&self, i: usize) -> std::io::Result<TcpStream> {
        let s = dial(&self.router.engines[i].at)?;
        s.set_write_timeout(Some(Duration::from_secs(SILENT)))?;
        let from = s.try_clone()?;
        let mut l = lock(&self.lines[i]);
        // The client may have gone in the meantime, and then nobody will cut this one.
        if self.done.load(Ordering::SeqCst) {
            return Err(std::io::ErrorKind::NotConnected.into());
        }
        (l.out, l.began, l.name) = (Some(s), Some(Instant::now()), self.router.name(i));
        self.tell(&mut l, self.hello(), Asked::Quiet);
        Ok(from)
    }
    fn read(&self, i: usize, from: TcpStream) {
        let mut from = BufReader::with_capacity(1 << 16, from);
        loop {
            let mut line = vec![];
            if !from.read_until(b'\n', &mut line).is_ok_and(|_| line.ends_with(b"\n")) {
                return;
            }
            if let Some(id) = reply_id(&line) {
                let ok = line.ends_with(b",\"ok\":true}\n");
                let asked = {
                    let mut l = lock(&self.lines[i]);
                    let asked = l.asked.remove(id);
                    if let Some(Asked::Check(_, user)) = asked.as_ref().filter(|_| !ok) {
                        // It may not know them any more, and is told again before it is asked again.
                        l.known.remove(user);
                    }
                    asked
                };
                match asked {
                    Some(Asked::Quiet) => continue,
                    Some(Asked::Check(game, user)) => {
                        let said = serde_json::from_slice::<Value>(&line).unwrap_or_default();
                        self.heed(&game, &user, &said);
                        continue;
                    }
                    // It was told so in the last second. There may be others.
                    Some(Asked::Client(since, r)) if !ok && text(&r, "op") == Some("createTable") && serde_json::from_slice::<Value>(&line).is_ok_and(|said| said["error"] == FULL) => {
                        self.router.closes(i);
                        self.pass(r, since);
                        continue;
                    }
                    Some(Asked::Client(_, r)) if ok => {
                        let op = text(&r, "op").unwrap_or("");
                        let (game, user, table) = (text(&r, "gameId").unwrap_or(""), text(&r, "user").unwrap_or(""), text(&r, "tableId").unwrap_or(""));
                        // Most of these can be refused with a reply that is fine otherwise.
                        let said = if matches!(op, "watch" | "stopWatching" | "createTable" | "removeTable") { serde_json::from_slice::<Value>(&line).unwrap_or_default() } else { Value::Null };
                        let said = &said["result"];
                        match op {
                            // It wants to hear of this game from now on, unless there is no more to hear.
                            "snapshot" if is_over(&line) => self.hears(game, user, true),
                            "snapshot" => self.remember(game, user, false),
                            "watch" if said["done"] == true && said["over"] != true => self.remember(game, user, false),
                            // Not if they have a seat.
                            "stopWatching" if said["left"] == true => drop(forget(&mut lock(&self.games), game, user)),
                            "createTable" => text(said, "tableId").into_iter().for_each(|t| self.remember_table(t, user)),
                            "leaveTable" => drop(forget(&mut lock(&self.games), table, user)),
                            "removeTable" if said["done"] == true => drop(lock(&self.games).remove(table)),
                            _ => {}
                        }
                    }
                    _ => {}
                }
            } else if self.deaf.load(Ordering::SeqCst) {
                // The engine has yet to hear that nobody wants this.
                continue;
            } else if let Some((method, about)) = event(&line) {
                let user = whose(&line).unwrap_or_default();
                match method {
                    "JOINED_TABLE" => self.remember_table(about, &user),
                    "START_GAME" => {
                        let e = serde_json::from_slice::<Value>(&line).unwrap_or_default();
                        if let Some(g) = text(&e["data"], "gameId") {
                            self.starts(about, g, &user);
                        }
                    }
                    // The others have yet to be told, and may not be if the engine goes down now.
                    "GAME_OVER" => self.hears(about, &user, true),
                    server::TABLE_REMOVED => self.gone(about),
                    m if server::shows(m) => self.hears(about, &user, false),
                    _ => {}
                }
            }
            (self.out)(line.into());
        }
    }
    /// The engine is gone, or the way to it. Nothing asked of it will be answered.
    fn broke(&self, i: usize) {
        // Another may have its address by now.
        let (asked, name) = {
            let mut l = lock(&self.lines[i]);
            l.out = None;
            l.known.clear();
            (std::mem::take(&mut l.asked), l.name.clone())
        };
        let now = Due::At(Instant::now());
        for (id, g) in lock(&self.games).iter_mut() {
            if ids::engine(id) == Some(&name) {
                g.users.values_mut().for_each(|x| x.due = now);
            }
        }
        for a in asked.into_values() {
            let (since, r) = match a {
                Asked::Client(since, r) => (since, r),
                Asked::Check(id, user) => {
                    self.mark(&id, &user, now);
                    continue;
                }
                Asked::Quiet => continue,
            };
            match text(&r, "op") {
                Some("snapshot") => lock(&self.waiting).push((since, r)),
                _ if r["gameId"].is_string() => self.refuse(&r, AWAY),
                _ => self.refuse(&r, "the engine went down over this; try again"),
            }
        }
    }
    /// An engine says what has become of a game or a table.
    fn heed(&self, game: &str, user: &str, said: &Value) {
        match text(&said["result"], "fate").unwrap_or("") {
            // The engine itself shows them the game or how it ended, before this or after it. That is when they know.
            fate::ON | fate::OVER => self.mark(game, user, Due::Not),
            // That is nothing the players are told.
            fate::REMOVED => drop(lock(&self.games).remove(game)),
            // The game is there, for others.
            fate::CLOSED => drop(forget(&mut lock(&self.games), game, user)),
            // The engine shows them the game next. They may have heard of the start before this came.
            fate::BEGUN => {
                let start = &said["result"]["start"];
                match text(start, "gameId") {
                    Some(g) if self.starts(game, g, user) => self.call(user, "START_GAME", game, start.clone()),
                    _ => drop(forget(&mut lock(&self.games), game, user)),
                }
            }
            fate::DROPPED => self.over(game, ENDED),
            fate::LOST => self.over(game, LOST),
            // That says nothing about the game.
            _ => {
                eprintln!("[router] it is not known what has become of {game}: {said}");
                self.mark(game, user, Due::At(Instant::now() + AGAIN));
            }
        }
    }
    /// The match at this table has started for this user. Says whether that is news.
    fn starts(&self, table: &str, game: &str, user: &str) -> bool {
        self.remember(game, user, false);
        let mut games = lock(&self.games);
        let was = forget(&mut games, table, user);
        // Who is still there is about to hear of it too, or has no part in it: an owner without a seat, or
        // somebody who left by another connection. The engine knows.
        let soon = Due::At(Instant::now() + AGAIN);
        games.get_mut(table).into_iter().flat_map(|t| t.users.values_mut()).filter(|x| x.due == Due::Not).for_each(|x| x.due = soon);
        was
    }
    /// A game or a table is gone. Everybody has been told what there was to tell, but for those the engine has
    /// yet to be asked about, or to answer: they may have missed that.
    fn gone(&self, id: &str) {
        let mut games = lock(&self.games);
        let Some(g) = games.get_mut(id) else { return };
        g.users.retain(|_, x| !x.over && x.due != Due::Not);
        if g.users.is_empty() {
            games.remove(id);
        }
    }
    /// This user hears that a game is over, or is shown one that is on, though they may have heard that it was
    /// over. That says nothing of whoever does not hear of it any more: a move that was being made when they
    /// went, or when it was removed, may still show it to them.
    fn hears(&self, game: &str, user: &str, over: bool) {
        if let Some(x) = lock(&self.games).get_mut(game).and_then(|g| g.users.get_mut(user)) {
            x.over = over;
        }
    }
    /// Notes whether the engine of a game is to be asked about it, if this user still hears of it.
    fn mark(&self, game: &str, user: &str, due: Due) {
        if let Some(x) = lock(&self.games).get_mut(game).and_then(|g| g.users.get_mut(user)) {
            x.due = due;
        }
    }
    /// Tells the players how a game has ended, or that their table is gone, unless they know.
    fn over(&self, id: &str, how: &str) {
        let Some(g) = lock(&self.games).remove(id) else { return };
        let (method, data) = if g.is_table { ("SHOW_USERMESSAGE", json!(["Table", NO_TABLE])) } else { ("GAME_OVER", json!({"message": how})) };
        g.users.into_iter().filter(|x| !x.1.over).for_each(|(u, _)| self.call(&u, method, id, data.clone()));
    }
    /// Sends a user a message as an engine would.
    fn call(&self, user: &str, method: &str, id: &str, data: Value) {
        let n = self.router.messages.fetch_add(1, Ordering::Relaxed);
        self.say(json!({"event": "callback", "user": user, "method": method, "objectId": id, "messageId": n, "data": data}));
    }
    /// Sees to whatever waits for an engine.
    fn tick(&self) {
        for i in 0..self.lines.len() {
            let began = lock(&self.lines[i]).began;
            if began.is_some_and(|b| self.router.is_stale(i, b)) {
                self.cut(i);
            }
        }
        let waiting = std::mem::take(&mut *lock(&self.waiting));
        waiting.into_iter().for_each(|(since, r)| self.pass(r, since));
        let now = Instant::now();
        let is_due = |x: &Hears| matches!(x.due, Due::At(at) if at <= now);
        let check: Vec<(String, String, bool)> = lock(&self.games).iter().flat_map(|(id, g)| g.users.iter().filter(|u| is_due(u.1)).map(|u| (id.clone(), u.0.clone(), u.1.over))).collect();
        for (id, user, over) in check {
            match self.router.find(&id) {
                Place::At(i) if self.router.is_up(i) => {
                    // Before it is sent, as the engine may go down again at once.
                    self.mark(&id, &user, Due::Asked);
                    // Asking for a game is also what makes an engine show it to a new connection.
                    if !self.forward(i, &json!({"op": "fate", "user": user, "gameId": id, "over": over}), Asked::Check(id.clone(), user.clone())) {
                        self.mark(&id, &user, Due::At(now));
                    }
                }
                Place::Nowhere(_) => self.over(&id, LOST),
                Place::At(_) | Place::Unknown => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn router(of: &[(&str, bool, Value)]) -> Router {
        let r = Router::of(of.iter().map(|e| e.0.into()).collect(), None, Duration::from_secs(60));
        for (e, (name, up, status)) in r.engines.iter().zip(of) {
            let mut s = lock(&e.seen);
            (s.name, s.up, s.status) = (Some(name.to_string()).filter(|n| n != "?"), *up, status.clone());
        }
        r
    }

    #[test]
    fn a_table_goes_where_there_is_most_to_spare() {
        let on = |tables: u64, load: f64, threads: u64| json!({"tables": tables, "load": load, "threads": threads, "closing": false});
        let r = router(&[("a", true, on(50, 0.1, 4)), ("b", true, on(50, 0.1, 8)), ("c", false, on(0, 0.0, 8))]);
        // As many tables weigh less on the larger one.
        assert_eq!(r.choose(true, |_| true), Place::At(1));
        assert_eq!(r.choose(true, |i| i != 1), Place::At(0));
        assert_eq!(r.choose(true, |_| false), Place::Unknown);
        // To find out whether one can be reached may take a while, and nobody else waits for that.
        assert_eq!(r.choose(true, |i| r.engines[i].seen.try_lock().is_ok()), Place::At(1));
        // What was given out since is counted, so that a rush does not all go to one.
        r.engines[1].given.store(60, Ordering::SeqCst);
        assert_eq!(r.choose(true, |_| true), Place::At(0));
        lock(&r.engines[0].seen).status["load"] = json!(0.9);
        assert_eq!(r.choose(true, |_| true), Place::At(1));
        // One that is about to be stopped gets no more tables, and still answers the rest.
        lock(&r.engines[1].seen).status["closing"] = json!(true);
        assert_eq!(r.choose(true, |_| true), Place::At(0));
        assert_eq!(r.choose(false, |_| true), Place::At(1));
        lock(&r.engines[0].seen).status["closing"] = json!(true);
        // The third may come back and take some, until it has been away for too long.
        assert_eq!(r.choose(true, |_| true), Place::Unknown);
        lock(&r.engines[2].seen).since = Instant::now().checked_sub(Duration::from_secs(61)).unwrap();
        assert!(matches!(r.choose(true, |_| true), Place::Nowhere(_)));
        // One that is up, and to which there is no connection yet, may do so as well.
        assert_eq!(r.choose(true, |i| i != 1), Place::Unknown);
    }

    #[test]
    fn a_game_that_is_asked_for_again_goes_where_it_may_have_begun() {
        let on = |tables: u64| json!({"tables": tables, "load": 0.1, "threads": 4, "closing": false});
        let r = router(&[("a", true, on(5)), ("b", true, on(60))]);
        assert_eq!(r.start("one"), Place::At(0));
        lock(&r.engines[0].seen).status["tables"] = json!(500);
        assert_eq!((r.start("one"), r.start("two"), r.start("")), (Place::At(0), Place::At(1), Place::At(1)));
        // Although it is away, for as long as it may come back.
        lock(&r.engines[0].seen).up = false;
        assert_eq!(r.start("one"), Place::At(0));
        lock(&r.engines[0].seen).since = Instant::now().checked_sub(Duration::from_secs(61)).unwrap();
        assert_eq!(r.start("one"), Place::At(1));
        // It was refused, so that any will do.
        r.forget("one", Some(1));
        lock(&r.engines[1].seen).up = false;
        assert_eq!(r.start("one"), Place::Unknown);
        // An engine that has moved to another address has the game there.
        let r = router(&[("a", true, on(5)), ("b", true, on(6)), ("a", false, on(60))]);
        assert_eq!(r.start("one"), Place::At(0));
        assert!(r.sends("one", 0));
        let down = |i: usize| {
            let mut s = lock(&r.engines[i].seen);
            (s.up, s.since) = (false, Instant::now());
        };
        down(0);
        assert_eq!(r.start("one"), Place::At(0));
        lock(&r.engines[2].seen).up = true;
        assert_eq!((r.start("one"), r.start("two")), (Place::At(2), Place::At(1)));
        // Another has taken its old address, and nothing has been heard from the third yet.
        lock(&r.engines[0].seen).name = Some("c".into());
        let third = |name: Option<&str>| lock(&r.engines[2].seen).name = name.map(String::from);
        third(None);
        assert_eq!((r.start("one"), r.start("three")), (Place::Unknown, Place::At(1)));
        third(Some("a"));
        assert_eq!(r.start("one"), Place::At(2));
    }

    #[test]
    fn a_game_is_only_waited_for_where_it_may_have_begun() {
        let on = |tables: u64| json!({"tables": tables, "load": 0.1, "threads": 4, "closing": false});
        let r = router(&[("a", true, on(5)), ("b", true, on(60))]);
        let to = |token: &str| (r.start(token), r.start(token));
        assert_eq!((to("one"), to("two")), ((Place::At(0), Place::At(0)), (Place::At(0), Place::At(0))));
        assert!(r.sends("one", 0));
        lock(&r.engines[0].seen).up = false;
        // There is no connection to it now. One had been sent there.
        r.forget("one", None);
        r.forget("two", None);
        assert_eq!((to("one"), to("two")), ((Place::At(0), Place::At(0)), (Place::At(1), Place::At(1))));
        // One engine said no, and it was the other that may have begun it.
        r.forget("one", Some(1));
        assert_eq!(r.start("one"), Place::At(0));
        // That one said no as well.
        r.forget("one", Some(0));
        assert_eq!(r.start("one"), Place::At(1));
    }

    #[test]
    fn a_game_that_is_asked_for_twice_goes_to_one_engine_though_the_first_says_no() {
        let on = || json!({"tables": 0, "load": 0.1, "threads": 4, "closing": false});
        for sent in [true, false] {
            let r = router(&[("a", true, on()), ("b", true, on()), ("c", true, on())]);
            assert_eq!((r.start("one"), r.start("one")), (Place::At(0), Place::At(0)));
            assert!(r.sends("one", 0));
            r.closes(0);
            r.forget("one", Some(0));
            assert_eq!(r.start("one"), Place::At(1));
            if sent {
                assert!(r.sends("one", 1));
            }
            // Only now could the second be on its way to where the first was.
            assert!(!r.sends("one", 0) && r.sends("", 0));
            r.forget("one", Some(0));
            // The third has more to spare.
            assert_eq!((r.start("one"), r.start("two")), (Place::At(1), Place::At(2)), "{sent}");
        }
    }

    #[test]
    fn a_game_is_found_by_its_id() {
        let r = router(&[("a", false, json!({})), ("", true, json!({})), ("a", true, json!({}))]);
        // Moved to another address: the one that is up has it.
        assert_eq!(r.find(&ids::new("a")), Place::At(2));
        assert_eq!(r.find(&ids::new("")), Place::At(1));
        assert!(matches!(r.find(&ids::new("b")), Place::Nowhere(w) if w.contains("engine b")));
        assert!(matches!(r.find("nonsense"), Place::Nowhere(_)));
        // Neither is, and it is asked for where it was last.
        lock(&r.engines[2].seen).up = false;
        for last in [0, 2] {
            lock(&r.engines[last].seen).since = Instant::now();
            assert_eq!(r.find(&ids::new("a")), Place::At(last));
        }
        // Nobody waits for one that has been away for too long.
        [0, 2].iter().for_each(|i| lock(&r.engines[*i].seen).since = Instant::now().checked_sub(Duration::from_secs(61)).unwrap());
        assert!(matches!(r.find(&ids::new("a")), Place::Nowhere(w) if w.contains("engine a, which has not come back")));
        let r = router(&[("a", true, json!({})), ("?", false, json!({}))]);
        assert_eq!(r.find(&ids::new("b")), Place::Unknown);
    }

    #[test]
    fn an_engine_whose_address_another_has_taken_may_come_back_at_the_next() {
        let r = router(&[("a", true, json!({"closing": false})), ("b", true, json!({"closing": false})), ("?", false, Value::Null)]);
        let long_ago = Instant::now().checked_sub(Duration::from_secs(61)).unwrap();
        // Nothing was ever heard of the third, so nobody waits for that.
        lock(&r.engines[2].seen).since = long_ago;
        let game = ids::new("a");
        assert!(r.sends("one", 0));
        assert_eq!(r.heard(0, json!({"name": "c", "closing": false})), Ok(()));
        assert_eq!((r.find(&game), r.start("one")), (Place::Unknown, Place::Unknown));
        assert_eq!(r.heard(2, json!({"name": "a"})), Ok(()));
        assert_eq!((r.find(&game), r.start("one")), (Place::At(2), Place::At(2)));
        // It goes down there too, and once more another comes.
        r.down(2, "gone".into());
        assert_eq!(r.find(&game), Place::At(2));
        assert_eq!(r.heard(2, json!({"name": "d"})), Ok(()));
        assert_eq!(r.find(&game), Place::Unknown);
        lock(&r.ousted).insert("a".into(), long_ago);
        assert!(matches!(r.find(&game), Place::Nowhere(_)));
        // It has been at the first address of these two, and more lately at the second.
        let moved = router(&[("a", false, json!({})), ("a", true, json!({}))]);
        lock(&moved.engines[0].seen).since = long_ago;
        assert_eq!(moved.heard(1, json!({"name": "c"})), Ok(()));
        assert_eq!(moved.find(&game), Place::Unknown);
        // Or the other way round.
        lock(&moved.engines[0].seen).since = Instant::now();
        assert_eq!(moved.find(&game), Place::At(0));
        // Then another comes at the first as well. It is still where it was last that counts.
        let ago = |s: u64| Instant::now().checked_sub(Duration::from_secs(s)).unwrap();
        for (known, here, last) in [(1, 30, 1), (1, 61, 1), (30, 1, 1)] {
            lock(&moved.ousted).insert("a".into(), ago(known));
            {
                let mut s = lock(&moved.engines[0].seen);
                (s.name, s.up, s.since) = (Some("a".into()), false, ago(here));
            }
            assert_eq!(moved.heard(0, json!({"name": "d"})), Ok(()));
            assert_eq!(moved.find(&game), Place::Unknown);
            assert!(lock(&moved.ousted)["a"].elapsed() < Duration::from_secs(last + 20), "{known} {here}");
        }
        // One that had been away for that long by then is not waited for again.
        (r.down(1, "gone".into()), lock(&r.engines[1].seen).since = long_ago);
        assert_eq!(r.heard(1, json!({"name": "e"})), Ok(()));
        assert!(matches!(r.find(&ids::new("b")), Place::Nowhere(_)));
    }

    #[test]
    fn every_reason_not_to_use_an_engine_is_known() {
        let r = router(&[("a", true, json!({})), ("?", false, Value::Null)]);
        let whys = || lock(&r.engines[1].seen).why.clone();
        let shown = || r.status()["engines"][1]["why"].clone();
        assert_eq!(shown(), Value::Null);
        let off = |why: &str| r.down(1, why.into());
        off("off");
        assert_eq!(shown(), "off");
        // It comes up, by the name of the first.
        let twice = r.heard(1, json!({"name": "a"})).unwrap_err();
        assert!(twice.contains("engine a too") && !r.is_up(1));
        off(&twice);
        assert_eq!((shown(), whys().len()), (json!(twice), 2));
        // That is known already.
        off("off");
        assert_eq!((shown(), whys().len()), (json!("off"), 2));
        assert!(r.heard(1, json!({"error": "what?"})).is_err());
        assert_eq!(r.heard(1, json!({"name": "b"})), Ok(()));
        assert!(r.is_up(1) && whys().is_empty() && shown().is_null());
    }

    #[test]
    fn somebody_who_may_not_see_a_game_does_not_end_it() {
        let game = |users: &[&str]| Known { is_table: false, users: users.iter().map(|u| (u.to_string(), Hears::default())).collect() };
        let mut games = HashMap::from([("one".into(), game(&["ann", "bob"])), ("two".into(), game(&["ann"]))]);
        forget(&mut games, "one", "ann");
        forget(&mut games, "two", "ann");
        assert!(games["one"].users.keys().eq(["bob"]) && !games.contains_key("two"));
    }

    /// A client of an engine that is up, and what it is sent.
    fn client() -> (Client, Arc<Mutex<Vec<Value>>>) {
        client_of(&["a"])
    }
    fn client_of(engines: &[&str]) -> (Client, Arc<Mutex<Vec<Value>>>) {
        let heard: Arc<Mutex<Vec<Value>>> = Default::default();
        let to = heard.clone();
        let out: Out = Arc::new(move |b| lock(&to).push(serde_json::from_slice(&b).unwrap()));
        let router = Arc::new(router(&engines.iter().map(|e| (*e, true, json!({}))).collect::<Vec<_>>()));
        let c = Client {
            router, out, lines: engines.iter().map(|e| Mutex::new(Line { name: e.to_string(), ..Default::default() })).collect(), deaf: Default::default(), users: Default::default(), games: Default::default(),
            waiting: Default::default(), own: Default::default(), done: Default::default(),
        };
        (c, heard)
    }
    /// A connection, and its other end.
    fn pair() -> (TcpStream, TcpStream) {
        let on = TcpListener::bind("127.0.0.1:0").unwrap();
        let one = TcpStream::connect(on.local_addr().unwrap()).unwrap();
        (one, on.accept().unwrap().0)
    }
    /// Has its engine answer so many requests of this kind, and what the client makes of that. A reply is
    /// what comes after its id, and the engine says something else before the first. Gives what else it was
    /// asked meanwhile.
    fn answered(c: &Client, op: &str, n: usize, make: impl FnOnce(&Client), first: &str, reply: impl Fn(&Value) -> String) -> Vec<Value> {
        let (to, mut engine) = pair();
        // Not for ever, if it is asked for less than it is to be.
        engine.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        lock(&c.lines[0]).out = Some(to.try_clone().unwrap());
        make(c);
        let mut more = BufReader::new(engine.try_clone().unwrap()).lines().map(|l| serde_json::from_str::<Value>(&l.unwrap()).unwrap());
        let (mut asked, mut others) = (vec![], vec![]);
        while asked.len() < n {
            let r = more.next().unwrap();
            if r["op"] == op { asked.push(r) } else { others.push(r) }
        }
        engine.write_all(first.as_bytes()).unwrap();
        for r in asked {
            engine.write_all(format!("{{\"id\":{},{}}}\n", r["id"], reply(&r)).as_bytes()).unwrap();
        }
        drop((engine, more));
        c.read(0, to);
        others
    }
    /// An event as an engine writes it.
    fn event_for(user: &str, method: &str, id: &str, data: &str) -> String {
        format!("{{\"event\":\"callback\",\"user\":{},\"method\":\"{method}\",\"objectId\":\"{id}\",\"messageId\":5,\"data\":{data}}}\n", json!(user))
    }
    /// The games it knows, and for whom they are not over.
    fn known(c: &Client) -> Vec<(String, Vec<String>)> {
        let on = |g: &Known| g.users.iter().filter(|x| !x.1.over).map(|x| x.0.clone()).collect::<Vec<_>>();
        let mut out: Vec<_> = lock(&c.games).iter().map(|(id, g)| (id.clone(), on(g))).filter(|x| !x.1.is_empty()).collect();
        out.sort();
        out
    }

    #[test]
    fn whoever_wants_no_events_gets_none() {
        let (c, heard) = client();
        let game = ids::new("a");
        c.remember(&game, "ann", true);
        let quiet = |c: &Client| c.handle(json!({"id": 1, "op": "hello", "events": false}));
        // An engine that there is no connection to yet is told once there is one.
        quiet(&c);
        assert!(lock(&c.lines[0]).asked.is_empty() && c.hello()["events"] == false);
        // The others are told now.
        let told = answered(&c, "ping", 1, |c| (quiet(c), c.tell(&mut lock(&c.lines[0]), json!({"op": "ping"}), Asked::Quiet)).1, &format!("{}\n", server::removed(&game)), |_| "\"result\":{},\"ok\":true".into());
        assert_eq!(told.iter().map(|r| (&r["op"], &r["events"])).collect::<Vec<_>>(), [(&json!("hello"), &json!(false))]);
        // Nor does it hear from the router how a game ends.
        c.remember(&game, "ann", true);
        c.over(&game, LOST);
        assert!(known(&c).is_empty() && lock(&heard).iter().all(|r| r["ok"] == true));
        let (c, _) = client();
        c.handle(json!({"id": 1, "op": "hello"}));
        assert_eq!(c.hello()["events"], true);
    }

    #[test]
    fn a_table_that_an_engine_does_not_take_goes_to_another() {
        let (c, heard) = client_of(&["a", "b"]);
        let table = json!({"id": 1, "op": "createTable", "user": "ann", "gameType": "x"});
        let refused = |why: &str| drop(answered(&c, "createTable", 1, |c| c.handle(table.clone()), "", |_| format!("\"ok\":false,\"error\":\"{why}\"")));
        let (to, other) = pair();
        lock(&c.lines[1]).out = Some(to);
        refused(server::FULL);
        let mut line = String::new();
        BufReader::new(other).read_line(&mut line).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&line).unwrap(), table);
        assert!(lock(&heard).is_empty());
        // The next time there is no other. Anything else that is wrong is for the client.
        let wrong = format!("no game type {}", server::FULL);
        for why in [server::FULL, &wrong] {
            c.router.heard(0, json!({"name": "a", "closing": false})).unwrap();
            c.router.closes(1);
            refused(why);
        }
        assert_eq!(lock(&heard).iter().map(|r| r["error"].as_str().unwrap()).collect::<Vec<_>>(), ["no engine takes new tables now", &wrong]);
    }

    #[test]
    fn whoever_asked_an_engine_that_goes_down_is_told() {
        let (c, heard) = client();
        let ask = |c: &Client| {
            c.handle(json!({"id": 1, "op": "watch", "user": "ann", "gameId": ids::new("a")}));
            c.handle(json!({"id": 2, "op": "createTable", "user": "ann"}));
        };
        answered(&c, "nothing", 0, ask, "", |_| String::new());
        c.broke(0);
        let mut all: Vec<_> = lock(&heard).iter().map(|r| (r["id"].as_u64().unwrap(), r["error"].as_str().unwrap().to_string())).collect();
        all.sort();
        assert!(all.len() == 2 && all[0].1 == AWAY && all[1].1.contains("went down over this"), "{all:?}");
    }

    #[test]
    fn a_connection_from_before_the_router_lost_its_own_is_cut() {
        let (c, _) = client();
        let ago = |ms: u64| Instant::now().checked_sub(Duration::from_millis(ms));
        let (to, _engine) = pair();
        lock(&c.lines[0]).out = Some(to);
        let is_cut = |began: Option<Instant>, parted: Option<Instant>| {
            (lock(&c.lines[0]).began, lock(&c.router.engines[0].seen).parted) = (began, parted.map(|at| (at, READ)));
            // The engine has come back since, which says nothing of a connection from before.
            lock(&c.router.engines[0].seen).up = false;
            c.router.heard(0, json!({"name": "a"})).unwrap();
            c.tick();
            let l = lock(&c.lines[0]);
            let mut at = l.out.as_ref().unwrap();
            at.write_all(b"x").is_err()
        };
        assert!(!is_cut(ago(9000), None));
        assert!(!is_cut(ago(2000), ago(5000)));
        // There may be something to be read yet.
        assert!(!is_cut(ago(9000), ago(1)));
        assert!(is_cut(ago(9000), ago(5000)));
        // There is nothing to be read from one that is silent, and somebody may be waiting for it.
        let is_stale = |end: End| {
            let before = Instant::now();
            std::thread::sleep(Duration::from_millis(1));
            c.router.parted(0, end);
            (c.router.is_stale(0, before), c.router.is_stale(0, Instant::now()))
        };
        assert_eq!((is_stale(End::Closed), is_stale(End::Silent)), ((false, false), (true, false)));
    }

    #[test]
    fn an_engine_is_followed_until_it_hangs_up() {
        let on = TcpListener::bind("127.0.0.1:0").unwrap();
        let r = Router::of(vec![on.local_addr().unwrap().to_string()], None, Duration::from_secs(60));
        let hears = |status: Value| {
            let engine = on.try_clone().unwrap();
            let answers = std::thread::spawn(move || {
                let mut to = engine.accept().unwrap().0;
                let mut asked = BufReader::new(to.try_clone().unwrap()).lines().map(|l| serde_json::from_str::<Value>(&l.unwrap()).unwrap());
                for (op, said) in [("hello", json!({})), ("status", status)] {
                    let r = asked.next().unwrap();
                    assert_eq!(r["op"], op);
                    to.write_all(format!("{{\"id\":{},\"result\":{said},\"ok\":true}}\n", r["id"]).as_bytes()).unwrap();
                }
            });
            let end = r.follow(0);
            answers.join().unwrap();
            end
        };
        assert!(matches!(hears(json!({"cards": 3})), End::Down(why) if why == "it is not an engine"));
        assert!(!r.is_up(0) && lock(&r.engines[0].seen).parted.is_none());
        // It is up until it is known not to be. What was connected to it before is not to be trusted.
        let before = Instant::now();
        assert!(matches!(hears(json!({"name": "a"})), End::Closed));
        // That is known at once, and not when it is next asked: what connects to it from then on is fine.
        assert!(before.elapsed() < Duration::from_secs(1));
        assert!(r.is_up(0) && lock(&r.engines[0].seen).parted.is_some_and(|(at, _)| before < at));
    }

    #[test]
    fn a_client_is_only_connected_to_engines_that_are_up() {
        let on = TcpListener::bind("127.0.0.1:0").unwrap();
        on.set_nonblocking(true).unwrap();
        let (mut c, _) = client();
        c.router = Arc::new(router(&[(&on.local_addr().unwrap().to_string(), false, json!({}))]));
        lock(&c.router.engines[0].seen).name = Some("a".into());
        let c = Arc::new(c);
        let it = c.clone();
        let holds = std::thread::spawn(move || it.hold(0));
        // It listens, and is not the engine it should be.
        std::thread::sleep(Duration::from_millis(300));
        assert!(on.accept().is_err());
        c.router.heard(0, json!({"name": "b"})).unwrap();
        soon(|| lock(&c.lines[0]).out.is_some());
        assert!(on.accept().is_ok());
        assert_eq!(lock(&c.lines[0]).name, "b");
        c.done.store(true, Ordering::SeqCst);
        c.cut(0);
        holds.join().unwrap();
    }

    #[test]
    fn players_hear_that_a_game_is_lost_once_its_engine_has_been_away_for_too_long() {
        let (c, heard) = client();
        let (game, table) = (ids::new("a"), ids::new("a"));
        ["ann", "bob"].iter().for_each(|u| c.remember(&game, u, false));
        c.remember_table(&table, "eve");
        c.router.down(0, "gone".into());
        c.broke(0);
        c.tick();
        let asks = |c: &Client| ["snapshot", "watch"].iter().for_each(|op| c.handle(json!({"id": op, "op": op, "user": "ann", "gameId": game})));
        asks(&c);
        // It may come back.
        assert_eq!(std::mem::take(&mut *lock(&heard)), [json!({"id": "watch", "ok": false, "error": AWAY})]);
        lock(&c.router.engines[0].seen).since = Instant::now().checked_sub(Duration::from_secs(61)).unwrap();
        c.tick();
        c.tick();
        let mut said: Vec<_> = std::mem::take(&mut *lock(&heard)).into_iter().map(|e| (e["user"].to_string(), e["method"].clone(), e["objectId"].clone(), e["data"].clone())).collect();
        said.sort_by_key(|e| e.0.clone());
        let over = |user: &str| (json!(user).to_string(), json!("GAME_OVER"), json!(game), json!({"message": LOST}));
        // The snapshot had been waiting for it.
        assert_eq!(said, [over("ann"), over("bob"), (json!("eve").to_string(), json!("SHOW_USERMESSAGE"), json!(table), json!(["Table", NO_TABLE])), ("null".into(), Value::Null, Value::Null, Value::Null)]);
        assert!(known(&c).is_empty());
        // Whoever asks from now on is told so at once.
        asks(&c);
        assert!(lock(&heard).len() == 2 && lock(&heard).iter().all(|r| r["ok"] == false && r["error"].as_str().unwrap().ends_with("is on engine a, which has not come back")));
    }

    #[test]
    fn whoever_sits_at_a_table_hears_that_it_is_gone() {
        let table = ids::new("a");
        let comes = |method: &str, user: &str, data: Value| format!("{{\"event\":\"callback\",\"user\":\"{user}\",\"method\":\"{method}\",\"objectId\":\"{table}\",\"messageId\":5,\"data\":{data}}}\n");
        let sit = |c: &Client| {
            answered(c, "createTable", 1, |c| c.handle(json!({"id": 1, "op": "createTable", "user": "ann"})), "", |_| format!("\"result\":{{\"tableId\":\"{table}\"}},\"ok\":true"));
            answered(c, "nothing", 0, |_| {}, &(comes("JOINED_TABLE", "bob", json!({})) + &comes("JOINED_TABLE", "eve", json!({}))), |_| String::new());
        };
        let of = |users: &[&str]| vec![(table.clone(), users.iter().map(|u| u.to_string()).collect::<Vec<_>>())];
        // What the engine says after it was away, who is told, and who still sits there.
        for (said, told, left) in [(fate::ON, vec![], of(&["ann", "bob", "eve"])), (fate::REMOVED, vec![], vec![]), (fate::LOST, vec!["ann", "bob", "eve"], vec![])] {
            let (c, heard) = client();
            sit(&c);
            assert_eq!(known(&c), of(&["ann", "bob", "eve"]));
            c.broke(0);
            lock(&heard).clear();
            answered(&c, "fate", 3, |c| c.tick(), "", |r| {
                assert_eq!(r["gameId"], table.as_str());
                format!("\"result\":{{\"fate\":\"{said}\"}},\"ok\":true")
            });
            assert_eq!(known(&c), left, "{said}");
            assert_eq!(lock(&heard).iter().map(|e| (e["user"].as_str().unwrap().to_string(), e["data"][1] == NO_TABLE)).collect::<Vec<_>>(), told.iter().map(|u| (u.to_string(), true)).collect::<Vec<_>>());
        }
        // The match has started. Ann had no seat, bob has missed it, and eve hears of it before the answer.
        let (c, heard) = client();
        sit(&c);
        c.broke(0);
        lock(&heard).clear();
        let game = ids::new("a");
        let start = |user: &str| json!({"gameId": game, "playerId": format!("{user}'s")});
        answered(&c, "fate", 3, |c| c.tick(), &comes("START_GAME", "eve", start("eve")), |r| {
            let user = r["user"].as_str().unwrap();
            format!("\"result\":{},\"ok\":true", json!({"fate": fate::BEGUN, "start": if user == "ann" { Value::Null } else { start(user) }}))
        });
        assert_eq!(known(&c), [(game.clone(), vec!["bob".to_string(), "eve".into()])]);
        assert_eq!(lock(&heard).iter().map(|e| (&e["method"], &e["objectId"], &e["user"], &e["data"])).collect::<Vec<_>>(), [
            (&json!("START_GAME"), &json!(table), &json!("eve"), &start("eve")),
            (&json!("START_GAME"), &json!(table), &json!("bob"), &start("bob")),
        ]);
        // Eve gets up, ann may not take the table away, and then the match starts for bob, or ann may after all.
        let ask = |c: &Client, op: &str, user: &str, done: bool| drop(answered(c, op, 1, |c| c.handle(json!({"id": 1, "op": op, "user": user, "tableId": table})), "", |_| format!("\"result\":{{\"done\":{done}}},\"ok\":true")));
        let (c, _) = client();
        sit(&c);
        ask(&c, "leaveTable", "eve", true);
        ask(&c, "removeTable", "ann", false);
        assert_eq!(known(&c), of(&["ann", "bob"]));
        answered(&c, "nothing", 0, |_| {}, &comes("START_GAME", "bob", start("bob")), |_| String::new());
        let mut all = [of(&["ann"]), vec![(game, vec!["bob".to_string()])]].concat();
        all.sort();
        assert_eq!(known(&c), all);
        // The engine is asked whether that is nothing to ann, once she would have heard of it.
        assert!(matches!(lock(&c.games)[&table].users["ann"].due, Due::At(at) if at > Instant::now()));
        // That is no reason to wait for whoever is to be asked about already.
        c.remember_table(&table, "eve");
        c.mark(&table, "ann", Due::Asked);
        c.starts(&table, "g", "eve");
        assert_eq!(lock(&c.games)[&table].users["ann"].due, Due::Asked);
        ask(&c, "removeTable", "ann", true);
        assert!(known(&c).iter().all(|k| k.0 != table));
    }

    #[test]
    fn whoever_is_being_asked_about_still_hears_how_a_game_ended() {
        let (c, heard) = client();
        let game = ids::new("a");
        c.remember(&game, "ann", true);
        // The engine takes the question, and says that the table is gone before it answers.
        answered(&c, "fate", 1, |c| c.tick(), &format!("{}\n", server::removed(&game)), |_| format!("\"result\":{{\"fate\":\"{}\"}},\"ok\":true", fate::DROPPED));
        assert_eq!(lock(&heard).iter().filter(|e| e["method"] == "GAME_OVER").map(|e| (e["user"].clone(), e["data"]["message"].clone())).collect::<Vec<_>>(), [(json!("ann"), json!(ENDED))]);
        // An engine that goes down over the question is asked again, though another has its address then.
        c.remember(&game, "ann", true);
        let (to, _engine) = pair();
        lock(&c.lines[0]).out = Some(to);
        c.tick();
        assert_eq!(lock(&c.games)[&game].users["ann"].due, Due::Asked);
        lock(&c.lines[0]).name = "b".into();
        c.broke(0);
        assert!(matches!(lock(&c.games)[&game].users["ann"].due, Due::At(_)));
        // And so is one that has only just shown them the game.
        c.remember(&game, "ann", false);
        c.mark(&game, "ann", Due::Not);
        lock(&c.lines[0]).name = "a".into();
        c.router.heard(0, json!({"name": "c"})).unwrap();
        c.broke(0);
        assert!(matches!(lock(&c.games)[&game].users["ann"].due, Due::At(_)));
    }

    #[test]
    fn a_game_is_forgotten_once_its_engine_has_removed_its_table() {
        let (c, heard) = client();
        ["hers", "his"].iter().for_each(|g| c.remember(g, "ann", false));
        // Whoever removed it, this client only hears that it is gone.
        answered(&c, "removeTable", 0, |_| {}, &format!("{}\n", server::removed("hers")), |_| String::new());
        assert_eq!(known(&c), [("his".to_string(), vec!["ann".to_string()])]);
        lock(&heard).clear();
        ["hers", "his"].iter().for_each(|g| c.over(g, LOST));
        assert!(lock(&heard).iter().map(|e| &e["objectId"]).eq(["his"]));
    }

    #[test]
    fn everybody_hears_of_the_end_of_a_game_for_themselves() {
        let (c, _) = client();
        let game = ids::new("a");
        let over = |user: &str| event_for(user, "GAME_OVER", &game, "{}");
        let says = |said: &str| answered(&c, "nothing", 0, |_| {}, said, |_| String::new());
        // Ann may have missed something. Whoever is told next, the others may not be, if the engine goes down then.
        c.remember(&game, "ann", true);
        ["bob \"b\"", "max"].iter().for_each(|u| c.remember(&game, u, false));
        for (said, left) in [(over("eve"), vec!["ann", "bob \"b\"", "max"]), (over("bob \"b\""), vec!["ann", "max"]), (format!("{}\n", server::removed(&game)), vec!["ann"])] {
            says(&said);
            assert_eq!(known(&c), [(game.clone(), left.into_iter().map(String::from).collect())], "{said}");
        }
        says(&over("ann"));
        assert!(known(&c).is_empty());
    }

    #[test]
    fn a_game_that_goes_on_after_its_end_is_known_again() {
        let (c, heard) = client();
        let game = ids::new("a");
        let says = |said: &str| {
            answered(&c, "nothing", 0, |_| {}, said, |_| String::new());
            known(&c).into_iter().flat_map(|g| g.1).collect::<Vec<_>>()
        };
        let shown = |user: &str, method: &str| says(&event_for(user, method, &game, &json!("x".repeat(1000)).to_string()));
        ["ann", "eve"].iter().for_each(|u| c.remember(&game, u, false));
        // Nobody else hears of it because of that, and an error may well come after the end.
        for (user, method, ann) in [("ann", "GAME_OVER", false), ("ann", "GAME_ERROR", false), ("bob", "GAME_INIT", false), ("ann", "GAME_INIT", true), ("ann", "GAME_OVER", false), ("ann", "GAME_ASK", true)] {
            assert_eq!(shown(user, method), if ann { vec!["ann", "eve"] } else { vec!["eve"] }, "{user} {method}");
        }
        assert!(!server::shows("GAME_OVER"));
        // What the engine is to be asked does not change by that.
        let due = Due::At(Instant::now() + AGAIN);
        c.mark(&game, "eve", due);
        shown("eve", "GAME_UPDATE");
        assert_eq!(lock(&c.games)[&game].users["eve"].due, due);
        // Once the engine is back it is asked for whoever has heard the end too, and is told that they have. By
        // then it may be the next one, which has the game on and shows it after its answer. Until it does, the
        // game may still be lost, which is no news to them.
        for (fate, known_to, told) in [(fate::OVER, vec!["eve"], None), (fate::ON, vec!["eve"], None), (fate::LOST, vec![], Some("eve"))] {
            ["ann", "eve"].iter().for_each(|u| c.remember(&game, u, false));
            assert_eq!(known(&c), [(game.clone(), ["ann", "eve"].map(String::from).into())]);
            shown("ann", "GAME_OVER");
            lock(&heard).clear();
            c.broke(0);
            let over = Mutex::new(vec![]);
            answered(&c, "fate", 2, |c| c.tick(), "", |r| {
                lock(&over).push((r["user"].clone(), r["over"].clone()));
                format!("\"result\":{{\"fate\":\"{fate}\"}},\"ok\":true")
            });
            assert_eq!(*lock(&over), [(json!("ann"), json!(true)), (json!("eve"), json!(false))]);
            assert_eq!(known(&c).into_iter().flat_map(|g| g.1).collect::<Vec<_>>(), known_to, "{fate}");
            assert!(lock(&heard).iter().map(|e| e["user"].as_str().unwrap()).eq(told), "{fate}");
            if fate == fate::ON {
                assert_eq!(shown("ann", "GAME_UPDATE"), ["ann", "eve"]);
            }
        }
    }

    #[test]
    fn a_game_that_is_gone_or_was_left_is_not_known_again() {
        let (c, _) = client();
        let game = ids::new("a");
        let late = |u: &str| event_for(u, "GAME_UPDATE", &game, "{}");
        let says = |said: String| drop(answered(&c, "nothing", 0, |_| {}, &said, |_| String::new()));
        // A move was being made when the owner of the table removed it, or when somebody went.
        for over in [true, false] {
            c.remember(&game, "ann", false);
            if over {
                says(event_for("ann", "GAME_OVER", &game, "{}"));
            }
            says(format!("{}\n{}", server::removed(&game), late("ann")));
            assert!(lock(&c.games).is_empty(), "{over}");
        }
        c.remember(&game, "eve", false);
        answered(&c, "stopWatching", 1, |c| c.handle(json!({"id": 1, "op": "stopWatching", "user": "eve", "gameId": game})), "", |_| "\"result\":{\"done\":true,\"left\":true},\"ok\":true".into());
        says(late("eve"));
        assert!(lock(&c.games).is_empty());
        // Somebody who has heard the end, but was to be asked about, has not missed anything.
        c.remember(&game, "ann", true);
        says(event_for("ann", "GAME_OVER", &game, "{}") + &server::removed(&game) + "\n");
        assert!(lock(&c.games).is_empty());
    }

    #[test]
    fn whoever_the_engine_does_not_know_any_more_is_logged_in_again_to_be_asked_about() {
        let (c, _) = client();
        let game = ids::new("a");
        let logins = |ok: bool| {
            c.remember(&game, "ann", true);
            let said = if ok { "\"result\":{\"fate\":\"on\"},\"ok\":true" } else { "\"ok\":false,\"error\":\"not logged in: ann\"" };
            answered(&c, "fate", 1, |c| c.tick(), "", |_| said.into()).iter().filter(|r| r["op"] == "login" && r["user"] == "ann").count()
        };
        assert_eq!([true, false, true, true].map(logins), [1, 0, 1, 0]);
    }

    #[test]
    fn whoever_is_not_let_in_to_watch_does_not_hear_of_a_game() {
        let (c, heard) = client();
        let game = ids::new("a");
        let make = |c: &Client| ["ann", "bob"].iter().for_each(|u| c.handle(json!({"id": u, "op": "watch", "user": u, "gameId": game})));
        answered(&c, "watch", 2, make, "", |r| {
            let said = if r["user"] == "ann" { json!({"done": true, "over": false}) } else { json!({"done": false, "error": server::CLOSED}) };
            format!("\"result\":{said},\"ok\":true")
        });
        assert_eq!(known(&c), [(game.clone(), vec!["ann".to_string()])]);
        lock(&heard).clear();
        c.over(&game, LOST);
        assert!(lock(&heard).iter().map(|e| &e["user"]).eq(["ann"]));
    }

    #[test]
    fn what_became_of_a_game_is_what_its_engine_says() {
        // Who is told what, and who still hears of the game. The players of one that ended while its table is
        // still there are shown that by the engine next.
        for (said, message, left) in [
            (Some(fate::ON), None, vec!["ann", "bob"]), (Some(fate::CLOSED), None, vec!["bob"]), (Some(fate::OVER), None, vec!["ann", "bob"]), (Some(fate::REMOVED), None, vec![]),
            (Some(fate::DROPPED), Some(ENDED), vec![]), (Some(fate::LOST), Some(LOST), vec![]),
            // An engine that refuses to answer says nothing about the game.
            (None, None, vec!["ann", "bob"]),
        ] {
            let (c, heard) = client();
            let game = ids::new("a");
            ["ann", "bob"].iter().for_each(|u| c.remember(&game, u, true));
            answered(&c, "fate", 2, |c| c.tick(), "", |r| {
                // It is closed to one of them only.
                let said = said.map(|s| if s == fate::CLOSED && r["user"] == "bob" { fate::ON } else { s });
                said.map_or("\"ok\":false,\"error\":\"no game\"".into(), |s| format!("\"result\":{{\"fate\":\"{s}\"}},\"ok\":true"))
            });
            assert_eq!(known(&c).into_iter().flat_map(|g| g.1).collect::<Vec<_>>(), left, "{said:?}");
            // Without an answer it asks again, and not at once.
            c.tick();
            let all: Vec<_> = lock(&c.games).values().flat_map(|g| g.users.values().map(|x| x.due)).collect();
            assert!(all.iter().all(|due| if said.is_none() { matches!(due, Due::At(at) if *at > Instant::now()) } else { *due == Due::Not }), "{said:?}");
            let told: Vec<_> = lock(&heard).iter().map(|e| (e["user"].clone(), e["objectId"].clone(), e["data"]["message"].clone())).collect();
            assert_eq!(told, message.iter().flat_map(|m| ["ann", "bob"].map(|u| (json!(u), json!(game), json!(m)))).collect::<Vec<_>>(), "{said:?}");
        }
    }

    #[test]
    fn everyone_who_asked_for_a_game_that_was_away_is_checked() {
        let (c, heard) = client();
        let game = ids::new("a");
        c.remember(&game, "ann", false);
        c.broke(0);
        c.remember(&game, "zed", true);
        answered(&c, "fate", 2, |c| c.tick(), "", |r| format!("\"result\":{{\"fate\":\"{}\"}},\"ok\":true", if r["user"] == "ann" { fate::ON } else { fate::CLOSED }));
        assert_eq!(known(&c), [(game.clone(), vec!["ann".to_string()])]);
        c.over(&game, LOST);
        assert!(lock(&heard).iter().map(|e| &e["user"]).eq(["ann"]));
    }

    #[test]
    fn whoever_stops_watching_does_not_hear_of_a_game_any_more() {
        let (c, _) = client();
        let game = ids::new("a");
        ["ann", "eve"].iter().for_each(|u| c.remember(&game, u, false));
        // The engine only lets go of eve. A player who has a seat goes on hearing of the game.
        let make = |c: &Client| ["ann", "eve"].iter().for_each(|u| c.handle(json!({"id": u, "op": "stopWatching", "user": u, "gameId": game})));
        answered(&c, "stopWatching", 2, make, "", |r| {
            let said = if r["user"] == "ann" { json!({"done": true}) } else { json!({"done": true, "left": true}) };
            format!("\"result\":{said},\"ok\":true")
        });
        assert_eq!(known(&c), [(game, vec!["ann".to_string()])]);
    }

    #[test]
    fn whoever_dials_again_can_wait_for_a_game_that_is_away() {
        let (c, heard) = client();
        lock(&c.router.engines[0].seen).up = false;
        let (game, since) = (ids::new("a"), Instant::now().checked_sub(PATIENCE).unwrap());
        // She has not logged in by this connection. No engine takes the others.
        for r in [json!({"user": "ann", "gameId": game}), json!({"user": "<b>x</b>", "gameId": game}), json!({"gameId": game}), json!({"user": "ann"})] {
            let mut r = r;
            (r["id"], r["op"]) = (json!(1), json!("snapshot"));
            c.pass(r, since);
        }
        let hers = [(game, vec!["ann".to_string()])];
        assert_eq!(known(&c), hers);
        {
            let heard = lock(&heard);
            assert!(heard[0]["ok"] == true && heard[0]["result"]["view"].is_null());
            assert_eq!(heard[1..].iter().map(|e| e["error"].as_str().unwrap()).collect::<Vec<_>>(), [NAME, "missing user", "missing gameId"]);
        }
        // Once it is back, the engine is asked, and knows for whom.
        lock(&c.router.engines[0].seen).up = true;
        let first = answered(&c, "fate", 1, |c| c.tick(), "", |r| {
            assert!(r["user"] == "ann" && r["gameId"] == hers[0].0);
            "\"result\":{\"fate\":\"on\"},\"ok\":true".into()
        });
        assert_eq!(first.iter().map(|r| (&r["op"], &r["user"])).collect::<Vec<_>>(), [(&json!("login"), &json!("ann"))]);
        assert_eq!(known(&c), hers);
    }

    #[test]
    fn whoever_has_waited_for_a_game_long_enough_is_answered_once_its_engine_goes_down() {
        let (c, heard) = client();
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        lock(&c.lines[0]).out = Some(TcpStream::connect(l.local_addr().unwrap()).unwrap());
        // The engine takes both, and hangs.
        for (id, since) in [(1, Instant::now()), (2, Instant::now().checked_sub(PATIENCE).unwrap())] {
            c.pass(json!({"id": id, "op": "snapshot", "user": "ann", "gameId": ids::new("a")}), since);
        }
        c.tick();
        assert!(lock(&heard).is_empty());
        // It is told how long they have waited already.
        let mut lines = BufReader::new(l.accept().unwrap().0).lines().map(|l| serde_json::from_str::<Value>(&l.unwrap()).unwrap());
        let mut waited = || lines.next().unwrap()["waited"].as_u64().unwrap();
        assert!(waited() < 5000 && waited() >= 5000);
        lock(&c.router.engines[0].seen).up = false;
        c.broke(0);
        c.tick();
        assert_eq!(lock(&heard).iter().map(|r| r["id"].clone()).collect::<Vec<_>>(), [2]);
        assert_eq!(lock(&c.waiting).len(), 1);
    }

    #[test]
    fn whoever_logs_in_again_does_so_at_the_engine() {
        let (c, _) = client();
        // What the engine is told before somebody asks it for something.
        let told = |again: bool| {
            let make = |c: &Client| {
                if again {
                    c.handle(json!({"id": 1, "op": "login", "user": "ann"}));
                }
                c.handle(json!({"id": 2, "op": "watch", "user": "ann", "gameId": ids::new("a")}));
            };
            let others = answered(&c, "watch", 1, make, "", |_| "\"result\":{\"done\":true},\"ok\":true".into());
            others.iter().map(|r| (r["op"].clone(), r["user"].clone())).collect::<Vec<_>>()
        };
        let login = [(json!("login"), json!("ann"))];
        assert_eq!(told(true), login);
        assert_eq!(told(false), []);
        // Another connection may have logged them out there.
        assert_eq!(told(true), login);
        // An engine that may have them hears that they go, whether it was told of them since or not.
        for again in [false, true] {
            let make = |c: &Client| {
                if again {
                    c.handle(json!({"id": 1, "op": "login", "user": "ann"}));
                }
                c.handle(json!({"id": 2, "op": "logout", "user": "ann"}));
                c.handle(json!({"id": 3, "op": "watch", "user": "ann", "gameId": ids::new("a")}));
            };
            let others = answered(&c, "watch", 1, make, "", |_| "\"ok\":false,\"error\":\"not logged in: ann\"".into());
            assert_eq!(others.iter().map(|r| (r["op"].clone(), r["user"].clone())).collect::<Vec<_>>(), [(json!("logout"), json!("ann"))], "{again}");
        }
    }

    #[test]
    fn everybody_hears_once_that_a_game_is_lost() {
        let (c, heard) = client();
        let game = ids::new("a");
        ["ann", "eve"].iter().for_each(|u| c.remember(&game, u, true));
        let event = |user: &str| event_for(user, "GAME_OVER", &game, "{}");
        let told = |heard: &Mutex<Vec<Value>>| std::mem::take(&mut *lock(heard)).into_iter().map(|e| (e["user"].clone(), e["method"].clone())).collect::<Vec<_>>();
        // The engine tells them both, and answers what the router asked after that.
        answered(&c, "fate", 2, |c| c.tick(), &(event("ann") + &event("eve")), |_| "\"result\":{\"fate\":\"lost\"},\"ok\":true".into());
        assert!(known(&c).is_empty());
        assert_eq!(told(&heard), ["ann", "eve"].map(|u| (json!(u), json!("GAME_OVER"))));
        // Nor does the router wait for it because somebody looks at how it ended, unless it has not.
        for over in [true, false] {
            for (op, said) in [("snapshot", format!("{{\"over\":{over},\"view\":{{}},\"prompt\":null,\"log\":[]}}")), ("watch", format!("{{\"done\":true,\"over\":{over}}}"))] {
                let ask = |c: &Client| c.handle(json!({"id": 1, "op": op, "user": "ann", "gameId": game}));
                if op == "snapshot" && over {
                    // They have seen it before.
                    c.remember(&game, "ann", false);
                }
                answered(&c, op, 1, ask, "", |_| format!("\"result\":{said},\"ok\":true"));
                assert_eq!(known(&c).is_empty(), over, "{op}");
                lock(&c.games).clear();
            }
        }
    }

    #[test]
    fn a_name_that_the_engines_refuse_is_refused_here() {
        let (c, heard) = client();
        for user in ["<b>x</b>", "ann"] {
            c.handle(json!({"id": 1, "op": "login", "user": user}));
        }
        let heard = lock(&heard);
        assert_eq!((&heard[0]["error"], heard[1]["ok"].as_bool()), (&json!(NAME), Some(true)));
        assert!(lock(&c.users).iter().eq(["ann"]));
    }

    #[test]
    fn a_line_is_told_by_its_start() {
        assert_eq!(reply_id(b"{\"id\":12,\"result\":{\"id\":3},\"ok\":true}\n"), Some("12"));
        assert_eq!(reply_id(b"{\"id\":\"router:4\",\"ok\":false,\"error\":\"x\"}\n"), Some("\"router:4\""));
        assert_eq!(reply_id(b"{\"event\":\"callback\"}\n"), None);
        let e = b"{\"event\":\"callback\",\"user\":\"a\\\"method\\\":\\\"b\",\"method\":\"GAME_OVER\",\"objectId\":\"east.1\",\"messageId\":5,\"data\":{}}\n";
        assert_eq!(event(e), Some(("GAME_OVER", "east.1")));
    }
}
