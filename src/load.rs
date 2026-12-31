//! Many tables played at once at a person's pace, against any server that speaks the bridge's
//! protocol, and what that costs the server: processor time, memory, and how long players wait.
use crate::bots::{clear, own, table_requests, Booked, Bot, Waits, LATE};
use crate::crash::is_played;
use crate::game::Seat;
use crate::server::asks;
use crate::vm::value::Heap;
use crate::wire::{refusal, Wire};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::process::Command;
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::{Duration, Instant};

pub struct Plan {
    /// The server's processes, for what they use. They must be on this machine.
    pub pids: Vec<u32>,
    /// How long a player thinks, on average.
    pub pace: Duration,
    /// Answers each table gives at once first, so that what is measured is the middle of a game.
    pub warm: u32,
    /// How long to measure for, once every table is there.
    pub steady: Duration,
    /// When to stop waiting for them.
    pub most: Duration,
    pub seed: u64,
}

#[derive(Default)]
pub struct Found {
    pub tables: usize,
    /// Tables that answered something while it was measured.
    pub live: usize,
    pub ended: usize,
    /// How long it took until every table was there, if they ever were.
    pub ready: Option<Duration>,
    /// How long it was measured for: 0 if the run was cut off before that was over.
    pub secs: f64,
    pub answers: u64,
    /// Which turn those tables were at in the end, on average.
    pub turn: f64,
    /// From an answer to the same table's next question. While measured, and before.
    pub waits: Waits,
    pub warm: Waits,
    /// Seconds of processor time and highest resident MB while measured, for each process that was named.
    pub cpu: Vec<f64>,
    pub mb: Vec<f64>,
    /// The processor time of the players, which share the machine, if `ps` can tell.
    pub own: Option<f64>,
    pub bytes: u64,
    pub errors: BTreeMap<String, u32>,
}
impl Found {
    /// All of that in words, and nothing that was not measured.
    pub fn report(&self) -> String {
        let list = |v: &[f64]| v.iter().map(|x| format!("{x:.1}")).collect::<Vec<_>>().join("+");
        let mut said = vec![
            format!("{} tables, {} games over", self.tables, self.ended),
            self.ready.map_or("not all there in time".into(), |r| format!("all there after {:.0} s", r.as_secs_f64())),
        ];
        said.extend(self.warm.told().map(|w| format!("wait for the next question while warming up {w}")));
        let mut measured = vec![match self.answers {
            0 => "no answers".into(),
            n => format!("{n} answers from {} tables, which came to turn {:.1}", self.live, self.turn),
        }];
        measured[0] += &if self.secs > 0.0 { format!(", in {:.1} s", self.secs) } else { ", until it was cut off".into() };
        measured.extend(self.waits.told().map(|w| format!("wait for the next question {w}")));
        if self.secs > 0.0 {
            if !self.cpu.is_empty() {
                let cpu: f64 = self.cpu.iter().sum();
                measured.push(format!("cpu {} s = {:.2} cores", list(&self.cpu), cpu / self.secs));
                if self.answers > 0 {
                    measured.push(format!("{:.1} ms of it an answer", cpu * 1e3 / self.answers as f64));
                }
                measured.push(format!("memory {} MB", list(&self.mb)));
            }
            measured.extend(self.own.map(|own| format!("the players used {:.2} cores", own / self.secs)));
        }
        measured.push(format!("{} MB sent in all", self.bytes >> 20));
        format!("{}\n{}", said.join("; "), measured.join("; "))
    }
}

/// Processor seconds and resident MB of each process, by `ps`, which on Linux knows only whole seconds.
fn usage(pids: &[u32]) -> Result<Vec<(f64, f64)>, String> {
    if pids.is_empty() {
        return Ok(vec![]);
    }
    let list = pids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let out = Command::new("ps").args(["-o", "pid=,stat=,rss=,time=", "-p", &list]).output().map_err(|e| format!("cannot ask ps what the processes use: {e}"))?;
    let mut found = HashMap::new();
    for l in String::from_utf8_lossy(&out.stdout).lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if let [pid, stat, rss, time] = f[..] {
            // One that has ended may still be listed.
            if !stat.starts_with('Z') {
                found.insert(pid.parse().unwrap_or(0), (seconds(time), rss.parse::<f64>().unwrap_or(0.0) / 1024.0));
            }
        }
    }
    let said = String::from_utf8_lossy(&out.stderr);
    if let (true, Some(why)) = (found.is_empty(), said.lines().next()) {
        return Err(format!("cannot ask ps what the processes use: {why}"));
    }
    pids.iter().map(|p| found.get(p).copied().ok_or(format!("there is no process {p}"))).collect()
}
/// What each has used since, if they are the same processes: another one may have got the number.
fn since(pids: &[u32], was: &[(f64, f64)], is: &[(f64, f64)]) -> Result<Vec<f64>, String> {
    pids.iter().zip(was).zip(is).map(|((p, was), is)| if is.0 >= was.0 { Ok(is.0 - was.0) } else { Err(format!("process {p} is another one now")) }).collect()
}

/// How long this is that `ps` writes as [[days-]hours:]minutes:seconds.
fn seconds(time: &str) -> f64 {
    let (days, rest) = time.split_once('-').unwrap_or(("0", time));
    let number = |t: &str| t.parse().unwrap_or(0.0);
    number(days) * 86400.0 + rest.split(':').fold(0.0, |t, p| t * 60.0 + number(p))
}

/// What an event is called, which is near its start, before its data.
fn method(line: &str) -> &str {
    // If a letter lies across the end of that, all of the line will do.
    let start = line.get(..400).unwrap_or(line);
    start.split_once("\"method\":\"").and_then(|(_, rest)| rest.split_once('"')).map_or("", |(name, _)| name)
}

#[derive(Default)]
struct Table {
    booked: Booked,
    /// What is still to be done to start it, one thing after another.
    steps: Vec<Value>,
    answers: u32,
    turn: i64,
    asked: Option<Instant>,
    over: bool,
    /// It was never there, and is not waited for any more.
    refused: bool,
    measured: bool,
}

impl Table {
    /// Whether it has got as far as it is to be before anything is measured, or needs no more waiting for.
    fn is_there(&self, warm: u32) -> bool {
        self.over || self.refused || self.answers >= warm.max(1)
    }
    /// Notes which table it is, if this is the reply that says so.
    fn opened(&mut self, reply: &Value) {
        self.booked.opening = false;
        if let Some(id) = reply["result"]["tableId"].as_str() {
            self.booked.table = id.into();
        }
    }
}

pub fn run(addr: &str, tables: &[Vec<Seat>], plan: &Plan) -> Result<Found, String> {
    usage(&plan.pids)?;
    let wire = Wire::open(addr, "")?;
    let mut out = Found { tables: tables.len(), ..Default::default() };
    // The seats of a table are named after it.
    let ours = own("load") + "_";
    let mut at: Vec<Table> = (0..tables.len()).map(|t| Table { booked: Booked { names: (0..tables[t].len()).map(|s| format!("{ours}{t}_{s}")).collect(), ..Default::default() }, ..Default::default() }).collect();
    // If the connection goes down there is still something to report, and something to take away.
    if let Err(e) = play(wire, tables, plan, &ours, &mut at, &mut out) {
        *out.errors.entry(e).or_default() += 1;
    }
    if let Err(e) = clear(addr, &at.iter().map(|t| t.booked.clone()).collect::<Vec<_>>()) {
        *out.errors.entry(format!("not everything could be taken away: {e}")).or_default() += 1;
    }
    let seen: Vec<&Table> = at.iter().filter(|t| t.measured).collect();
    out.live = seen.len();
    out.turn = seen.iter().map(|t| t.turn as f64).sum::<f64>() / seen.len().max(1) as f64;
    Ok(out)
}
fn play(wire: Wire, tables: &[Vec<Seat>], plan: &Plan, ours: &str, at: &mut [Table], out: &mut Found) -> Result<(), String> {
    let (mut to, mut from) = wire.ends();
    let (tx, rx) = channel::<(Instant, usize, String)>();
    // Lines are timed as they arrive, whatever the players are busy with. Only questions and what
    // moves a table on are looked into, and of the others it is known how long they were.
    std::thread::spawn(move || {
        while let Ok(line) = from.next() {
            let Some(line) = line else { continue };
            let long = line.len();
            let line = String::from_utf8_lossy(&line);
            let m = method(&line);
            let passing = matches!(m, "GAME_INIT" | "GAME_UPDATE" | "GAME_UPDATE_AND_INFORM" | "CHATMESSAGE" | "GAME_INFORM_PERSONAL" | "JOINED_TABLE");
            if tx.send((Instant::now(), long, if passing { String::new() } else { line.into_owned() })).is_err() {
                break;
            }
        }
    });
    let mut rng = Heap::default();
    rng.seed(plan.seed);
    let mut bots: HashMap<String, Bot> = HashMap::new();
    let mut waiting: HashMap<u64, usize> = HashMap::new();
    // What is to be answered, by when and in the order that it was asked: at which table, by whom, and what.
    let mut due: BTreeMap<(Instant, u64), (usize, String, Value)> = BTreeMap::new();
    let mut count = 0;
    let start = Instant::now();
    let mut opened = 0;
    // Nobody asked for that one, so the run does without it if it has to.
    let own = || Some(usage(&[std::process::id()]).ok()?[0].0);
    let mut measuring: Option<(Instant, Vec<(f64, f64)>, Option<f64>)> = None;
    let mut look = Instant::now();
    // If the connection goes down, what came before that is still read below.
    let end = 'played: loop {
        let now = Instant::now();
        // A few tables sit down at a time, as they would.
        while opened < at.len() && start.elapsed() >= Duration::from_millis(40 * opened as u64) {
            let names = &at[opened].booked.names;
            let (create, joins) = table_requests(&tables[opened], names, &format!("load {opened}"));
            let mut steps: Vec<Value> = names.iter().map(|n| json!({"op": "login", "user": n})).collect();
            steps.push(create);
            steps.extend(joins);
            steps.push(json!({"op": "startMatch", "user": names[0]}));
            match to.tell(steps.remove(0)) {
                Ok(n) => waiting.insert(n, opened),
                Err(e) => break 'played Err(e),
            };
            at[opened].steps = steps;
            opened += 1;
        }
        while let Some(first) = due.first_entry().filter(|d| d.key().0 <= now) {
            let (t, user, d) = first.remove();
            // The game may have ended while they thought.
            if at[t].over {
                continue;
            }
            let Some(bot) = bots.get_mut(&user) else { continue };
            let (kind, value) = bot.answer(d["method"].as_str().unwrap_or(""), &d["data"], &mut rng);
            let say = json!({"op": "send", "user": user, "gameId": bot.game, "kind": kind, "value": value, "playerId": bot.id});
            at[t].asked = Some(Instant::now());
            if let Err(e) = to.tell(say) {
                break 'played Err(e);
            }
            at[t].answers += 1;
            if measuring.is_some() {
                out.answers += 1;
                at[t].measured = true;
            }
        }
        match &measuring {
            None => {
                let missing = at.iter().filter(|t| !t.is_there(plan.warm)).count();
                if missing == 0 || start.elapsed() > plan.most {
                    if missing == 0 {
                        out.ready = (!at.iter().any(|t| t.refused)).then(|| start.elapsed());
                    } else {
                        *out.errors.entry(format!("{missing} of {} tables were not there after {:.0} s", at.len(), plan.most.as_secs_f64())).or_default() += 1;
                    }
                    match usage(&plan.pids) {
                        Ok(was) => {
                            out.mb = was.iter().map(|u| u.1).collect();
                            measuring = Some((Instant::now(), was, own()));
                        }
                        Err(e) => break Err(e),
                    }
                }
            }
            Some((from, was, mine)) if look.elapsed() > Duration::from_secs(1) || from.elapsed() > plan.steady => {
                look = Instant::now();
                match usage(&plan.pids).and_then(|is| Ok((since(&plan.pids, was, &is)?, is))) {
                    Ok((used, is)) => {
                        out.mb.iter_mut().zip(&is).for_each(|(m, u)| *m = m.max(u.1));
                        if from.elapsed() > plan.steady {
                            out.secs = from.elapsed().as_secs_f64();
                            out.own = mine.and_then(|mine| Some(own()? - mine));
                            out.cpu = used;
                            break Ok(());
                        }
                    }
                    Err(e) => break Err(e),
                }
            }
            _ => {}
        }
        let next = due.keys().next().map_or(Duration::from_millis(20), |d| d.0.saturating_duration_since(Instant::now())).min(Duration::from_millis(20));
        let (came, long, line) = match rx.recv_timeout(next) {
            Ok(l) => l,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(_) => break Err("the server closed the connection".into()),
        };
        out.bytes += long as u64;
        if line.is_empty() {
            continue;
        }
        let Ok(mut v) = serde_json::from_str::<Value>(&line) else {
            *out.errors.entry("not JSON".into()).or_default() += 1;
            continue;
        };
        if let Some(n) = v["id"].as_u64() {
            let what = waiting.remove(&n);
            if let Some(t) = what {
                at[t].opened(&v);
            }
            if let Some(e) = refusal(&v) {
                *out.errors.entry(e.chars().take(200).collect()).or_default() += 1;
                if let Some(t) = what {
                    at[t].refused = true;
                }
                continue;
            }
            let Some(t) = what else { continue };
            if !at[t].steps.is_empty() {
                let mut next = at[t].steps.remove(0);
                next["tableId"] = json!(at[t].booked.table);
                at[t].booked.opening = next["op"] == "createTable";
                match to.tell(next) {
                    Ok(n) => waiting.insert(n, t),
                    Err(e) => break Err(e),
                };
            }
            continue;
        }
        let (user, method) = (v["user"].as_str().unwrap_or("").to_string(), v["method"].as_str().unwrap_or("").to_string());
        let Some(t) = user.strip_prefix(ours).and_then(|u| u.split('_').next()).and_then(|t| t.parse::<usize>().ok()) else { continue };
        match method.as_str() {
            "" => *out.errors.entry(format!("{} {}", v["event"].as_str().unwrap_or("?"), v["message"].as_str().unwrap_or("")).chars().take(120).collect()).or_default() += 1,
            "START_GAME" => bots.entry(user).or_default().sit(&v["data"]),
            "GAME_ERROR" => *out.errors.entry(v["data"].to_string().chars().take(160).collect()).or_default() += 1,
            "GAME_OVER" => {
                let end = v["data"]["message"].as_str().unwrap_or("");
                if std::mem::replace(&mut at[t].over, true) {
                } else if is_played(end) {
                    out.ended += 1;
                } else {
                    *out.errors.entry(end.into()).or_default() += 1;
                }
            }
            m if asks(m) => {
                if let Some(a) = at[t].asked.take() {
                    let long = came.saturating_duration_since(a);
                    // What was asked in the rush of warming up belongs to it, whenever the reply comes.
                    if measuring.as_ref().is_some_and(|m| a >= m.0) { out.waits.0.push(long) } else { out.warm.0.push(long) }
                }
                at[t].turn = at[t].turn.max(v["data"]["gameView"]["turn"].as_i64().unwrap_or(0));
                // Between half and one and a half times as long as usual.
                let think = if at[t].answers < plan.warm { Duration::ZERO } else { plan.pace.mul_f64(0.5 + (rng.random() >> 44) as f64 / (1u64 << 20) as f64) };
                count += 1;
                Bot::trim(&mut v["data"]);
                // Asked again, as by a server that came back, they answer that alone.
                due.retain(|_, d| d.1 != user);
                due.insert((came + think, count), (t, user, v));
            }
            _ => {}
        }
    };
    if measuring.is_some() { &mut out.waits } else { &mut out.warm }.end(at.iter().filter(|t| !t.over).filter_map(|t| t.asked));
    // Of those that are only being opened it is still to be heard which they are.
    let until = Instant::now() + LATE;
    while at.iter().any(|t| t.booked.opening) {
        let Ok((_, _, line)) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) else { break };
        let v = serde_json::from_str::<Value>(&line).unwrap_or_default();
        if let Some(t) = v["id"].as_u64().and_then(|n| waiting.remove(&n)) {
            at[t].opened(&v);
            if let Some(e) = refusal(&v) {
                *out.errors.entry(e.chars().take(200).collect()).or_default() += 1;
            }
        }
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bots::stand_in::{asks_once, ends_one, engine, goes_down, hang_up, loses, over, say, takes_away, two};

    fn plan(steady: u64) -> Plan {
        Plan { pids: vec![], pace: Duration::ZERO, warm: 0, steady: Duration::from_millis(steady), most: Duration::from_secs(60), seed: 1 }
    }

    #[test]
    fn a_table_is_taken_away_however_the_run_ends() {
        // Its two tables are over at once, won or lost, the connection is lost, also while one opens, or the time is up
        // while one does.
        let both = &["1", "2"][..];
        let ends: [(_, fn(&Value, &mut std::net::TcpStream) -> bool, _, _); 6] = [
            (false, |_, _| false, 0, both),
            (false, loses, 1, both),
            (false, |r, out| r["op"] == "startMatch" && r["tableId"] == "2" && hang_up(out), 1, both),
            // That one cannot be named, which is an error of its own.
            (false, |r, out| r["op"] == "createTable" && hang_up(out), 2, &both[..0]),
            // The tables are not there when they should be, which is an error too.
            (true, |r, _| r["op"] == "createTable" && { std::thread::sleep(Duration::from_millis(2000)); false }, 1, &both[..1]),
            // The same, and it is refused then.
            (true, |r, out| r["op"] == "createTable" && { std::thread::sleep(Duration::from_millis(2000)); say(out, json!({"id": r["id"], "ok": false, "error": "no more tables"})).is_ok() }, 2, &both[..0]),
        ];
        for (late, odd, errors, tables) in ends {
            let (at, engine) = engine(2, odd);
            let p = plan(300);
            let r = run(&at, &[two(), two()], &Plan { most: if late { p.steady } else { p.most }, ..p }).unwrap();
            assert_eq!(r.errors.len(), errors, "{:?}", r.errors);
            // The report says so as well.
            let (cut, told) = (r.errors.contains_key("the server closed the connection"), r.report());
            assert_eq!((told.contains("until it was cut off"), told.contains(", in 0.")), (cut, !cut), "{told}");
            assert_eq!((r.errors.contains_key("2 of 2 tables were not there after 0 s"), told.contains("not all there in time")), (late, cut || late), "{told} {:?}", r.errors);
            let heard = engine.join().unwrap();
            assert!(takes_away(&heard[1], &heard[0], tables), "{heard:?}");
            if tables == both {
                // Each match is started once, when everybody sits there.
                let ops: Vec<&str> = heard[0].iter().filter(|r| r["tableId"] == "1").map(|r| r["op"].as_str().unwrap()).collect();
                assert_eq!(ops, ["joinTable", "joinTable", "startMatch"]);
            }
        }
    }

    #[test]
    fn nothing_is_told_that_was_not_measured() {
        let mut r = Found { tables: 2, ended: 1, ..Default::default() };
        assert_eq!(r.report(), "2 tables, 1 games over; not all there in time\nno answers, until it was cut off; 0 MB sent in all");
        r = Found { answers: 10, live: 2, turn: 3.5, waits: Waits(vec![Duration::from_millis(2), Duration::from_millis(1)]), ..r };
        assert_eq!(r.report().lines().nth(1).unwrap(), "10 answers from 2 tables, which came to turn 3.5, until it was cut off; wait for the next question 2.0 ms (half) 2.0 (95%) 2.0 (99%) 2.0 (most); 0 MB sent in all");
        r = Found { ready: Some(Duration::from_secs(3)), warm: Waits(vec![Duration::from_millis(4)]), waits: Waits::default(), secs: 2.0, own: Some(1.0), bytes: 5 << 20, ..r };
        assert_eq!(r.report(), "2 tables, 1 games over; all there after 3 s; wait for the next question while warming up 4.0 ms (half) 4.0 (95%) 4.0 (99%) 4.0 (most)\n10 answers from 2 tables, which came to turn 3.5, in 2.0 s; the players used 0.50 cores; 5 MB sent in all");
        r = Found { cpu: vec![3.0, 1.0], mb: vec![20.0, 30.0], ..r };
        assert!(r.report().ends_with("in 2.0 s; cpu 3.0+1.0 s = 2.00 cores; 400.0 ms of it an answer; memory 20.0+30.0 MB; the players used 0.50 cores; 5 MB sent in all"), "{}", r.report());
        (r.answers, r.own) = (0, None);
        assert!(r.report().ends_with("no answers, in 2.0 s; cpu 3.0+1.0 s = 2.00 cores; memory 20.0+30.0 MB; 5 MB sent in all"), "{}", r.report());
    }

    #[test]
    fn an_answer_goes_by_what_was_asked() {
        let (tx, rx) = channel();
        // Every answer brings the next question, in which one thing can be played.
        let asks = move |r: &Value, out: &mut std::net::TcpStream| {
            let ask = json!({"user": r["user"], "method": "GAME_SELECT", "data": {"message": "Play spells and abilities", "options": {}, "gameView": {"turn": 1, "canPlayObjects": {"objects": {"card": {"other": ["x"]}}}}}});
            if r["op"] == "send" {
                tx.send(r.clone()).unwrap();
            }
            asks_once(r, out) || r["op"] == "send" && say(out, ask).is_ok()
        };
        let (at, engine) = engine(2, asks);
        run(&at, &[two()], &plan(400)).unwrap();
        engine.join().unwrap();
        let said: Vec<Value> = rx.iter().collect();
        assert!(said.iter().all(|s| s["gameId"] == "1" && s["playerId"] == "p") && said.iter().any(|s| s["value"] == "card"), "{said:?}");
    }

    #[test]
    fn a_question_that_does_not_wait_any_more_is_not_answered() {
        // While they think, the first game ends, and in the second one they are asked again.
        let more = |r: &Value, out: &mut std::net::TcpStream| {
            let next = if r["tableId"] == "1" { over(&r["user"]) } else { json!({"user": r["user"], "method": "GAME_ASK", "data": {}}) };
            asks_once(r, out) && say(out, next).is_ok()
        };
        let (at, engine) = engine(2, more);
        let r = run(&at, &[two(), two()], &Plan { pace: Duration::from_millis(400), ..plan(500) }).unwrap();
        let heard = engine.join().unwrap().concat();
        assert_eq!(heard.iter().filter(|h| h["op"] == "send").map(|h| &h["gameId"]).collect::<Vec<_>>(), ["2"]);
        assert!(r.ended == 1 && r.errors.is_empty(), "{:?}", r.errors);
    }

    #[test]
    fn every_line_counts_for_what_was_sent() {
        // Nobody looks into the first of these, as it is written like the server does.
        let long = |r: &Value, out: &mut std::net::TcpStream| r["op"] == "startMatch" && {
            for m in ["CHATMESSAGE", "GAME_INFORM"] {
                let line = format!("{{\"event\":\"callback\",\"user\":{},\"method\":\"{m}\",\"data\":\"{}\"}}\n", r["user"], "x".repeat(50_000));
                std::io::Write::write_all(out, line.as_bytes()).unwrap();
            }
            loses(r, out)
        };
        let (at, engine) = engine(2, long);
        let r = run(&at, &[two()], &plan(300)).unwrap();
        assert!((100_000..110_000).contains(&r.bytes), "{}", r.bytes);
        engine.join().unwrap();
    }

    #[test]
    fn a_table_that_was_refused_was_never_there() {
        let (at, engine) = engine(2, |r, out| r["op"] == "createTable" && say(out, json!({"id": r["id"], "ok": false, "error": "no more tables"})).is_ok());
        let r = run(&at, &[two(), two()], &plan(300)).unwrap();
        assert_eq!((r.ready, r.errors), (None, [("no more tables".to_string(), 2)].into()));
        engine.join().unwrap();
    }

    #[test]
    fn whoever_still_waits_when_it_ends_has_waited_that_long() {
        // Also if the connection is lost before that, while it is measured or before.
        let ends = [(asks_once as fn(&Value, &mut std::net::TcpStream) -> bool, 400, 0, 0, (1, 0)), (ends_one, 400, 0, 1, (0, 0)), (goes_down, 60_000, 0, 0, (1, 0)), (goes_down, 60_000, 9, 0, (0, 1))];
        for (odd, steady, warm, ended, waits) in ends {
            let (at, engine) = engine(2, odd);
            let most = if warm == 0 { 300 } else { 60_000 };
            let r = run(&at, &[two(), two()], &Plan { most: Duration::from_millis(most), warm, ..plan(steady) }).unwrap();
            assert_eq!((r.ended, (r.waits.0.len(), r.warm.0.len())), (ended, waits), "{}", r.report());
            assert!(r.waits.0.iter().chain(&r.warm.0).all(|w| *w > Duration::from_millis(300)), "{}", r.report());
            engine.join().unwrap();
        }
    }

    #[test]
    fn a_process_has_to_be_there_all_the_time() {
        if Command::new("ps").output().is_err() {
            // Not every container has it, and without it there is nothing to try.
            return;
        }
        let with = |pid: u32, plan: Plan, odd: fn(&Value, &mut std::net::TcpStream) -> bool| {
            let (at, engine) = engine(2, odd);
            let r = run(&at, &[two()], &Plan { pids: vec![pid], ..plan }).unwrap();
            let heard = engine.join().unwrap();
            assert!(takes_away(&heard[1], &heard[0], &["1"]), "{heard:?}");
            r
        };
        let r = with(std::process::id(), plan(300), |_, _| false);
        assert!(r.errors.is_empty() && r.cpu.len() == 1 && r.mb[0] > 1.0 && r.report().contains("; cpu "), "{:?} {}", r.errors, r.report());
        // It ends before the time is up, and is still listed, as nobody has asked how it ended. The table that
        // is being opened then is taken away as well.
        let mut short = Command::new("sleep").arg("1.5").spawn().unwrap();
        let r = with(short.id(), Plan { most: Duration::ZERO, ..plan(60_000) }, |r, _| r["op"] == "createTable" && { std::thread::sleep(Duration::from_secs(3)); false });
        assert_eq!(r.errors.into_keys().collect::<Vec<_>>(), ["1 of 1 tables were not there after 0 s".to_string(), format!("there is no process {}", short.id())]);
        assert!(r.cpu.is_empty() && r.secs == 0.0);
        // Then it is not listed any more, and nothing is asked of any server.
        short.wait().unwrap();
        assert_eq!(run("127.0.0.1:1", &[two()], &Plan { pids: vec![short.id()], ..plan(300) }).err(), Some(format!("there is no process {}", short.id())));
        // Another one with its number has used less.
        assert_eq!(since(&[7, 8], &[(1.0, 0.0), (2.0, 0.0)], &[(1.5, 0.0), (2.0, 0.0)]), Ok(vec![0.5, 0.0]));
        assert!(since(&[7, 8], &[(1.0, 0.0), (2.0, 0.0)], &[(1.5, 0.0), (0.5, 0.0)]).is_err_and(|e| e.contains("process 8")));
    }

    #[test]
    fn a_day_of_processor_time_has_24_hours() {
        assert_eq!(["0:01.50", "59:59", "23:59:59", "1-00:00:01", "2-03:04:05"].map(seconds), [1.5, 3599.0, 86399.0, 86401.0, 183845.0]);
    }

    #[test]
    fn an_event_may_have_any_letters_in_it() {
        for n in 330..360 {
            let line = format!("{{\"event\":\"callback\",\"user\":\"l1_0_0\",\"method\":\"GAME_INFORM\",\"data\":\"{}Æther Vial\"}}", "x".repeat(n));
            assert_eq!(method(&line), "GAME_INFORM");
        }
        assert_eq!((method("{\"id\":1}"), method("")), ("", ""));
    }
}
