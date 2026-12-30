//! Players that sit at the other end of the wire and know only what they are sent. They answer
//! without thinking; what they check is that whole games can be played through the protocol.
use crate::crash::is_played;
use crate::flags::{self, setting};
use crate::game::{Rules, Seat, FREEFORM};
use crate::ids;
use crate::server::{asks, TABLE_REMOVED};
use crate::vm::value::Heap;
use crate::wire::{refusal, Wire};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Bot {
    /// Its game, and which player it is there.
    pub game: String,
    pub id: String,
    turn: i64,
    /// How often each thing was tried this turn.
    tried: HashMap<String, u32>,
    last: String,
    same: usize,
}

#[derive(Default, Debug)]
pub struct Report {
    pub games: usize,
    pub finished: usize,
    pub turns: i64,
    /// The furthest any game came.
    pub latest: i64,
    pub answers: u64,
    pub lines: u64,
    pub bytes: u64,
    pub errors: BTreeMap<String, u32>,
    /// From an answer to the next question of the same game.
    pub waits: Waits,
    pub kinds: BTreeMap<String, u32>,
    pub ends: Vec<String>,
    /// A few messages of each kind, as they came.
    pub samples: BTreeMap<String, Vec<String>>,
}
/// How many of a kind are kept, spread over the game.
const SAMPLES: usize = 12;

fn keys(v: &Value) -> Vec<String> {
    v.as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default()
}
fn texts(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

impl Bot {
    /// Takes its seat in the game that has started.
    pub fn sit(&mut self, start: &Value) {
        let of = |k: &str| start[k].as_str().unwrap_or("").to_string();
        (self.game, self.id) = (of("gameId"), of("playerId"));
    }
    /// Leaves of a question only what an answer goes by, and drops the rest of the view, which is most of it.
    pub fn trim(d: &mut Value) {
        if let Some(view) = d.get_mut("gameView").and_then(Value::as_object_mut) {
            view.retain(|k, _| k == "turn" || k == "canPlayObjects");
        }
    }
    pub fn answer(&mut self, method: &str, d: &Value, rng: &mut Heap) -> (&'static str, Value) {
        let mut below = |n: usize| (rng.random() >> 8) as usize % n.max(1);
        let text = d["message"].as_str().unwrap_or("").to_string();
        let view = &d["gameView"];
        let turn = view["turn"].as_i64().unwrap_or(0);
        if turn != self.turn {
            self.turn = turn;
            self.tried.clear();
        }
        let sig = format!("{method} {text}");
        self.same = if sig == self.last { self.same + 1 } else { 0 };
        self.last = sig.clone();
        let stuck = self.same > 60;
        let options = &d["options"];
        let playable = || view["canPlayObjects"]["objects"].as_object().into_iter().flatten();
        let has = |o: &Value, k: &str| o[k].as_array().is_some_and(|a| !a.is_empty());
        let no = ("boolean", json!(false));
        match method {
            "GAME_ASK" => ("boolean", json!(!(text.contains("ulligan") || stuck || below(4) == 0))),
            "GAME_SELECT" if text.starts_with("Play ") => {
                if stuck {
                    return no;
                }
                let mut from: Vec<&String> = playable().filter(|(_, o)| has(o, "basicPlayAbilities") || has(o, "basicCastAbilities") || has(o, "other")).map(|x| x.0).collect();
                while !from.is_empty() {
                    let id = from.swap_remove(below(from.len()));
                    let n = self.tried.entry(id.clone()).or_default();
                    if *n < 2 {
                        *n += 1;
                        return ("uuid", json!(id));
                    }
                }
                no
            }
            "GAME_SELECT" => {
                let n = self.tried.entry(sig).or_default();
                *n += 1;
                if !options["specialButton"].is_null() && *n == 1 { ("string", json!("special")) } else { ("boolean", json!(true)) }
            }
            "GAME_TARGET" => {
                let mut from = texts(&options["possibleTargets"]);
                if from.is_empty() {
                    from = texts(&d["targets"]);
                }
                if from.is_empty() {
                    from = keys(&d["cardsView1"]);
                }
                let chosen = texts(&options["chosenTargets"]);
                from.retain(|x| !chosen.contains(x));
                if from.is_empty() || (d["flag"] != json!(true) && (stuck || below(8) == 0)) {
                    return no;
                }
                ("uuid", json!(from[below(from.len())]))
            }
            "GAME_PLAY_MANA" => {
                let from: Vec<&String> = playable().filter(|(_, o)| has(o, "basicManaAbilities")).map(|x| x.0).collect();
                if from.is_empty() || self.same > from.len() + 3 { no } else { ("uuid", json!(from[self.same % from.len()])) }
            }
            "GAME_PLAY_XMANA" => ("boolean", json!(true)),
            "GAME_CHOOSE_PILE" => ("boolean", json!(below(2) == 0)),
            "GAME_GET_AMOUNT" => ("integer", d["min"].clone()),
            "GAME_CHOOSE_ABILITY" => {
                let from = keys(&d["choices"]);
                if from.is_empty() { no } else { ("uuid", json!(from[below(from.len())])) }
            }
            "GAME_CHOOSE_CHOICE" => {
                let mut from = keys(&d["choice"]["keyChoices"]);
                if from.is_empty() {
                    from = texts(&d["choice"]["choices"]);
                }
                ("string", if from.is_empty() { Value::Null } else { json!(from[below(from.len())]) })
            }
            "GAME_GET_MULTI_AMOUNT" => {
                // As much as has to be given, on the first that will take it.
                let rows = d["messages"].as_array().cloned().unwrap_or_default();
                let at = |r: &Value, k: &str| r[k].as_i64().unwrap_or(0);
                let mut left = at(d, "min") - rows.iter().map(|r| at(r, "min")).sum::<i64>();
                let out: Vec<String> = rows
                    .iter()
                    .map(|r| {
                        let more = left.clamp(0, (at(r, "max") - at(r, "min")).max(0));
                        left -= more;
                        (at(r, "min") + more).to_string()
                    })
                    .collect();
                ("string", json!(out.join(" ")))
            }
            _ => no,
        }
    }
}

/// What it takes to open a table and fill it. The table's id is still to go into the second.
pub fn table_requests(seats: &[Seat], names: &[String], title: &str) -> (Value, Vec<Value>) {
    let create = json!({"op": "createTable", "user": names[0], "name": title, "gameType": Rules::commander(seats.len()).game, "deckType": FREEFORM, "seats": seats.iter().map(|s| if s.skill.is_some() { "ai" } else { "human" }).collect::<Vec<_>>()});
    let list = |l: &[crate::game::Line]| -> Vec<Value> { l.iter().map(|c| json!({"name": c.name, "set": c.set.clone().unwrap_or_default(), "number": c.number.clone().unwrap_or_default(), "amount": c.count})).collect() };
    let join = |(s, n): (&Seat, &String)| {
        let deck = json!({"name": "deck", "cards": list(&s.deck.cards), "sideboard": list(&s.deck.commanders)});
        match s.skill {
            None => json!({"op": "joinTable", "user": n, "deck": deck}),
            // The owner brings the computers.
            Some(k) => json!({"op": "joinTable", "user": names[0], "playerType": "ai", "seatName": n, "skill": k, "deck": deck}),
        }
    };
    (create, seats.iter().zip(names).map(join).collect())
}

/// A name that only this run has for something, or what the names of its players begin with. Others may play on
/// the same server, and it tells everybody what each player is asked.
pub fn own(what: &str) -> String {
    format!("{what}_{:08x}", ids::random() as u32)
}
/// What a run has on a server: a table, if it is open yet, and who has been logged in to sit there. The first
/// of them owns it.
#[derive(Default, Clone)]
pub struct Booked {
    pub table: String,
    pub names: Vec<String>,
    /// A table was asked for, and nobody has said yet which it is or why there is none.
    /// `tour` leaves this out, as it waits for that reply and says itself if none comes.
    pub opening: bool,
}
/// How long the reply to `createTable` may take once a run has no more time. Without it nobody can say which
/// table to take away.
pub const LATE: Duration = Duration::from_secs(5);
/// How long `clear` goes on trying, as a server may be on its way back.
const TRYING: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 20 });
/// Takes away every table that is still there, with whatever is played at it, and logs everybody out. Else the
/// server keeps a table for a day, or for an hour if its game is over, and a login for as long as it runs. This
/// is by a connection of its own, as the one that was played over may be gone.
pub fn clear(addr: &str, all: &[Booked]) -> Result<(), String> {
    let until = Instant::now() + TRYING;
    while let Err(why) = clear_now(addr, all) {
        if Instant::now() > until {
            return Err(why);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    // These cannot be named, so they may still be there.
    match all.iter().filter(|b| b.opening).count() {
        0 => Ok(()),
        n => Err(format!("{n} of the requests for a table got no reply")),
    }
}
/// Tries that once. If something is refused, the rest is done all the same.
fn clear_now(addr: &str, all: &[Booked]) -> Result<(), String> {
    let mut w = Wire::with(addr, setting("ENGINE_KEY")?.as_deref(), false)?;
    let mut open = HashSet::new();
    for b in all.iter().filter(|b| !b.table.is_empty()) {
        // The owner was logged out if this was tried before, and a server that has started again may not know them.
        open.insert(w.tell(json!({"op": "login", "user": b.names[0]}))?);
        open.insert(w.tell(json!({"op": "removeTable", "user": b.names[0], "tableId": b.table}))?);
    }
    for n in all.iter().flat_map(|b| &b.names) {
        open.insert(w.tell(json!({"op": "logout", "user": n}))?);
    }
    let (until, mut fine) = (Instant::now() + Duration::from_secs(20), Ok(()));
    while !open.is_empty() {
        let r = w.read(until)?.ok_or("the server does not say that everything is taken away")?;
        open.remove(&r["id"].as_u64().unwrap_or(0));
        // Most are gone by now where that is what was tried.
        if let Some(why) = refusal(&r).filter(|why| !why.starts_with("no table")) {
            fine = Err(why);
        }
    }
    fine
}

/// Logs people in here and opens a table for them. Gives its id, and what is asked for each seat to
/// be taken.
pub fn open_table(w: &mut Wire, seats: &[Seat], names: &[String], title: &str, watchable: bool) -> Result<(Value, Vec<Value>), String> {
    for n in seats.iter().zip(names).filter(|s| s.0.skill.is_none()).map(|s| s.1) {
        w.ask(json!({"op": "login", "user": n}))?;
    }
    let (mut create, mut joins) = table_requests(seats, names, title);
    create["spectators"] = json!(watchable);
    let id = w.ask(create)?["tableId"].clone();
    joins.iter_mut().for_each(|j| j["tableId"] = id.clone());
    Ok((id, joins))
}

/// How long the next question took to come, for each answer.
#[derive(Debug, Default)]
pub struct Waits(pub Vec<Duration>);
impl Waits {
    /// Takes in those who still wait in the end, by when they answered. The longest of them has waited for so
    /// long at least, which may be longer than anybody else.
    pub fn end(&mut self, since: impl Iterator<Item = Instant>) {
        let longest = since.map(|s| s.elapsed()).max();
        self.0.extend(longest.filter(|l| self.0.iter().all(|w| w < l)));
    }
    /// How long half of them took at the most, and so on. Without any there is nothing to say.
    pub fn told(&self) -> Option<String> {
        let mut all: Vec<f64> = self.0.iter().map(|w| w.as_secs_f64() * 1e3).collect();
        all.sort_by(f64::total_cmp);
        let of = |p: usize| all[all.len() * p / 100];
        all.last().map(|most| format!("{:.1} ms (half) {:.1} (95%) {:.1} (99%) {most:.1} (most)", of(50), of(95), of(99)))
    }
}

/// Plays these tables at once over one connection until they end or time runs out.
pub fn play(addr: &str, tables: &[Vec<Seat>], seed: u64, until: Instant) -> Result<Report, String> {
    let wire = Wire::open(addr, "")?;
    let mut out = Report { games: tables.len(), ..Default::default() };
    let own = own("bot");
    let mut booked: Vec<Booked> = tables.iter().enumerate().map(|(t, seats)| Booked { names: (0..seats.len()).map(|s| format!("{own}_{t}_{s}")).collect(), ..Default::default() }).collect();
    let mut asked = HashMap::new();
    // If the connection goes down there is still something to report, and something to take away.
    if let Err(e) = play_over(wire, tables, seed, until, &mut booked, &mut asked, &mut out) {
        *out.errors.entry(e).or_default() += 1;
    }
    out.waits.end(asked.into_values());
    if let Err(e) = clear(addr, &booked) {
        *out.errors.entry(format!("not everything could be taken away: {e}")).or_default() += 1;
    }
    Ok(out)
}
/// Leaves in `asked` when each game was answered that still owes the next question.
fn play_over(wire: Wire, tables: &[Vec<Seat>], seed: u64, until: Instant, booked: &mut [Booked], asked: &mut HashMap<String, Instant>, out: &mut Report) -> Result<(), String> {
    let (mut to, mut from) = wire.ends();
    let mut rng = Heap::default();
    rng.seed(seed);
    let mut bots: HashMap<String, Bot> = HashMap::new();
    // Replies that move a table on: what was asked, for which table.
    let mut waiting: HashMap<u64, (&str, usize)> = HashMap::new();
    let mut joined = vec![0; tables.len()];
    let mut joins = vec![];
    // Which table each of them is at.
    let at: HashMap<String, usize> = booked.iter().enumerate().flat_map(|(t, b)| b.names.iter().map(move |n| (n.clone(), t))).collect();
    for (t, seats) in tables.iter().enumerate() {
        for n in &booked[t].names {
            to.tell(json!({"op": "login", "user": n}))?;
        }
        let (create, more) = table_requests(seats, &booked[t].names, &format!("table {t}"));
        joins.push(more);
        booked[t].opening = true;
        waiting.insert(to.tell(create)?, ("createTable", t));
    }
    let (mut over, mut failed) = (vec![false; tables.len()], vec![false; tables.len()]);
    while (0..tables.len()).any(|t| !over[t] && !failed[t]) {
        if Instant::now() >= if booked.iter().any(|b| b.opening) { until + LATE } else { until } {
            break;
        }
        let Some(line) = from.next()? else { continue };
        out.lines += 1;
        out.bytes += line.len() as u64;
        let v = match serde_json::from_slice::<Value>(&line) {
            Ok(v) => v,
            Err(e) => {
                *out.errors.entry(format!("not JSON: {e}")).or_default() += 1;
                continue;
            }
        };
        if let Some(n) = v["id"].as_u64() {
            let r = &v["result"];
            let what = waiting.remove(&n);
            if let Some(("createTable", t)) = what {
                booked[t].opening = false;
            }
            if let Some(e) = refusal(&v) {
                *out.errors.entry(e.chars().take(300).collect()).or_default() += 1;
                // Each of its seats may be refused.
                if what.is_some_and(|w| !std::mem::replace(&mut failed[w.1], true)) {
                    *out.errors.entry("table".into()).or_default() += 1;
                }
                continue;
            }
            match what {
                Some(("createTable", t)) => {
                    booked[t].table = r["tableId"].as_str().unwrap_or("").into();
                    for mut j in std::mem::take(&mut joins[t]) {
                        j["tableId"] = json!(booked[t].table);
                        waiting.insert(to.tell(j)?, ("joinTable", t));
                    }
                }
                Some(("joinTable", t)) => {
                    joined[t] += 1;
                    if joined[t] == tables[t].len() {
                        waiting.insert(to.tell(json!({"op": "startMatch", "user": booked[t].names[0], "tableId": booked[t].table}))?, ("startMatch", t));
                    }
                }
                _ => {}
            }
            continue;
        }
        let (user, method, d) = (v["user"].as_str().unwrap_or(""), v["method"].as_str().unwrap_or(""), &v["data"]);
        let Some(&t) = at.get(user) else { continue };
        if method == TABLE_REMOVED {
            continue;
        }
        let n = out.kinds.entry(method.into()).or_default();
        // The first of a kind, then ever fewer.
        if *n < 3 || n.is_power_of_two() {
            let s = out.samples.entry(method.into()).or_default();
            if s.len() < SAMPLES {
                s.push(String::from_utf8_lossy(&line).trim_end().into());
            }
        }
        *n += 1;
        let bot = bots.entry(user.into()).or_default();
        out.latest = out.latest.max(d["gameView"]["turn"].as_i64().or(d["turn"].as_i64()).unwrap_or(0));
        match method {
            "START_GAME" => bot.sit(d),
            "GAME_ERROR" => *out.errors.entry(d.as_str().unwrap_or("").lines().next().unwrap_or("").into()).or_default() += 1,
            "GAME_OVER" => {
                let end = d["message"].as_str().unwrap_or("");
                asked.remove(&bot.game);
                if std::mem::replace(&mut over[t], true) {
                } else if is_played(end) {
                    out.finished += 1;
                    out.turns += d["gameView"]["turn"].as_i64().unwrap_or(0);
                    out.ends.push(end.into());
                } else {
                    *out.errors.entry(end.into()).or_default() += 1;
                }
            }
            "GAME_INIT" | "GAME_UPDATE" => {
                if d["players"].as_array().is_none_or(|p| p.is_empty()) {
                    *out.errors.entry("a view without players".into()).or_default() += 1;
                }
                if d["myPlayerId"].as_str() != Some(&bot.id) {
                    *out.errors.entry("a view for someone else".into()).or_default() += 1;
                }
            }
            "CHATMESSAGE" | "JOINED_TABLE" | "SHOW_USERMESSAGE" | "GAME_UPDATE_AND_INFORM" | "GAME_INFORM_PERSONAL" => {}
            m if asks(m) => {
                if let Some(t) = asked.remove(&bot.game) {
                    out.waits.0.push(t.elapsed());
                }
                let (kind, value) = bot.answer(m, d, &mut rng);
                out.answers += 1;
                let (game, id) = (bot.game.clone(), bot.id.clone());
                asked.insert(game.clone(), Instant::now());
                to.tell(json!({"op": "send", "user": user, "gameId": game, "kind": kind, "value": value, "playerId": id}))?;
            }
            m => *out.errors.entry(format!("unknown message {m}")).or_default() += 1,
        }
    }
    Ok(())
}

/// The text with each id in it given as how many came before it, since only the game's own are the
/// same every time.
fn numbered(text: &str, known: &mut HashMap<String, usize>, mut put: impl FnMut(&[u8])) {
    let b = text.as_bytes();
    let (mut from, mut at) = (0, 8);
    while at + 28 <= b.len() {
        if b[at] == b'-' && [at + 5, at + 10, at + 15].iter().all(|&i| b[i] == b'-') && at >= from + 8 && b[at - 8..at + 28].iter().all(|c| c.is_ascii_hexdigit() || *c == b'-') {
            put(&b[from..at - 8]);
            let n = known.len();
            let n = *known.entry(text[at - 8..at + 28].to_string()).or_insert(n);
            put(&n.to_le_bytes());
            from = at + 28;
            at = from + 8;
        } else {
            at += 1;
        }
    }
    put(&b[from..]);
}

/// One game played as fast as it goes, on this thread and without a wire.
pub struct Bench {
    pub answers: u64,
    pub turn: i64,
    pub bytes: u64,
    pub over: bool,
    /// The same for two builds that sent the same messages.
    pub print: u64,
    pub took: Duration,
}

pub fn bench(live: impl FnOnce(crate::live::Send) -> crate::live::Live, seed: u64, most: u64, until: Instant) -> (Bench, crate::live::Live) {
    use std::hash::Hasher;
    use std::sync::{Arc, Mutex};
    let sent: Arc<Mutex<Vec<(String, String, String)>>> = Default::default();
    let to = sent.clone();
    let mut live = live(Arc::new(move |u, m, d| to.lock().unwrap().push((u.into(), m.into(), d.into()))));
    let mut rng = Heap::default();
    rng.seed(seed);
    let mut bots: HashMap<String, Bot> = HashMap::new();
    let mut known = HashMap::new();
    let mut out = Bench { answers: 0, turn: 0, bytes: 0, over: false, print: 0, took: Duration::ZERO };
    let mut print = rustc_hash::FxHasher::default();
    // DUMP=file writes down everything sent, for finding where two builds part.
    let mut dump = flags::path("DUMP").map(|p| std::io::BufWriter::new(std::fs::File::create(p).unwrap()));
    let start = Instant::now();
    live.start();
    out.took += start.elapsed();
    loop {
        let all = std::mem::take(&mut *sent.lock().unwrap());
        let mut next = None;
        for (u, m, d) in all {
            if let Some(f) = &mut dump {
                let _ = writeln!(f, "{u} {m} {d}");
            }
            out.bytes += d.len() as u64;
            print.write(u.as_bytes());
            print.write(m.as_bytes());
            // Lines of the log carry the time of day.
            if m != "CHATMESSAGE" {
                numbered(&d, &mut known, |part| print.write(part));
            }
            if m == "GAME_ERROR" {
                eprintln!("{d}");
            }
            if asks(&m) {
                next = Some((u, m, d));
            }
        }
        out.over = live.is_over();
        let Some((u, m, d)) = next else { break };
        if out.over || out.answers >= most || Instant::now() >= until {
            break;
        }
        let d: Value = serde_json::from_str(&d).unwrap();
        let bot = bots.entry(u.clone()).or_default();
        bot.id = live.player(&u).unwrap_or_default();
        let (kind, v) = bot.answer(&m, &d, &mut rng);
        out.turn = bot.turn;
        out.answers += 1;
        use crate::vm::run::Answer;
        let a = match kind {
            "uuid" => live.named(v.as_str().unwrap_or("")),
            "boolean" => Answer::Bool(v == json!(true)),
            "integer" => Answer::Int(v.as_i64().unwrap_or(0) as i32),
            _ => Answer::Text(v.as_str().map(str::to_string)),
        };
        let start = Instant::now();
        live.answer(&u, a);
        out.took += start.elapsed();
    }
    out.print = print.finish();
    (out, live)
}

/// An engine for tests, which ends the game at every table as soon as its match starts.
#[cfg(test)]
pub mod stand_in {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::{Shutdown, TcpListener, TcpStream};
    use std::thread::JoinHandle;

    /// Gives its address. It takes so many connections, one after another, and in the end says what it was asked
    /// by each. `odd` may answer a request in its place, and says so.
    pub fn engine(connections: usize, mut odd: impl FnMut(&Value, &mut TcpStream) -> bool + Send + 'static) -> (String, JoinHandle<Vec<Vec<Value>>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap().to_string();
        let work = move || {
            let mut tables = 0;
            let mut serve = |mut out: TcpStream| {
                let mut heard = vec![];
                for r in BufReader::new(out.try_clone().unwrap()).lines().map_while(Result::ok) {
                    let r: Value = serde_json::from_str(&r).unwrap();
                    heard.push(r.clone());
                    if odd(&r, &mut out) {
                        continue;
                    }
                    let result = if r["op"] == "createTable" { tables += 1; json!({"tableId": tables.to_string()}) } else { json!({}) };
                    // Whoever asked may be gone.
                    let _ = say(&mut out, json!({"id": r["id"], "result": result, "ok": true}));
                    if r["op"] == "startMatch" {
                        let _ = say(&mut out, json!({"user": r["user"], "method": "START_GAME", "data": {"gameId": "g", "playerId": "p"}}));
                        let _ = say(&mut out, over(&r["user"]));
                    }
                }
                heard
            };
            (0..connections).map(|_| serve(crate::wire::accept(&l))).collect()
        };
        (at, std::thread::spawn(work))
    }
    pub fn say(out: &mut TcpStream, v: Value) -> std::io::Result<()> {
        out.write_all(format!("{v}\n").as_bytes())
    }
    pub fn over(user: &Value) -> Value {
        ended(user, "Ren\u{e9} has won")
    }
    fn ended(user: &Value, how: &str) -> Value {
        json!({"user": user, "method": "GAME_OVER", "data": {"message": how}})
    }
    /// Loses every game as it begins.
    pub fn loses(r: &Value, out: &mut TcpStream) -> bool {
        r["op"] == "startMatch" && say(out, ended(&r["user"], crate::router::LOST)).is_ok()
    }
    /// Asks one question in each game as it begins, and says no more after that.
    pub fn asks_once(r: &Value, out: &mut TcpStream) -> bool {
        r["op"] == "startMatch" && {
            say(out, json!({"id": r["id"], "result": {}, "ok": true})).unwrap();
            say(out, json!({"user": r["user"], "method": "START_GAME", "data": {"gameId": r["tableId"], "playerId": "p"}})).unwrap();
            say(out, json!({"user": r["user"], "method": "GAME_ASK", "data": {}})).is_ok()
        }
    }
    /// The same at the second table alone, where the game is over once that was answered. The first one never begins.
    pub fn ends_one(r: &Value, out: &mut TcpStream) -> bool {
        let one = r["op"] == "startMatch" && r["tableId"] == "1" && say(out, json!({"id": r["id"], "result": {}, "ok": true})).is_ok();
        one || asks_once(r, out) || r["op"] == "send" && say(out, over(&r["user"])).is_ok()
    }
    /// Goes down a while after the first answer, which nobody hears of before that.
    pub fn goes_down(r: &Value, out: &mut TcpStream) -> bool {
        asks_once(r, out) || r["op"] == "send" && {
            std::thread::sleep(std::time::Duration::from_millis(400));
            hang_up(out)
        }
    }
    pub fn hang_up(out: &TcpStream) -> bool {
        // It may have been before.
        let _ = out.shutdown(Shutdown::Both);
        true
    }
    /// What was given for this in each request of a kind.
    pub fn of(heard: &[Value], op: &str, what: &str) -> Vec<String> {
        heard.iter().filter(|r| r["op"] == op).map(|r| r[what].as_str().unwrap().to_string()).collect()
    }
    /// Whether these requests take away the tables, as their owners, and then log out everybody who was logged in by
    /// the others.
    pub fn takes_away(heard: &[Value], before: &[Value], tables: &[&str]) -> bool {
        let (out, into) = (of(heard, "logout", "user"), of(before, "login", "user"));
        // Each owner is logged in just before, or the table would stay.
        let owned = |two: &[Value]| two[0]["op"] == "login" && two[1]["op"] == "removeTable" && two[0]["user"] == two[1]["user"];
        let (first, last) = heard.split_at((1 + 2 * tables.len()).min(heard.len()));
        first[0]["op"] == "hello" && first[1..].chunks_exact(2).all(owned) && of(heard, "removeTable", "tableId") == tables && last.iter().all(|r| r["op"] == "logout") && !into.is_empty() && into.iter().all(|n| out.contains(n))
    }
    pub fn two() -> Vec<Seat> {
        vec![Seat { name: "one".into(), deck: Default::default(), skill: None }; 2]
    }
}

#[cfg(test)]
mod tests {
    use super::stand_in::*;
    use super::*;

    fn soon() -> Instant {
        Instant::now() + Duration::from_secs(10)
    }
    /// Takes nobody at the first table.
    fn unknown(r: &Value, out: &mut std::net::TcpStream) -> bool {
        let refused = r["op"] == "joinTable" && r["tableId"] == "1";
        if refused {
            say(out, json!({"id": r["id"], "result": {"joined": false, "unresolved": ["Sol Rink"]}, "ok": true})).unwrap();
        }
        refused
    }

    #[test]
    fn a_table_that_every_seat_is_refused_at_does_not_end_the_others() {
        let (at, engine) = engine(2, unknown);
        let r = play(&at, &[two(), two()], 1, soon()).unwrap();
        assert_eq!((r.finished, r.errors.get("table"), r.errors.get("unknown cards: [\"Sol Rink\"]")), (1, Some(&1), Some(&2)));
        engine.join().unwrap();
    }

    #[test]
    fn a_line_may_stop_in_the_middle_of_a_letter() {
        let (at, engine) = engine(2, |r, out| {
            if r["op"] != "startMatch" {
                return false;
            }
            let over = format!("{}\n", over(&r["user"]));
            let (now, later) = over.as_bytes().split_at(over.find('\u{e9}').unwrap() + 1);
            out.write_all(now).unwrap();
            // Longer than anybody waits for the rest of a line at once.
            std::thread::sleep(Duration::from_millis(700));
            out.write_all(later).unwrap();
            true
        });
        let r = play(&at, &[two()], 1, soon()).unwrap();
        assert_eq!((r.finished, r.errors.len()), (1, 0));
        assert!(r.ends.iter().any(|e| e.contains("Ren\u{e9} has won")), "{:?}", r.ends);
        engine.join().unwrap();
    }

    #[test]
    fn a_server_that_others_play_on_too_is_left_as_it_was() {
        let (at, engine) = engine(2, |r, out| {
            if r["op"] == "startMatch" {
                say(out, json!({"user": "bot_1_0_0", "method": "GAME_ASK", "data": {"message": "Yes?"}})).unwrap();
            }
            unknown(r, out)
        });
        let r = play(&at, &[two(), two()], 1, soon()).unwrap();
        // What others are asked is neither answered nor kept.
        assert_eq!((r.answers, r.samples.keys().map(String::as_str).collect::<Vec<_>>()), (0, vec!["GAME_OVER", "START_GAME"]));
        let heard = engine.join().unwrap();
        assert!(heard.concat().iter().all(|r| r["user"] != "bot_1_0_0"));
        // Those of another run with the same seed are called something else.
        let names = of(&heard[0], "login", "user");
        assert!(names.len() == 4 && names.iter().all(|n| crate::game::is_name(n)));
        assert_ne!(own("bot"), own("bot"));
        assert!(takes_away(&heard[1], &heard[0], &["1", "2"]), "{:?}", heard[1]);
        assert_eq!(of(&heard[1], "removeTable", "user"), [names[0].clone(), names[2].clone()]);
    }

    #[test]
    fn a_lost_connection_leaves_nothing_behind() {
        let (at, engine) = engine(2, |r, out| r["op"] == "startMatch" && hang_up(out));
        let r = play(&at, &[two()], 1, soon()).unwrap();
        assert_eq!((r.finished, r.errors), (0, [("the server closed the connection".to_string(), 1)].into()));
        let heard = engine.join().unwrap();
        assert!(takes_away(&heard[1], &heard[0], &["1"]), "{:?}", heard[1]);
    }

    #[test]
    fn whoever_gets_no_table_is_logged_out_too() {
        let (at, engine) = engine(2, |r, out| r["op"] == "createTable" && say(out, json!({"id": r["id"], "ok": false, "error": "no more tables"})).is_ok());
        let r = play(&at, &[two()], 1, soon()).unwrap();
        assert_eq!(r.errors, [("no more tables".to_string(), 1), ("table".into(), 1)].into());
        let heard = engine.join().unwrap();
        assert!(takes_away(&heard[1], &heard[0], &[]), "{:?}", heard[1]);
    }

    #[test]
    fn a_table_that_opens_when_time_is_up_is_taken_away() {
        let (at, engine) = engine(2, |r, _| {
            if r["op"] == "createTable" {
                std::thread::sleep(Duration::from_millis(2000));
            }
            false
        });
        let r = play(&at, &[two()], 1, Instant::now() + Duration::from_secs(1)).unwrap();
        assert_eq!(r.errors, [].into());
        let heard = engine.join().unwrap();
        assert!(takes_away(&heard[1], &heard[0], &["1"]), "{:?}", heard[1]);
    }

    #[test]
    fn what_cannot_be_taken_away_is_an_error() {
        let all = [Booked { table: "1".into(), names: vec!["ann".into()], ..Default::default() }];
        for (why, says) in [("no table 1", Ok(())), ("no table or game 1", Ok(())), ("not logged in: ann", Err("not logged in: ann".to_string()))] {
            let (at, engine) = engine(1, move |r, out| r["op"] == "removeTable" && say(out, json!({"id": r["id"], "ok": false, "error": why})).is_ok());
            assert_eq!(clear_now(&at, &all), says);
            engine.join().unwrap();
        }
    }

    #[test]
    fn a_table_is_taken_away_once_its_server_is_back() {
        // It is asked for and refused, as by a router, or the connection is lost over it.
        let away: fn(&Value, &mut std::net::TcpStream) -> bool = |r, out| say(out, json!({"id": r["id"], "ok": false, "error": crate::router::AWAY})).is_ok();
        for no in [away, |_, out| hang_up(out)] {
            let mut first = true;
            let (at, engine) = engine(3, move |r, out| r["op"] == "removeTable" && std::mem::take(&mut first) && no(r, out));
            let r = play(&at, &[two(), two()], 1, soon()).unwrap();
            assert_eq!((r.finished, r.errors), (2, [].into()));
            let heard = engine.join().unwrap();
            assert!(takes_away(&heard[2], &heard[0], &["1", "2"]), "{heard:?}");
        }
    }

    #[test]
    fn a_game_that_is_lost_is_an_error() {
        let (at, engine) = engine(2, loses);
        let r = play(&at, &[two()], 1, soon()).unwrap();
        assert_eq!((r.finished, r.ends.len(), r.errors), (0, 0, [(crate::router::LOST.to_string(), 1)].into()));
        engine.join().unwrap();
    }

    #[test]
    fn a_trimmed_question_is_answered_like_a_whole_one() {
        let whole = json!({"message": "Play spells and abilities", "options": {}, "gameView": {"turn": 3, "players": [1, 2], "canPlayObjects": {"objects": {"a": {"other": ["x"]}, "b": {"other": ["x"]}}}}});
        let mut lean = whole.clone();
        Bot::trim(&mut lean);
        assert_eq!(lean["gameView"], json!({"turn": 3, "canPlayObjects": whole["gameView"]["canPlayObjects"]}));
        let answers = |d: &Value| {
            let (mut bot, mut rng) = (Bot::default(), Heap::default());
            rng.seed(1);
            (0..20).map(|_| bot.answer("GAME_SELECT", d, &mut rng)).collect::<Vec<_>>()
        };
        assert!(answers(&lean) == answers(&whole) && answers(&lean).iter().any(|a| a.1 == "a"), "{:?}", answers(&lean));
        // Another server may ask without a view, or with nothing but words.
        for d in [json!({"message": "?"}), json!("?"), json!(null)] {
            let mut same = d.clone();
            Bot::trim(&mut same);
            assert_eq!(same, d);
        }
    }

    #[test]
    fn whoever_still_waits_when_it_ends_has_waited_that_long() {
        // Also if the connection is lost before that.
        let ends = [(asks_once as fn(&Value, &mut std::net::TcpStream) -> bool, 400, 0, 0, 1), (ends_one, 400, 1, 0, 0), (goes_down, 60_000, 0, 1, 1)];
        for (odd, most, finished, errors, waits) in ends {
            let (at, engine) = engine(2, odd);
            let r = play(&at, &[two(), two()], 1, Instant::now() + Duration::from_millis(most)).unwrap();
            assert_eq!((r.finished, r.errors.len(), r.waits.0.len()), (finished, errors, waits), "{r:?}");
            assert!(r.waits.0.iter().all(|w| *w > Duration::from_millis(100)), "{r:?}");
            engine.join().unwrap();
        }
        // It is one more wait only if nobody has waited for longer.
        let mut w = Waits(vec![Duration::from_secs(5), Duration::from_secs(1)]);
        w.end([Instant::now()].into_iter());
        assert_eq!(w.told().unwrap(), "5000.0 ms (half) 5000.0 (95%) 5000.0 (99%) 5000.0 (most)");
        w.end([Instant::now(), Instant::now() - Duration::from_secs(7)].into_iter());
        assert!(w.0.len() == 3 && w.0[2] >= Duration::from_secs(7) && Waits::default().told().is_none());
    }

    #[test]
    fn a_table_that_nobody_can_name_is_an_error() {
        let (at, engine) = engine(2, |r, out| r["op"] == "createTable" && hang_up(out));
        let r = play(&at, &[two()], 1, soon()).unwrap();
        let left = "not everything could be taken away: 1 of the requests for a table got no reply".to_string();
        assert_eq!(r.errors, [(left, 1), ("the server closed the connection".into(), 1)].into());
        let heard = engine.join().unwrap();
        assert!(takes_away(&heard[1], &heard[0], &[]), "{heard:?}");
    }

    #[test]
    fn a_server_that_goes_away_is_an_error() {
        let (at, engine) = engine(1, |r, out| r["op"] == "createTable" && hang_up(out));
        let r = play(&at, &[two()], 1, soon()).unwrap();
        let errors: Vec<&str> = r.errors.keys().map(String::as_str).collect();
        assert!(r.finished == 0 && matches!(errors[..], [left, "the server closed the connection"] if left.starts_with("not everything could be taken away: cannot connect to ")), "{errors:?}");
        engine.join().unwrap();
    }
}
