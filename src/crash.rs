//! Kills a server with games on, over and over, and checks that the next one has them all as they
//! were. The players here do what a game server does that uses this one: dial again, ask for each game, and go
//! on with whatever question they are then shown.
use crate::bots::{open_table, Bot};
use crate::disk;
use crate::door;
use crate::game::Seat;
use crate::ids;
use crate::live::{BROKEN, FAILED};
use crate::router;
use crate::server::{self, CLOSED};
use crate::tour::{of, question};
use crate::vm::value::Heap;
use crate::wire::Wire;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{mpsc::channel, LazyLock};
use std::time::{Duration, Instant};

type Res<T> = Result<T, String>;

/// What went wrong so far. It is printed when it is found, whatever comes after that.
#[derive(Default)]
pub struct Faults(usize);
impl Faults {
    pub fn push(&mut self, what: String) {
        println!("FAIL  {what}");
        self.0 += 1;
    }
    pub fn extend(&mut self, all: impl IntoIterator<Item = String>) {
        all.into_iter().for_each(|x| self.push(x));
    }
    /// Says how this went.
    pub fn check(&mut self, ok: bool, what: String) {
        if ok { println!("ok    {what}") } else { self.push(what) }
    }
    pub fn is_empty(&self) -> bool {
        self.0 == 0
    }
}

/// A server of its own process, so that nothing of it is left when it is killed.
pub struct Server {
    pub child: Child,
    pub at: String,
    args: Vec<String>,
    /// What it is started with, and what is said when dialing it.
    key: Option<String>,
    /// Whether it lets in players without that.
    players: bool,
}
/// How many games may begin late, in place of those that are over too soon.
pub const MOST_LATE: usize = 40;
/// The engine that is tested: this one, or with ENGINE_TESTED=path another build of it.
fn tested() -> Res<Command> {
    let path = crate::flags::path("ENGINE_TESTED").or(std::env::current_exe().ok()).ok_or("no engine")?;
    let mut c = Command::new(path);
    // What it is to do is said here, whatever is set for an engine that is used.
    for name in ["ENGINE_KEY", "ENGINE_PLAYERS", "ENGINE_NAME", "ENGINE_DIARY", "ENGINES", "BRIDGE_PORT"] {
        c.env_remove(name);
    }
    c.env("BRIDGE_HOST", "127.0.0.1").stdout(Stdio::null());
    Ok(c)
}
pub fn address() -> Res<String> {
    std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map(|a| a.to_string()).map_err(|e| e.to_string())
}
impl Server {
    /// Runs this command, listening at this address.
    pub fn start(at: &str, args: &[String], key: Option<&str>, players: bool) -> Res<Server> {
        LazyLock::force(&BEGAN);
        let mut c = tested()?;
        c.args(args).args(["--port", at.rsplit(':').next().unwrap()]).env("TRIP", "1");
        if let Some(k) = key {
            c.env("ENGINE_KEY", k).env("ENGINE_PLAYERS", if players { "1" } else { "0" });
        }
        let child = c.spawn().map_err(|e| format!("{} does not start: {e}", c.get_program().display()))?;
        Ok(Server { child, at: at.into(), args: args.to_vec(), key: key.map(String::from), players })
    }
    /// By the shell's own `kill`: a small system may have no other.
    pub fn signal(&self, s: &str) -> bool {
        Command::new("sh").args(["-c", &format!("kill {s} {}", self.child.id())]).status().is_ok_and(|s| s.success())
    }
    /// Kills it as the system would, with no chance to put anything in order.
    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
    pub fn again(&mut self) -> Res<()> {
        *self = Server::start(&self.at.clone(), &self.args.clone(), self.key.clone().as_deref(), self.players)?;
        Ok(())
    }
    /// Starts it again whenever it goes down, until `is_up` is content with it after at least one time.
    /// Gives what that has, and how often it was started.
    pub fn outlive<T>(&mut self, is_up: impl Fn(&mut Server) -> Res<T>) -> Res<(T, usize)> {
        let (until, mut starts) = (Instant::now() + returns(), 0);
        loop {
            let why = match is_up(self) {
                Ok(x) if starts > 0 => return Ok((x, starts)),
                // It may take a moment to go down.
                Ok(_) => "it is still up".into(),
                Err(e) => e,
            };
            if Instant::now() > until || starts > 5 {
                return Err(format!("after {starts} starts: {why}"));
            }
            if self.child.try_wait().is_ok_and(|x| x.is_some()) {
                self.again()?;
                starts += 1;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    pub fn dial(&mut self) -> Res<Wire> {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            match Wire::with(&self.at, self.key.as_deref(), true) {
                Ok(w) => return Ok(w),
                Err(e) if Instant::now() > until || self.child.try_wait().is_ok_and(|x| x.is_some()) => return Err(e),
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.kill();
    }
}
/// Plays a game again from its diary, by the engine that wrote it. Gives what is wrong with it.
pub fn replay(diary: &Path) -> Res<()> {
    let said = std::env::temp_dir().join(format!("convoke-engine-replay-{:x}", ids::random()));
    let to = std::fs::File::create(&said).map_err(|e| e.to_string())?;
    let too = to.try_clone().map_err(|e| e.to_string())?;
    let mut child = tested()?.arg("replay").arg(diary).stdout(to).stderr(too).spawn().map_err(|e| e.to_string())?;
    let (start, most) = (Instant::now(), returns());
    let end = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(end) => break Some(end),
            None if start.elapsed() > most => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let all = std::fs::read_to_string(&said).unwrap_or_default();
    let _ = std::fs::remove_file(&said);
    match end {
        None => return Err(format!("not through after {most:?}")),
        Some(end) if end.success() => return Ok(()),
        _ => {}
    }
    Err(reason(&all))
}
/// The first thing that `replay` found wrong, of all that it says.
fn reason(all: &str) -> String {
    let mut lines = all.lines().skip_while(|l| !(l.starts_with("after move") || l.starts_with("error: ") || l.contains(": GAME_ERROR ") || l.contains(PANICKED)));
    match lines.next() {
        // What happened is in the line after the one that says where.
        Some(l) if l.contains(PANICKED) => format!("{l} {}", lines.next().unwrap_or_default()),
        Some(l) => l.into(),
        None => all.lines().last().unwrap_or("it says nothing").into(),
    }
}
const PANICKED: &str = " panicked at ";

/// When the first server was started here.
static BEGAN: LazyLock<Instant> = LazyLock::new(Instant::now);
/// How long games may take to come back. That is no longer than they took to play, computers' thoughts included.
/// It grows while somebody waits, so it is to be asked for once, before that.
pub fn returns() -> Duration {
    BEGAN.elapsed().max(Duration::from_secs(180))
}
/// What is wrong with something that needs a game to look at, if there is none any more.
pub fn none_on(what: &str) -> String {
    format!("{what}: every game was over by then, so none could come back")
}
/// How a game has ended whose table this took away, which is nothing its players hear.
const TAKEN: &str = "its table was taken away";

/// Whether a game that has ended like this was won by somebody or left by everybody, and neither lost nor stopped.
pub fn is_played(end: &str) -> bool {
    ![router::LOST, router::ENDED, server::LOST, server::STOPPED, server::ABANDONED, door::GONE].contains(&end) && !end.starts_with(BROKEN)
}

/// Whether the bridge's protocol refused this for want of the engines' key, and not for something else.
fn wants_key<T>(r: Res<T>) -> bool {
    r.is_err_and(|e| e.contains("wants its key"))
}

/// People at many tables, by either protocol, and how they play on while part of what is behind them is down.
pub trait Plays {
    /// How many answers from this table were taken.
    fn answers(&self, table: usize) -> usize;
    /// Whether the game there has ended, in whatever way.
    fn has_ended(&self, table: usize) -> bool;
    /// Whether it was played to its end.
    fn is_played(&self, table: usize) -> bool;
    /// Whether the game there has gone on since it had so many: one more that was taken leads to another
    /// question, which is answered as well, or to the end of the game.
    fn has_gone_on(&self, table: usize, before: usize) -> bool {
        self.answers(table) > before + 1 || self.is_played(table)
    }
    fn play_for(&mut self, long: Duration) -> Res<()>;

    fn answered(&self, of: &[usize]) -> Vec<usize> {
        of.iter().map(|t| self.answers(*t)).collect()
    }
    /// How many of these games have gone on since they had so many answers.
    fn gone_on(&self, of: &[usize], before: &[usize]) -> usize {
        of.iter().zip(before).filter(|(t, b)| self.has_gone_on(**t, **b)).count()
    }
    /// Plays until each of these games has gone on since it had so many answers, or has ended without that,
    /// but no longer than this. Gives how many have gone on, and how long that took.
    fn go_on(&mut self, of: &[usize], before: &[usize], most: Duration) -> Res<(usize, Duration)> {
        let start = Instant::now();
        loop {
            let done = of.iter().zip(before).all(|(t, b)| self.has_ended(*t) || self.has_gone_on(*t, *b));
            if done || start.elapsed() > most {
                return Ok((self.gone_on(of, before), start.elapsed()));
            }
            self.play_for(Duration::from_millis(50))?;
        }
    }
    /// Plays until each of these games has ended, or so many seconds have passed since then.
    fn play_out(&mut self, of: &[usize], start: Instant, long: u64) -> Res<()> {
        while of.iter().any(|t| !self.has_ended(*t)) && start.elapsed() < Duration::from_secs(long) {
            self.play_for(Duration::from_millis(100))?;
        }
        Ok(())
    }
    /// Plays for a second, or until one of these has gone on, where somebody may have to wait for a computer
    /// first, but no longer than this, or than one is on. Gives how many have gone on.
    fn play_meanwhile(&mut self, of: &[usize], most: Duration) -> Res<usize> {
        let (start, before) = (Instant::now(), self.answered(of));
        loop {
            self.play_for(Duration::from_millis(50))?;
            let went = self.gone_on(of, &before);
            let enough = went > 0 || of.iter().all(|t| self.has_ended(*t));
            if start.elapsed() > if enough { Duration::from_secs(1) } else { most } {
                return Ok(went);
            }
        }
    }
}

#[derive(Default)]
struct Game {
    id: String,
    table: String,
    names: Vec<String>,
    players: HashMap<String, String>,
    /// The question that is open, as far as is known here.
    asked: Option<Value>,
    /// The log as the first player reads it.
    log: Vec<String>,
    /// How often its thread fell, other than by a trip, and what else the rules engine could not do.
    falls: usize,
    wrong: Vec<String>,
    /// Those that were taken.
    answers: usize,
    end: Option<String>,
    /// The last things that were heard and said, for when something goes wrong.
    trail: Vec<String>,
}
impl Game {
    fn is_played(&self) -> bool {
        self.end.as_deref().is_some_and(is_played)
    }
    /// What the rules engine could not do.
    fn faults(&self) -> Vec<String> {
        let falls = (self.falls > 0).then(|| format!("{} times: {FAILED}", self.falls));
        self.wrong.iter().cloned().chain(falls).collect()
    }
    fn note(&mut self, what: String) {
        if self.trail.len() > 400 {
            self.trail.drain(..200);
        }
        self.trail.push(what);
    }
}

struct Hub {
    wire: Wire,
    games: Vec<Game>,
    bots: HashMap<String, Bot>,
    rng: Heap,
    /// Why answers were not taken.
    refused: Vec<String>,
    /// Which game each request that has no reply yet is about.
    sent: HashMap<u64, usize>,
}
impl Plays for Hub {
    fn answers(&self, table: usize) -> usize {
        self.games[table].answers
    }
    fn has_ended(&self, table: usize) -> bool {
        self.games[table].end.is_some()
    }
    fn is_played(&self, table: usize) -> bool {
        self.games[table].is_played()
    }
    fn play_for(&mut self, long: Duration) -> Res<()> {
        self.play(long)
    }
}
impl Hub {
    /// Plays on until every game is back.
    fn whole(&mut self) -> Res<()> {
        let (start, most) = (Instant::now(), returns());
        while start.elapsed() < most {
            let s = self.wire.ask(json!({"op": "status"}))?;
            if s["returning"] == json!(0) && s["engines"].as_array().is_none_or(|e| e.iter().all(|e| e["up"] == true)) {
                return Ok(());
            }
            self.play(Duration::from_millis(100))?;
        }
        Err(format!("the games are not all back after {most:.1?}"))
    }
    /// Plays on until every game has begun.
    fn begun(&mut self) -> Res<()> {
        let until = Instant::now() + returns();
        while self.games.iter().any(|g| g.id.is_empty()) {
            if Instant::now() > until {
                return Err("a new game does not begin".into());
            }
            self.play(Duration::from_millis(50))?;
        }
        Ok(())
    }
    /// Goes on by another connection. What was asked by the last one has no reply any more.
    fn dialled(&mut self, wire: Wire) {
        self.wire = wire;
        self.sent.clear();
    }
    /// Takes what comes, be it an event or the reply to an answer.
    fn hear(&mut self, e: Value) {
        if let Some(id) = e["id"].as_u64() {
            let Some(i) = self.sent.remove(&id) else { return };
            if e["ok"] == true {
                self.games[i].answers += 1;
            } else {
                self.refused.push(of(&e, "error").into());
                self.games[i].note(format!("request {id} is refused: {}", of(&e, "error")));
            }
            return;
        }
        let (user, method) = (of(&e, "user").to_string(), of(&e, "method").to_string());
        let Some(g) = self.games.iter_mut().find(|g| g.names.contains(&user)) else { return };
        if !matches!(method.as_str(), "CHATMESSAGE" | "GAME_UPDATE") {
            g.note(format!("{method} #{} for {}", e["messageId"], &user[user.len() - 1..]));
        }
        match method.as_str() {
            "START_GAME" => {
                g.id = of(&e["data"], "gameId").into();
                g.players.insert(user, of(&e["data"], "playerId").into());
            }
            "CHATMESSAGE" if user == g.names[0] => g.log.push(line(&e["data"])),
            "GAME_ERROR" if user == g.names[0] => {
                let why = of(&e, "data");
                if why == FAILED { g.falls += 1 } else { g.wrong.push(why.into()) }
            }
            "GAME_OVER" => g.end = Some(of(&e["data"], "message").into()),
            _ if question(&e) => g.asked = Some(e),
            // Someone else is asked now.
            "GAME_UPDATE_AND_INFORM" if g.asked.as_ref().is_some_and(|q| of(q, "user") == user) => g.asked = None,
            _ => {}
        }
    }
    /// Answers whatever is open for this long, and gives an error as soon as the server is gone.
    fn play(&mut self, long: Duration) -> Res<()> {
        let until = Instant::now() + long;
        while Instant::now() < until {
            for i in 0..self.games.len() {
                let g = &mut self.games[i];
                let Some(q) = g.asked.take().filter(|_| g.end.is_none()) else { continue };
                let user = of(&q, "user").to_string();
                let (kind, v) = self.bots.entry(user.clone()).or_default().answer(of(&q, "method"), &q["data"], &mut self.rng);
                let n = self.wire.tell(json!({"op": "send", "user": user, "gameId": g.id, "kind": kind, "value": v, "playerId": g.players[&user]}))?;
                g.note(format!("{} answers #{} with {kind} {v}, request {n}", &user[user.len() - 1..], q["messageId"]));
                self.sent.insert(n, i);
            }
            match self.wire.next(Instant::now() + Duration::from_millis(5))? {
                Some(e) => self.hear(e),
                None if self.games.iter().all(|g| g.end.is_some()) => return Ok(()),
                None => {}
            }
        }
        Ok(())
    }
    /// The same while nothing is down or on its way back, so that no answer comes at a bad moment.
    fn play_well(&mut self, long: Duration, check: &mut dyn FnMut(bool, String)) -> Res<()> {
        let n = self.refused.len();
        self.play(long)?;
        let odd = self.refused.split_off(n);
        if !odd.is_empty() {
            check(false, format!("while every engine is up no answer is refused {odd:?}"));
        }
        Ok(())
    }
    /// Waits until nothing more comes, with the open questions left open. A reply is waited for, and a move
    /// that takes long. It is an error if a reply does not come, if nobody is asked anything in a game that is
    /// on, or if there is never a pause.
    fn settle(&mut self) -> Res<()> {
        self.settle_by(Instant::now() + returns())
    }
    fn settle_by(&mut self, until: Instant) -> Res<()> {
        loop {
            match self.wire.next(Instant::now() + Duration::from_millis(1500))? {
                Some(_) if Instant::now() > until => return Err("it does not come to rest".into()),
                Some(e) => self.hear(e),
                None => {
                    let stuck: Vec<usize> = (0..self.games.len()).filter(|i| self.games[*i].end.is_none() && self.games[*i].asked.is_none()).collect();
                    if self.sent.is_empty() && stuck.is_empty() {
                        return Ok(());
                    }
                    if Instant::now() > until {
                        for i in &stuck {
                            let Game { id, trail, .. } = &self.games[*i];
                            trail[trail.len().saturating_sub(60)..].iter().for_each(|l| println!("    game {i}, {id}: {l}"));
                        }
                        return Err(format!("there is no reply to {} answers, and nobody is asked anything in these games: {stuck:?}", self.sent.len()));
                    }
                }
            }
        }
    }
    /// What went wrong in the games and with the answers.
    fn faults(&self) -> Vec<String> {
        // The same question comes again after a move that the engine cannot make, until it gives the game up.
        let mut all: Vec<String> = self.games.iter().enumerate().flat_map(|(i, g)| g.faults().into_iter().map(move |e| format!("game {i}: {e}"))).collect();
        all.extend(self.games.iter().enumerate().filter(|(_, g)| g.end.is_some() && !g.is_played()).map(|(i, g)| format!("game {i} was not played to its end: {:?}", g.end)));
        all.extend(self.refused.iter().map(|e| format!("an answer is refused: {e}")));
        all
    }
    /// What each player of each game is shown.
    fn look(&mut self) -> Res<Vec<Vec<Value>>> {
        self.look_at(&(0..self.games.len()).collect::<Vec<_>>())
    }
    /// The same of these. Whoever asks for a game that is on its way back is told to wait, and asks again.
    /// If it does not come, that is what they are shown.
    fn look_at(&mut self, of: &[usize]) -> Res<Vec<Vec<Value>>> {
        let (mut out, until) = (vec![], Instant::now() + returns());
        for i in of {
            let (id, mut all) = (self.games[*i].id.clone(), vec![]);
            for n in self.games[*i].names.clone() {
                all.push(loop {
                    let s = self.wire.ask(json!({"op": "snapshot", "user": n, "gameId": id}))?;
                    if !s["view"].is_null() || Instant::now() > until {
                        break s;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                });
            }
            out.push(all);
        }
        Ok(out)
    }
}
/// The diaries of the games that east has.
pub fn diaries(dir: &Path) -> Vec<PathBuf> {
    let mut all = disk::list(&dir.join("engine-east"));
    all.retain(|f| f.extension().is_some_and(|x| x == "jsonl"));
    all
}
/// What there is to say if east gave a diary up.
pub fn given_up(dir: &Path) -> Option<String> {
    let lost = dir.join("engine-east/lost");
    disk::is_dir(&lost).then(|| format!("a diary was given up, in {}", lost.display()))
}
fn line(l: &Value) -> String {
    format!("{} {} {}", l["time"], l["turnInfo"], l["message"])
}
/// Where two values part.
fn differ(a: &Value, b: &Value, at: &str) -> Option<String> {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let keys: std::collections::BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            keys.into_iter().filter(|k| *k != "messageId").find_map(|k| differ(&a[k], &b[k], &format!("{at}.{k}")))
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => x.iter().zip(y).enumerate().find_map(|(i, (x, y))| differ(x, y, &format!("{at}[{i}]"))),
        _ if a == b => None,
        _ => Some(format!("{at}: {} is now {}", short(a), short(b))),
    }
}
fn short(v: &Value) -> String {
    v.to_string().chars().take(120).collect()
}

/// Makes a move in this game that the engine cannot survive, once every game waits for somebody. The
/// game is to be as if it had not been made, and the others as if nothing had happened.
fn trip(hub: &mut Hub, server: &mut Server, what: &str, i: usize) -> Res<String> {
    let q = hub.games[i].asked.clone().ok_or_else(|| format!("game {i} waits for nobody: {:?}", hub.games[i].end))?;
    // A server that goes down while it makes a game again that has ended goes on without that.
    let all: Vec<usize> = (0..hub.games.len()).filter(|g| what == "thread" || hub.games[*g].end.is_none()).collect();
    let (before, falls, user) = (hub.look_at(&all)?, hub.games[i].falls, of(&q, "user").to_string());
    hub.wire.tell(json!({"op": "send", "user": user, "gameId": hub.games[i].id, "kind": "string", "value": format!("trip {what}")}))?;
    let mut starts = 0;
    if what == "thread" {
        let until = Instant::now() + returns();
        while hub.games[i].falls == falls && hub.games[i].end.is_none() && Instant::now() < until {
            if let Some(e) = hub.wire.next(Instant::now() + Duration::from_millis(100))? {
                hub.hear(e);
            }
        }
        hub.settle()?;
        if hub.games[i].falls == falls {
            return Err("the players were not told".into());
        }
        // This one was asked for.
        hub.games[i].falls -= 1;
    } else {
        // It goes down with the move, then with the diary, and twice more to be sure where.
        let wire;
        (wire, starts) = server.outlive(|s| {
            let (mut w, until) = (s.dial()?, Instant::now() + returns());
            while w.ask(json!({"op": "status"}))?["returning"] != json!(0) {
                if Instant::now() > until {
                    return Err("the games do not come back".into());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Ok(w)
        })?;
        hub.dialled(wire);
    }
    let after = hub.look_at(&all)?;
    // By asking, whoever has just connected is also sent the open questions once more.
    hub.settle()?;
    for (g, (a, b)) in all.iter().zip(before.iter().zip(&after)) {
        for (a, b) in a.iter().zip(b) {
            if let Some(d) = differ(a, b, "") {
                return Err(format!("game {g} is not as it was: {d}"));
            }
        }
    }
    let its = all.iter().zip(&after).filter(|x| *x.0 == i).flat_map(|x| x.1);
    let q = its.map(|s| &s["prompt"]).find(|p| question(p)).cloned();
    if q.is_none() {
        return Err("nobody is asked anything".into());
    }
    hub.games[i].asked = q;
    Ok(if starts > 0 { format!("the {} games that are on are as they were, after {starts} starts", all.len()) } else { "every game is as it was".into() })
}

/// Seats these players at tables of their own and starts the games.
fn seat(wire: &mut Wire, tables: &[Vec<Seat>], what: &str, watchable: bool) -> Res<Vec<Game>> {
    let mut games = vec![];
    for (t, seats) in tables.iter().enumerate() {
        let names: Vec<String> = (0..seats.len()).map(|i| format!("{what}_{t}_{i}")).collect();
        let people: Vec<String> = seats.iter().zip(&names).filter(|x| x.0.skill.is_none()).map(|x| x.1.clone()).collect();
        let (table, joins) = open_table(wire, seats, &names, "a crash", watchable)?;
        for j in joins {
            wire.ask(j)?;
        }
        games.push(Game { names: people, table: table.as_str().unwrap_or("").into(), ..Default::default() });
        wire.ask(json!({"op": "startMatch", "user": names[0], "tableId": table}))?;
    }
    Ok(games)
}
fn hub(mut wire: Wire, tables: &[Vec<Seat>], seed: u64) -> Res<Hub> {
    let games = seat(&mut wire, tables, &format!("crash_{seed}"), false)?;
    let mut rng = Heap::default();
    rng.seed(seed);
    Ok(Hub { wire, games, bots: HashMap::new(), rng, refused: vec![], sent: HashMap::new() })
}
/// Where what the players are shown is not what they were shown before.
fn changed(before: &[Vec<Value>], after: &[Vec<Value>]) -> Vec<String> {
    let mut out = vec![];
    for (i, (a, b)) in before.iter().zip(after).enumerate() {
        for (n, (a, b)) in a.iter().zip(b).enumerate() {
            if let Some(d) = differ(a, b, "") {
                out.push(format!("game {i}, seat {n} is shown something else: {d}"));
            }
        }
    }
    out
}

/// Kills the server under these games, `kills` times and once more at rest, and then makes moves that
/// bring down a thread and all of it. Gives an error if it cannot go on.
fn bring_down(faults: &mut Faults, server: &mut Server, hub: &mut Hub, kills: usize, play: Duration) -> Res<()> {
    for k in 0..=kills {
        let rest = k == kills;
        hub.play(play)?;
        let mut before = vec![];
        if rest {
            hub.settle()?;
            before = hub.look()?;
        } else {
            // Not at a round moment.
            let more = hub.rng.random() >> 8 & 0xFF;
            hub.play(Duration::from_millis(more))?;
        }
        let on = hub.games.iter().filter(|g| g.end.is_none()).count();
        if (k == 0 || rest) && on == 0 {
            faults.push(none_on(&format!("kill {}", k + 1)));
        }
        server.kill();
        let down = Instant::now();
        server.again()?;
        hub.dialled(server.dial()?);
        let dialled = down.elapsed();
        let after = hub.look().map_err(|e| format!("kill {}: a game is gone: {e}", k + 1))?;
        let (back, away) = (down.elapsed(), after.iter().filter(|g| g.iter().any(|s| s["view"].is_null())).count());
        if away > 0 {
            return Err(format!("kill {}: {away} of {} games are not back after {back:.1?}", k + 1, hub.games.len()));
        }
        let mut lines = 0;
        for (i, g) in hub.games.iter_mut().enumerate() {
            let now: Vec<String> = after[i][0]["log"].as_array().into_iter().flatten().map(line).collect();
            // All that was read before is still there, in place. There may be more by now.
            if let Some(last) = g.log.last() {
                let same = (0..now.len()).rev().filter(|n| now[*n] == *last).any(|n| {
                    let m = (n + 1).min(g.log.len());
                    now[n + 1 - m..=n] == g.log[g.log.len() - m..]
                });
                if !same {
                    faults.push(format!("kill {}: the log of game {i} is another: it ended with {last:?}, and now with {:?}", k + 1, now.last()));
                }
            }
            lines += now.len();
            g.log = now;
            // What was asked before may not be what is asked now.
            g.asked = None;
            if after[i].iter().all(|s| s["prompt"].is_null()) {
                faults.push(format!("kill {}: nobody is asked anything in game {i}", k + 1));
            }
            for s in &after[i] {
                if question(&s["prompt"]) {
                    g.asked = Some(s["prompt"].clone());
                }
                if of(&s["prompt"], "method") == "GAME_OVER" {
                    g.end = Some(of(&s["prompt"]["data"], "message").into());
                }
            }
        }
        faults.extend(changed(&before, &after));
        println!(
            "kill {}{}: {on} of {} games on, {} answers so far; answering again after {dialled:.1?}, every game back after {back:.1?}; {lines} lines of the logs compared",
            k + 1, if rest { ", at rest" } else { "" }, hub.games.len(), hub.games.iter().map(|g| g.answers).sum::<usize>()
        );
    }
    hub.play(play)?;
    for what in ["thread", "server"] {
        hub.settle()?;
        // The first that is on, and then the last.
        let mut on = (0..hub.games.len()).filter(|i| hub.games[*i].end.is_none());
        let Some(of) = (if what == "thread" { on.next() } else { on.next_back() }) else {
            faults.push(none_on(&format!("a move that brings down the {what}")));
            continue;
        };
        match trip(hub, server, what, of).map_err(|e| format!("a move that brings down the {what}: {e}")) {
            Ok(more) => println!("a move that brings down the {what}: {more}"),
            // There may be nothing left to talk to.
            Err(e) if what == "server" => return Err(e),
            Err(e) => faults.push(e),
        }
        // Before the next of these, as a server that starts again forgets what was wrong with this one.
        let before = hub.answered(&[of]);
        hub.play(play)?;
        if hub.go_on(&[of], &before, returns())?.0 == 0 {
            faults.push(format!("a move that brings down the {what}: game {of} does not go on after it, {:?}", hub.games[of].end));
        }
    }
    // What was just answered may end a game.
    hub.settle()
}
/// Plays these tables on one engine that is brought down again and again, and then takes them away. Gives an
/// error if it cannot go on.
pub fn run(faults: &mut Faults, tables: &[Vec<Seat>], seed: u64, kills: usize, play: Duration, dir: &Path, threads: u64) -> Res<()> {
    let mut server = Server::start(&address()?, &serve("east", dir, threads), None, false)?;
    let mut hub = hub(server.dial()?, tables, seed)?;
    let done = bring_down(faults, &mut server, &mut hub, kills, play);
    // Also if that could not go on, as this may be why.
    faults.extend(hub.faults());
    println!("{} games ended", hub.games.iter().filter(|g| g.end.is_some()).count());
    hub.games.iter().filter_map(|g| g.end.as_ref()).for_each(|e| println!("over: {e}"));
    if done.is_err() {
        faults.extend(given_up(dir));
        return done;
    }
    let s = hub.wire.ask(json!({"op": "status"}))?;
    println!("{s}");
    if s["games"] != json!(hub.games.iter().filter(|g| g.end.is_none()).count()) || s["name"] != "east" || !s["memory"].is_u64() {
        faults.push("that is not how things stand".into());
    }
    for g in &hub.games {
        if ids::engine(&g.id) != Some("east") || ids::engine(&g.table) != Some("east") {
            faults.push(format!("game {} at table {} does not say that it is on this engine", g.id, g.table));
        }
    }
    let other = ids::new("west");
    hub.wire.ask(json!({"op": "login", "user": "a_stranger"}))?;
    match hub.wire.ask(json!({"op": "snapshot", "user": "a_stranger", "gameId": other})) {
        Err(e) if e.contains("on engine west") => {}
        r => faults.push(format!("asked for a game of another engine, it says {r:?}")),
    }
    // One table is removed as it is. The others are while their games come back, which nobody hears of,
    // whether an engine has begun with that or not. One that has ended may be gone already, as in `trip`.
    let remove = |hub: &mut Hub, g: usize| {
        let r = hub.wire.ask(json!({"op": "removeTable", "user": hub.games[g].names[0], "tableId": hub.games[g].table}));
        r.err().filter(|e| hub.games[g].end.is_none() || !e.contains("no table") && !e.contains("not logged in"))
    };
    faults.extend(remove(&mut hub, 0));
    server.kill();
    server.again()?;
    hub.dialled(server.dial()?);
    for g in 1..hub.games.len() {
        faults.extend(remove(&mut hub, g));
    }
    // One may have been about to be shown just then.
    let (start, mut shown) = (Instant::now(), 0);
    while let Some(e) = hub.wire.next(start + Duration::from_secs(5))? {
        shown += (of(&e, "method").starts_with("GAME_") && start.elapsed() > Duration::from_millis(500)) as usize;
    }
    if shown > 0 {
        faults.push(format!("{shown} messages came of games whose tables were removed"));
    }
    let (s, left) = (hub.wire.ask(json!({"op": "status"}))?, diaries(dir).len());
    if s["tables"] != json!(0) || left > 0 {
        faults.push(format!("with every table removed there are {} tables and {left} diaries", s["tables"]));
    }
    faults.extend(given_up(dir));
    Ok(())
}

/// How an engine is started whose games are written down in this directory.
pub fn serve(name: &str, dir: &Path, threads: u64) -> [String; 9] {
    ["serve", "--name", name, "--sleep", "1", "--threads", &threads.to_string(), "--diary", &dir.display().to_string()].map(String::from)
}
pub const NAMES: [&str; 3] = ["east", "west", "attic_2"];
/// Three engines, the router in front of them, and their key.
pub type Behind = (Vec<Server>, Server, String);
/// Starts an engine of each of these names, and a router that waits this many seconds for one that is
/// gone. Gives them once it has heard of all three.
pub fn behind_router(dir: &Path, threads: u64, wait: u64) -> Res<Behind> {
    let key = format!("{:x}{:x}", ids::random(), ids::random());
    let mut engines = NAMES.iter().map(|n| Server::start(&address()?, &serve(n, dir, threads), Some(&key), false)).collect::<Res<Vec<_>>>()?;
    let mut args = vec!["route".to_string()];
    args.extend(engines.iter().map(|e| e.at.clone()));
    args.extend(["--wait".into(), wait.to_string()]);
    let mut router = Server::start(&address()?, &args, Some(&key), false)?;
    for e in &mut engines {
        e.dial()?;
    }
    let (mut w, start) = (router.dial()?, Instant::now());
    while w.ask(json!({"op": "status"}))?["up"] != json!(NAMES.len()) {
        if start.elapsed() > Duration::from_secs(10) {
            return Err("the router does not hear of every engine".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok((engines, router, key))
}

/// How long the router waits for an engine here.
const WAIT: u64 = 12;
/// Plays these tables on three engines behind a router, and takes down each part of that in turn.
/// The players hold one connection, to the router, and are never told of the rest.
pub fn routed(faults: &mut Faults, tables: &[Vec<Seat>], seed: u64, play: Duration, dir: &Path, threads: u64) -> Res<()> {
    let mut behind = behind_router(dir, threads, WAIT)?;
    let mut check = |ok, what| faults.check(ok, what);
    let (engines, router, _) = &mut behind;
    let mut wire = router.dial()?;
    let refused = |at: &str| -> Res<bool> { Ok(wants_key(Wire::with(at, Some("not the key"), true)) && wants_key(Wire::with(at, None, true)?.ask(json!({"op": "status"})))) };
    check(refused(&engines[0].at)?, "an engine with a key says nothing without it".into());
    check(refused(&router.at)?, "and neither does the router in front of it".into());
    let names = ["<b>x</b>", "a_guest"].map(|u| wire.ask(json!({"op": "login", "user": u})).is_ok());
    check(names == [false, true], "a name that no engine takes is refused by the router too".into());

    let (mut hub, mut meant) = (hub(wire, tables, seed)?, vec![]);
    let done = take_down(faults, &mut behind, &mut hub, &mut meant, tables, play, dir);
    // Also if that could not go on, as this may be why.
    let others = hub.games.iter().enumerate().filter(|(i, g)| !meant.contains(i) && !g.is_played());
    let odd: Vec<String> = others.filter_map(|(i, g)| Some(format!("game {i}: {}", g.end.as_ref()?))).collect();
    faults.check(odd.is_empty(), format!("no game was lost but those that were meant to be {odd:?}"));
    let wrong: Vec<String> = hub.games.iter().flat_map(Game::faults).collect();
    faults.check(wrong.is_empty(), format!("the engines could do whatever they were asked to {wrong:?}"));
    // Whoever answers when an engine has just gone down or come back is told so.
    // An engine may also be given up while they answer.
    let odd: Vec<&String> = hub.refused.iter().filter(|e| ![router::AWAY, server::COMING, server::UNSEEN].contains(&e.as_str()) && !e.ends_with(", which has not come back")).collect();
    faults.check(odd.is_empty(), format!("{} answers came at a bad moment, and no other was refused {odd:?}", hub.refused.len() - odd.len()));
    done
}
/// Does that, and notes the games that are meant to be lost. Gives an error if it cannot go on.
fn take_down(faults: &mut Faults, (engines, router, _): &mut Behind, hub: &mut Hub, meant: &mut Vec<usize>, tables: &[Vec<Seat>], play: Duration, dir: &Path) -> Res<()> {
    let mut check = |ok, what| faults.check(ok, what);
    hub.play_well(play, &mut check)?;
    let on = |hub: &Hub, name: &str| -> Vec<usize> { (0..hub.games.len()).filter(|i| ids::engine(&hub.games[*i].id) == Some(name) && hub.games[*i].end.is_none()).collect() };
    // Also those that are over by now.
    let spread: Vec<usize> = NAMES.iter().map(|n| hub.games.iter().filter(|g| ids::engine(&g.table) == Some(n)).count()).collect();
    check(spread.iter().all(|n| *n > 0) && spread.iter().sum::<usize>() == tables.len(), format!("{} games are spread over the engines: {spread:?}", tables.len()));

    // The games of an engine that are on. Most may be over by now, so new ones begin there until it has so
    // many.
    let mut late = 0;
    let mut some = |hub: &mut Hub, engines: &mut [Server], i: usize, n: usize| -> Res<Vec<usize>> {
        let name = NAMES[i];
        loop {
            let its = on(hub, name);
            if its.len() >= n {
                return Ok(its);
            }
            if late == MOST_LATE {
                return Err(format!("{name} has {} games on where {n} are needed, though {late} more have begun", its.len()));
            }
            // The router would choose where.
            let new = seat(&mut engines[i].dial()?, &tables[..1], &format!("late_{late}"), false)?;
            late += 1;
            for user in new.iter().flat_map(|g| &g.names) {
                hub.wire.ask(json!({"op": "login", "user": user}))?;
            }
            hub.games.extend(new);
            hub.begun().map_err(|e| format!("{e} on {name}"))?;
        }
    };

    // In the middle of things, one after another.
    for (i, n) in NAMES.iter().enumerate() {
        // Something has to be on elsewhere too. While that begins, the last one here may end.
        let (its, others) = loop {
            let its = some(hub, engines, i, 1)?;
            let others: Vec<usize> = (0..hub.games.len()).filter(|g| hub.games[*g].end.is_none() && !its.contains(g)).collect();
            if !others.is_empty() {
                break (its, others);
            }
            let next = (i + 1) % NAMES.len();
            some(hub, engines, next, 1)?;
        };
        engines[i].kill();
        its.iter().for_each(|g| hub.games[*g].note("-- killed".into()));
        // The router must not give the engine up by then.
        let meanwhile = hub.play_meanwhile(&others, Duration::from_secs(WAIT / 2))?;
        engines[i].again()?;
        let before = hub.answered(&its);
        let (on, back) = hub.go_on(&its, &before, returns())?;
        hub.play_well(play, &mut check)?;
        check(meanwhile > 0 && on == its.len(), format!("{n} is killed: {meanwhile} of the other {} games go on meanwhile, and {on} of its own {} go on {back:.1?} after it starts again", others.len(), its.len()));
    }

    // One hangs, which looks like a machine that lost its power, and then goes on.
    let its = some(hub, engines, 1, 1)?;
    let stopped = engines[1].signal("-STOP");
    let (start, mut seen) = (Instant::now(), false);
    // Somebody asks for one of its games before anybody knows that, and gives up after ten seconds.
    let s = hub.wire.ask(json!({"op": "snapshot", "user": hub.games[its[0]].names[0], "gameId": hub.games[its[0]].id}))?;
    let waited = start.elapsed();
    check(s["view"].is_null() && waited.as_secs() < 10, format!("whoever asks for a game of an engine that hangs is told to wait after {waited:.1?}"));
    while !seen && start.elapsed() < Duration::from_secs(14) {
        hub.play(Duration::from_millis(200))?;
        seen = hub.wire.ask(json!({"op": "status"}))?["up"] == json!(2);
    }
    let noticed = start.elapsed();
    // Meanwhile somebody asks for a game that is not for them, and nobody can say so yet.
    let peek = |hub: &mut Hub| hub.wire.ask(json!({"op": "snapshot", "user": "a_stranger", "gameId": hub.games[its[0]].id}));
    hub.wire.ask(json!({"op": "login", "user": "a_stranger"}))?;
    let meanwhile = peek(hub);
    engines[1].signal("-CONT");
    let before = hub.answered(&its);
    hub.whole()?;
    let after = peek(hub);
    check(meanwhile.is_ok_and(|s| s["view"].is_null()) && after.is_err_and(|e| e.contains(CLOSED)), "a stranger who asks for one of its games meanwhile is told to wait, and then that it is not for them".into());
    let (went, _) = hub.go_on(&its, &before, returns())?;
    hub.play_well(play, &mut check)?;
    check(stopped && seen && went == its.len(), format!("west hangs, which is noticed after {noticed:.1?}, and {went} of its {} games go on when it does", its.len()));

    // The players of one more game concede. Somebody comes to watch as it ends, and somebody else after
    // that. They are shown the same as before from then on, like its players.
    hub.whole()?;
    let open = hub.games.len();
    let new = seat(&mut hub.wire, &tables[..1], "open", true)?;
    hub.games.extend(new);
    hub.begun()?;
    let id = hub.games[open].id.clone();
    for user in hub.games[open].names.clone() {
        hub.wire.ask(json!({"op": "send", "user": user, "gameId": id, "kind": "action", "value": "CONCEDE"}))?;
    }
    let mut told = vec![];
    for fan in ["a_fan", "a_late_fan"] {
        hub.games[open].names.push(fan.into());
        hub.wire.ask(json!({"op": "login", "user": fan}))?;
        hub.wire.ask(json!({"op": "watch", "user": fan, "gameId": id}))?;
        let until = Instant::now() + Duration::from_secs(20);
        while let Some(e) = hub.wire.next(until)? {
            let end = (of(&e, "user") == fan && of(&e, "method") == "GAME_OVER").then(|| of(&e["data"], "message").to_string());
            hub.hear(e);
            if let Some(end) = end {
                // Not that it is lost, or was over before.
                told.extend(is_played(&end).then_some(fan));
                break;
            }
        }
    }
    check(told.len() == 2, format!("whoever comes to watch a game as it ends, or after that, is told how it did: {told:?}"));

    // The games that are on when all are at rest, with at least so many on each engine. What was just answered
    // may end one, and so may the wait for another to begin.
    let mut at_rest = |hub: &mut Hub, engines: &mut [Server], least: [usize; 3]| loop {
        hub.settle()?;
        let its = NAMES.map(|n| on(hub, n));
        let Some(i) = (0..its.len()).find(|i| its[*i].len() < least[*i]) else { return Res::Ok(its) };
        some(hub, engines, i, least[i])?;
    };
    // What is shown can be compared then.
    let all = at_rest(hub, engines, [1, 1, 1])?;
    let before = hub.look()?;
    for (i, (n, its)) in NAMES.iter().zip(&all).enumerate() {
        its.iter().for_each(|g| hub.games[*g].asked = None);
        engines[i].kill();
        engines[i].again()?;
        let until = Instant::now() + returns();
        while its.iter().any(|g| hub.games[*g].asked.is_none() && hub.games[*g].end.is_none()) && Instant::now() < until {
            if let Some(e) = hub.wire.next(Instant::now() + Duration::from_millis(100))? {
                hub.hear(e);
            }
        }
        let shown = its.iter().filter(|g| hub.games[**g].asked.is_some()).count();
        check(shown == its.len(), format!("{n} is killed at rest, and {shown} of its {} open questions are shown again without being asked for", its.len()));
    }
    hub.settle()?;
    let d = changed(&before, &hub.look()?);
    check(d.is_empty(), format!("everyone is shown what they were before {}", d.first().map_or("", |d| d)));

    router.kill();
    router.again()?;
    hub.dialled(router.dial()?);

    let d = changed(&before, &hub.look()?);
    check(d.is_empty(), format!("the router is killed, and the next one knows every game {}", d.first().map_or("", |d| d)));

    // Plays them out, and gives how many are said to be lost.
    let lost = |hub: &mut Hub, of: &[usize], start: Instant, long: u64| -> Res<usize> {
        hub.play_out(of, start, long)?;
        Ok(of.iter().filter(|g| hub.games[**g].end.as_deref() == Some(router::LOST)).count())
    };

    // The owner of a table takes it away. This router has only been asked for its game.
    let [mut its, ..] = at_rest(hub, engines, [2, 0, 0])?;
    let gone = its.remove(0);
    // Another player of it has a connection of their own, and does not see what the owner does. There is
    // none if the others are computers.
    let (stop, stopped) = channel::<()>();
    let (gone_there, is_gone) = channel();
    let mut told = None;
    if let Some(user) = hub.games[gone].names.get(1) {
        let (mut other, id) = (router.dial()?, hub.games[gone].id.clone());
        other.ask(json!({"op": "login", "user": user}))?;
        other.ask(json!({"op": "snapshot", "user": user, "gameId": id}))?;
        // They read all the while, as whoever does not is hung up on.
        told = Some(std::thread::spawn(move || -> Res<Option<String>> {
            let mut end = None;
            loop {
                match other.next(Instant::now() + Duration::from_millis(300))? {
                    Some(e) if of(&e, "method") == "GAME_OVER" && of(&e, "objectId") == id => end = Some(of(&e["data"], "message").to_string()),
                    Some(e) if of(&e, "method") == server::TABLE_REMOVED && of(&e, "objectId") == id => drop(gone_there.send(())),
                    None if stopped.try_recv().is_ok() => return Ok(end),
                    _ => {}
                }
            }
        }));
    }
    hub.wire.ask(json!({"op": "removeTable", "user": hub.games[gone].names[0], "tableId": hub.games[gone].table}))?;
    // Nobody answers there any more. If they are told how it ended, that takes the place of this.
    hub.games[gone].end = Some(TAKEN.into());
    if told.is_some() {
        is_gone.recv_timeout(Duration::from_secs(10)).map_err(|_| "the other player's connection does not hear that the table is gone")?;
    }
    // Its files are lost, also the one that says what became of that table. The router has to know it.
    meant.extend(&its);
    engines[0].kill();
    for f in diaries(dir).into_iter().chain([dir.join("engine-east/fates")]) {
        std::fs::remove_file(f).map_err(|e| e.to_string())?;
    }
    engines[0].again()?;
    let start = Instant::now();
    let n = lost(hub, &its, start, 10)?;
    check(n == its.len(), format!("east comes back without its files, and {n} of {} games are said to be lost after {:.1?}", its.len(), start.elapsed()));
    let _ = stop.send(());
    let other = told.map(|t| t.join().map_err(|_| "the other player's connection is gone")?).transpose()?;
    let ends = [hub.games[gone].end.clone(), other.flatten()];
    check(ends.iter().flatten().all(|e| is_played(e)), format!("and nobody hears that of one that was taken away before: {ends:?}"));

    // One is taken away while the router hears nothing, from an engine that has just started again.
    let [_, mut its, _] = at_rest(hub, engines, [0, 2, 0])?;
    let gone = its.remove(0);
    let before = hub.answered(&its);
    let stopped = router.signal("-STOP");
    engines[1].kill();
    engines[1].again()?;
    engines[1].dial()?.ask(json!({"op": "removeTable", "user": hub.games[gone].names[0], "tableId": hub.games[gone].table}))?;
    hub.games[gone].end = Some(TAKEN.into());
    router.signal("-CONT");
    let (went, _) = hub.go_on(&its, &before, returns())?;
    // The router asks for all of them at once.
    hub.play(Duration::from_millis(1000))?;
    let end = hub.games[gone].end.as_deref();
    check(stopped && went == its.len() && end.is_some_and(is_played), format!("a table is taken away while the router hears nothing: {went} of the other {} games go on, and nobody is told that this one is lost: {end:?}", its.len()));

    // One is to be upgraded.
    at_rest(hub, engines, [0, 2, 0])?;
    // East has none of its games any more, and the next ones would go there.
    let mut direct = engines[0].dial()?;
    direct.ask(json!({"op": "drain"}))?;
    std::thread::sleep(Duration::from_millis(1300));
    let more = seat(&mut hub.wire, &[tables[0].clone(), tables[1 % tables.len()].clone(), tables[0].clone()], "more", false)?;
    let there = more.iter().filter(|g| ids::engine(&g.table) == Some("east")).count();
    check(there == 0, format!("{there} of {} new tables go to an engine that takes no more", more.len()));
    for g in &more {
        hub.wire.ask(json!({"op": "removeTable", "user": g.names[0], "tableId": g.table}))?;
    }
    direct.ask(json!({"op": "drain", "on": false}))?;
    drop(direct);

    // West goes down and never comes back.
    let [_, its, last] = at_rest(hub, engines, [0, 1, 2])?;
    let before = hub.answered(&last);
    meant.extend(&its);
    engines[1].kill();
    let start = Instant::now();
    hub.play(Duration::from_millis(500))?;
    let s = hub.wire.ask(json!({"op": "snapshot", "user": hub.games[its[0]].names[0], "gameId": hub.games[its[0]].id}))?;
    check(s["view"].is_null() && start.elapsed().as_secs() < 9, format!("asked for a game of an engine that is down, the router says to wait, after {:.1?}", start.elapsed()));
    // Until shortly before the router gives it up.
    lost(hub, &its, start, WAIT - 2)?;
    let meanwhile = hub.gone_on(&last, &before);
    let n = lost(hub, &its, start, WAIT + 6)?;
    check(n == its.len() && start.elapsed().as_secs() >= WAIT, format!("west stays away, and {n} of {} games are said to be lost after {:.1?}", its.len(), start.elapsed()));

    // The games on attic_2 may all be over by now, or end meanwhile, which the router hears of within a second.
    let (start, most) = (Instant::now(), returns());
    let (s, left) = loop {
        hub.play(Duration::from_millis(1000))?;
        let s = hub.wire.ask(json!({"op": "status"}))?;
        let left = on(hub, "attic_2").len();
        if s["games"] == json!(left) || start.elapsed() > most {
            break (s, left);
        }
    };
    check(meanwhile > 0 && s["up"] == json!(2) && s["games"] == json!(left), format!("attic_2 never noticed: {meanwhile} of its {} games go on before west is given up, and the router counts {} games on {} engines", last.len(), s["games"], s["up"]));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_is_the_first_thing_that_went_wrong() {
        let end = "5 of 5 moves in 1ms";
        for first in ["after move 3 the game is not what it was", "error: it broke", "ann: GAME_ERROR \"it broke\""] {
            assert_eq!(reason(&format!("said\n{first}\nerror: more\n{end}\n")), first);
        }
        // This is how a panic is told.
        let panic = ["thread 'game' (71) panicked at src/desk.rs:8:5:", "it broke", "note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace"];
        assert_eq!(reason(&format!("said\n\n{}\n", panic.join("\n"))), panic[..2].join(" "));
        assert_eq!((&*reason(&format!("said\n{end}\n")), &*reason("")), (end, "it says nothing"));
    }

    #[test]
    fn whoever_answered_waits_for_the_reply() {
        let at = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let wire = Wire::with(&at.local_addr().unwrap().to_string(), None, true).unwrap();
        let mut server = at.accept().unwrap().0;
        let mut hub = Hub { wire, games: vec![], bots: HashMap::new(), rng: Heap::default(), refused: vec![], sent: HashMap::from([(7, 0)]) };
        std::io::Write::write_all(&mut server, b"{\"method\": \"more\"}\n").unwrap();
        let busy = hub.settle_by(Instant::now()).unwrap_err();
        assert!(busy.contains("come to rest"), "{busy}");
        let missing = hub.settle_by(Instant::now()).unwrap_err();
        assert!(missing.contains("no reply to 1 answers"), "{missing}");
        // One of these games is on, and nobody is asked anything there.
        let its = [Some("it is over"), None].map(|end| Game { end: end.map(|e| e.into()), ..Default::default() });
        let mut stuck = Hub { wire: Wire::with(&at.local_addr().unwrap().to_string(), None, true).unwrap(), games: its.into(), bots: HashMap::new(), rng: Heap::default(), refused: vec![], sent: HashMap::new() };
        let hangs = stuck.settle_by(Instant::now()).unwrap_err();
        assert!(hangs.contains("these games: [1]"), "{hangs}");
        stuck.games[1].asked = Some(json!({}));
        stuck.settle_by(Instant::now()).unwrap();
        // It comes after the first pause.
        let late = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(2000));
            std::io::Write::write_all(&mut server, b"{\"id\": 7, \"ok\": false, \"error\": \"too late\"}\n").unwrap();
            server
        });
        hub.games.push(Game { end: Some("it is over".into()), ..Default::default() });
        hub.settle_by(Instant::now() + Duration::from_secs(60)).unwrap();
        assert!(hub.sent.is_empty() && hub.refused == ["too late"], "{:?}", hub.refused);
        late.join().unwrap();
    }

    /// Tables with so many answers each, and whether the game there was played to its end, if it has ended. The
    /// first gets so many more, one at a time.
    struct Still(Vec<(usize, Option<bool>)>, usize);
    impl Plays for Still {
        fn answers(&self, table: usize) -> usize {
            self.0[table].0
        }
        fn has_ended(&self, table: usize) -> bool {
            self.0[table].1.is_some()
        }
        fn is_played(&self, table: usize) -> bool {
            self.0[table].1 == Some(true)
        }
        fn play_for(&mut self, _: Duration) -> Res<()> {
            if self.1 > 0 {
                (self.0[0].0, self.1) = (self.0[0].0 + 1, self.1 - 1);
            }
            std::thread::sleep(Duration::from_millis(5));
            Ok(())
        }
    }

    #[test]
    fn a_game_goes_on_with_a_second_answer_or_to_its_end() {
        let start = Instant::now();
        let mut s = Still(vec![(4, None), (5, None), (6, None), (4, Some(true)), (4, Some(false))], 0);
        assert_eq!([0, 1, 2, 3, 4].map(|t| s.has_gone_on(t, 4)), [false, false, true, true, false]);
        assert_eq!(s.go_on(&[2, 3], &[4, 4], Duration::from_secs(60)).unwrap().0, 2);
        assert_eq!(s.go_on(&[1, 2, 3], &[4, 4, 4], Duration::ZERO).unwrap().0, 2);
        // Nobody waits for one that was lost.
        let (went, took) = s.go_on(&[2, 4], &[4, 4], Duration::from_secs(20)).unwrap();
        assert!(went == 1 && took < Duration::from_secs(10), "{went} {took:?}");
        assert!((s.play_meanwhile(&[4], Duration::from_secs(20)).unwrap(), start.elapsed() < Duration::from_secs(10)) == (0, true));
        // Those that have ended are not waited for, and one that is on no longer than that.
        s.play_out(&[3, 4], Instant::now(), 20).unwrap();
        assert!(start.elapsed() < Duration::from_secs(10));
        let since = Instant::now();
        s.play_out(&[0, 3], since, 1).unwrap();
        assert!((1..10).contains(&since.elapsed().as_secs()), "{:?}", since.elapsed());
        // An answer that was on its way does not count.
        for (more, counted) in [(1, 0), (2, 1)] {
            s.1 = more;
            assert_eq!(s.play_meanwhile(&[0, 1], Duration::from_millis(100)).unwrap(), counted);
        }
    }
}
