//! Players that sit at the other end of the wire and know only what they are sent. They answer
//! without thinking; what they check is that whole games can be played through the protocol.
use crate::flags;
use crate::game::{Rules, Seat, FREEFORM};
use crate::ids;
use crate::server::{asks, TABLE_REMOVED};
use crate::vm::value::Heap;
use crate::wire::{dial_in, refusal, Wire};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Bot {
    game: String,
    id: String,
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
    /// From an answer to the next question of the same game, in microseconds, sorted.
    pub waits: Vec<u64>,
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
        let playable = view["canPlayObjects"]["objects"].as_object().cloned().unwrap_or_else(Map::new);
        let has = |o: &Value, k: &str| o[k].as_array().is_some_and(|a| !a.is_empty());
        let no = ("boolean", json!(false));
        match method {
            "GAME_ASK" => ("boolean", json!(!(text.contains("ulligan") || stuck || below(4) == 0))),
            "GAME_SELECT" if text.starts_with("Play ") => {
                if stuck {
                    return no;
                }
                let mut from: Vec<&String> = playable.iter().filter(|(_, o)| has(o, "basicPlayAbilities") || has(o, "basicCastAbilities") || has(o, "other")).map(|x| x.0).collect();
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
                let from: Vec<&String> = playable.iter().filter(|(_, o)| has(o, "basicManaAbilities")).map(|x| x.0).collect();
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

/// Goes before the names of the players of one run. Others may play on the same server, and it tells everybody
/// what each of them is asked.
pub fn own(what: &str) -> String {
    format!("{what}_{:08x}", ids::random() as u32)
}
/// What takes away a table, with whatever is still played at it, and logs its players out. Else the server
/// keeps it for a day.
pub fn clear_requests(table: &str, names: &[String]) -> Vec<Value> {
    let table = json!({"op": "removeTable", "user": names[0], "tableId": table});
    [table].into_iter().chain(names.iter().map(|n| json!({"op": "logout", "user": n}))).collect()
}

/// Opens a table for people who are logged in here. Gives its id, and what is asked for each seat to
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

/// Plays these tables at once over one connection until they end or time runs out.
pub fn play(addr: &str, tables: &[Vec<Seat>], seed: u64, until: Instant) -> std::io::Result<Report> {
    let mut socket = dial_in(addr)?;
    socket.set_read_timeout(Some(Duration::from_millis(500)))?;
    let mut from = BufReader::with_capacity(1 << 20, socket.try_clone()?);
    let mut out = Report { games: tables.len(), ..Default::default() };
    let mut rng = Heap::default();
    rng.seed(seed);
    let mut bots: HashMap<String, Bot> = HashMap::new();
    let mut sent = 0u64;
    let mut asked: HashMap<String, Instant> = HashMap::new();
    let mut tell = |socket: &mut TcpStream, mut v: Value| -> std::io::Result<u64> {
        sent += 1;
        v["id"] = json!(sent);
        socket.write_all(format!("{v}\n").as_bytes())?;
        Ok(sent)
    };
    // Replies that move a table on: what was asked, for which table.
    let mut waiting: HashMap<u64, (&str, usize)> = HashMap::new();
    let mut joined = vec![0; tables.len()];
    let mut joins = vec![];
    let mut ids: Vec<String> = vec![String::new(); tables.len()];
    let own = own("bot");
    let names: Vec<Vec<String>> = tables.iter().enumerate().map(|(t, seats)| (0..seats.len()).map(|s| format!("{own}_{t}_{s}")).collect()).collect();
    // Which table each of them is at.
    let at: HashMap<&str, usize> = names.iter().enumerate().flat_map(|(t, all)| all.iter().map(move |n| (n.as_str(), t))).collect();
    for (t, seats) in tables.iter().enumerate() {
        for n in &names[t] {
            tell(&mut socket, json!({"op": "login", "user": n}))?;
        }
        let (create, more) = table_requests(seats, &names[t], &format!("table {t}"));
        joins.push(more);
        let n = tell(&mut socket, create)?;
        waiting.insert(n, ("createTable", t));
    }
    let (mut over, mut failed) = (vec![false; tables.len()], vec![false; tables.len()]);
    let mut line = vec![];
    while Instant::now() < until && (0..tables.len()).any(|t| !over[t] && !failed[t]) {
        match from.read_until(b'\n', &mut line) {
            Ok(0) => {
                *out.errors.entry("the server closed the connection".into()).or_default() += 1;
                break;
            }
            Ok(_) if line.ends_with(b"\n") => {}
            Ok(_) => continue,
            // What was read of a line so far is kept.
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(e) => return Err(e),
        }
        out.lines += 1;
        out.bytes += line.len() as u64;
        let parsed = serde_json::from_slice::<Value>(&line);
        if let Some(m) = parsed.as_ref().ok().and_then(|v| v["method"].as_str()) {
            let n = out.kinds.get(m).copied().unwrap_or(0);
            // The first of a kind, then ever fewer.
            if n < 3 || n.is_power_of_two() {
                let s = out.samples.entry(m.into()).or_default();
                if s.len() < SAMPLES {
                    s.push(String::from_utf8_lossy(&line).trim_end().into());
                }
            }
        }
        line.clear();
        let v = match parsed {
            Ok(v) => v,
            Err(e) => {
                *out.errors.entry(format!("not JSON: {e}")).or_default() += 1;
                continue;
            }
        };
        if let Some(n) = v["id"].as_u64() {
            let r = &v["result"];
            let what = waiting.remove(&n);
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
                    ids[t] = r["tableId"].as_str().unwrap_or("").into();
                    for mut j in std::mem::take(&mut joins[t]) {
                        j["tableId"] = json!(ids[t]);
                        let n = tell(&mut socket, j)?;
                        waiting.insert(n, ("joinTable", t));
                    }
                }
                Some(("joinTable", t)) => {
                    joined[t] += 1;
                    if joined[t] == tables[t].len() {
                        let n = tell(&mut socket, json!({"op": "startMatch", "user": names[t][0], "tableId": ids[t]}))?;
                        waiting.insert(n, ("startMatch", t));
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
        *out.kinds.entry(method.into()).or_default() += 1;
        let bot = bots.entry(user.into()).or_default();
        out.latest = out.latest.max(d["gameView"]["turn"].as_i64().or(d["turn"].as_i64()).unwrap_or(0));
        match method {
            "START_GAME" => {
                bot.game = d["gameId"].as_str().unwrap_or("").into();
                bot.id = d["playerId"].as_str().unwrap_or("").into();
            }
            "GAME_ERROR" => *out.errors.entry(d.as_str().unwrap_or("").lines().next().unwrap_or("").into()).or_default() += 1,
            "GAME_OVER" => {
                if !std::mem::replace(&mut over[t], true) {
                    out.finished += 1;
                    out.turns += d["gameView"]["turn"].as_i64().unwrap_or(0);
                    out.ends.push(d["message"].as_str().unwrap_or("").into());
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
                    out.waits.push(t.elapsed().as_micros() as u64);
                }
                let (kind, value) = bot.answer(m, d, &mut rng);
                out.answers += 1;
                let (game, id) = (bot.game.clone(), bot.id.clone());
                asked.insert(game.clone(), Instant::now());
                tell(&mut socket, json!({"op": "send", "user": user, "gameId": game, "kind": kind, "value": value, "playerId": id}))?;
            }
            m => *out.errors.entry(format!("unknown message {m}")).or_default() += 1,
        }
    }
    // The server may be gone, which has been said.
    let mut last = Ok(0);
    for v in ids.iter().zip(&names).filter(|t| !t.0.is_empty()).flat_map(|(id, n)| clear_requests(id, n)) {
        last = last.and_then(|_| tell(&mut socket, v));
    }
    let until = Instant::now() + Duration::from_secs(5);
    // It might not read what has been sent to it if this hung up with something unread.
    while last.as_ref().is_ok_and(|n| *n > 0) && Instant::now() < until {
        match from.read_until(b'\n', &mut line) {
            Ok(0) => break,
            Ok(_) if line.ends_with(b"\n") => {
                if serde_json::from_slice::<Value>(&line).is_ok_and(|v| v["id"].as_u64() == last.as_ref().ok().copied()) {
                    break;
                }
                line.clear();
            }
            Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => break,
            _ => {}
        }
    }
    out.waits.sort_unstable();
    Ok(out)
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

pub fn bench(live: impl FnOnce(crate::live::Send) -> crate::live::Live, users: usize, seed: u64, most: u64, until: Instant) -> (Bench, crate::live::Live) {
    use std::hash::Hasher;
    use std::sync::{Arc, Mutex};
    let sent: Arc<Mutex<Vec<(String, String, String)>>> = Default::default();
    let to = sent.clone();
    let mut live = live(Arc::new(move |u, m, d| to.lock().unwrap().push((u.into(), m.into(), d.into()))));
    let mut rng = Heap::default();
    rng.seed(seed);
    let mut bots: HashMap<String, Bot> = HashMap::with_capacity(users);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// An engine that ends the game at every table at once, and gives its address. It takes nobody at the
    /// first if `refuses`, and else stops for a while in the middle of saying who won there. In the end it
    /// says what it was asked for.
    fn engine(refuses: bool) -> (String, std::thread::JoinHandle<Vec<Value>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap().to_string();
        let work = move || {
            let mut out = l.accept().unwrap().0;
            let (mut tables, mut heard) = (0, vec![]);
            for r in BufReader::new(out.try_clone().unwrap()).lines() {
                let r: Value = serde_json::from_str(&r.unwrap()).unwrap();
                let mut say = |v: Value| out.write_all(format!("{v}\n").as_bytes());
                let refused = refuses && r["op"] == "joinTable" && r["tableId"] == "1";
                tables += (r["op"] == "createTable") as usize;
                // It hangs up on nobody, but they may be gone.
                let _ = say(if refused { json!({"id": r["id"], "result": {"joined": false, "unresolved": ["Sol Rink"]}, "ok": true}) } else { json!({"id": r["id"], "result": {"tableId": tables.to_string()}, "ok": true}) });
                if r["op"] == "startMatch" {
                    // Somebody else is playing here too.
                    let _ = say(json!({"user": "bot_1_0_0", "method": "GAME_ASK", "data": {"message": "Yes?"}}));
                    let _ = say(json!({"user": r["user"], "method": "START_GAME", "data": {"gameId": "g", "playerId": "p"}}));
                    let over = format!("{}\n", json!({"user": r["user"], "method": "GAME_OVER", "data": {"message": "Ren\u{e9} has won"}}));
                    let (now, later) = over.as_bytes().split_at(over.find('\u{e9}').unwrap() + 1);
                    let _ = out.write_all(now);
                    // Longer than anybody waits for the rest of a line at once.
                    std::thread::sleep(Duration::from_millis(if refuses { 0 } else { 700 }));
                    let _ = out.write_all(later);
                }
                heard.push(r);
            }
            heard
        };
        (at, std::thread::spawn(work))
    }
    fn two() -> Vec<Seat> {
        vec![Seat { name: "one".into(), deck: Default::default(), skill: None }; 2]
    }

    #[test]
    fn a_table_that_every_seat_is_refused_at_does_not_end_the_others() {
        let (at, engine) = engine(true);
        let r = play(&at, &[two(), two()], 1, Instant::now() + Duration::from_secs(10)).unwrap();
        assert_eq!((r.finished, r.errors.get("table"), r.errors.get("unknown cards: [\"Sol Rink\"]")), (1, Some(&1), Some(&2)));
        engine.join().unwrap();
    }

    #[test]
    fn a_line_may_stop_in_the_middle_of_a_letter() {
        let (at, engine) = engine(false);
        let r = play(&at, &[two()], 1, Instant::now() + Duration::from_secs(10)).unwrap();
        assert_eq!((r.finished, r.errors.len()), (1, 0));
        assert!(r.ends.iter().any(|e| e.contains("Ren\u{e9} has won")), "{:?}", r.ends);
        engine.join().unwrap();
    }

    #[test]
    fn a_server_that_others_play_on_too_is_left_as_it_was() {
        let (at, engine) = engine(true);
        let r = play(&at, &[two(), two()], 1, Instant::now() + Duration::from_secs(10)).unwrap();
        assert_eq!(r.answers, 0);
        let heard = engine.join().unwrap();
        let of = |op: &str, what: &str| heard.iter().filter(|r| r["op"] == op).map(|r| r[what].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert!(heard.iter().all(|r| r["user"] != "bot_1_0_0"));
        // Those of another run with the same seed are called something else.
        let names = of("login", "user");
        assert!(names.len() == 4 && names.iter().all(|n| crate::game::is_name(n)));
        assert_eq!((of("logout", "user"), of("removeTable", "tableId")), (names.clone(), vec!["1".to_string(), "2".into()]));
        assert_eq!(of("removeTable", "user"), [names[0].clone(), names[2].clone()]);
        assert_ne!(own("bot"), own("bot"));
    }

    #[test]
    fn a_server_that_goes_away_is_an_error() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap().to_string();
        let engine = std::thread::spawn(move || {
            let mut from = BufReader::new(l.accept().unwrap().0);
            // Two people, their table, and then it is gone.
            (0..3).for_each(|_| drop(from.read_line(&mut String::new())));
        });
        let r = play(&at, &[two()], 1, Instant::now() + Duration::from_secs(10)).unwrap();
        assert_eq!((r.finished, r.errors), (0, [("the server closed the connection".to_string(), 1)].into()));
        engine.join().unwrap();
    }
}
