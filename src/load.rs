//! Many tables played at once at a person's pace, against any server that speaks the bridge's
//! protocol, and what that costs the server: processor time, memory, and how long players wait.
use crate::bots::{clear, own, table_requests, Booked, Bot, LATE};
use crate::crash::is_played;
use crate::game::Seat;
use crate::server::asks;
use crate::vm::value::Heap;
use crate::wire::{refusal, Wire};
use serde_json::{json, Value};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap};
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
    pub ready: Duration,
    /// How long it was measured for: 0 if the run was cut off before that was over.
    pub secs: f64,
    pub answers: u64,
    pub turn: f64,
    /// From an answer to the same table's next question, in ms, sorted. While measured, and before.
    pub waits: Vec<f64>,
    pub warm: Vec<f64>,
    /// Seconds of processor time and highest resident MB while measured, for each process.
    pub cpu: Vec<f64>,
    pub mb: Vec<f64>,
    /// The same for the players, which share the machine.
    pub own: f64,
    pub bytes: u64,
    pub errors: BTreeMap<String, u32>,
}
impl Found {
    /// What the processes used while it was measured, unless the run was cut off before that was over.
    pub fn cost(&self) -> Option<String> {
        let list = |v: &[f64]| v.iter().map(|x| format!("{x:.1}")).collect::<Vec<_>>().join("+");
        let cpu: f64 = self.cpu.iter().sum();
        (self.secs > 0.0).then(|| format!("in {:.1} s; cpu {} s = {:.2} cores, {:.1} ms an answer; memory {} MB; the players used {:.2} cores", self.secs, list(&self.cpu), cpu / self.secs, cpu * 1e3 / self.answers.max(1) as f64, list(&self.mb), self.own / self.secs))
    }
}

/// Processor seconds and resident MB of each process, by `ps`.
fn usage(pids: &[u32]) -> Vec<(f64, f64)> {
    let list = pids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let out = Command::new("ps").args(["-o", "pid=,rss=,time=", "-p", &list]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let mut found = HashMap::new();
    for l in out.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if let [pid, rss, time] = f[..] {
            found.insert(pid.parse().unwrap_or(0), (seconds(time), rss.parse::<f64>().unwrap_or(0.0) / 1024.0));
        }
    }
    pids.iter().map(|p| found.get(p).copied().unwrap_or_default()).collect()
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
    measured: bool,
}

impl Table {
    /// Notes which table it is, if this is the reply that says so.
    fn opened(&mut self, reply: &Value) {
        self.booked.opening = false;
        if let Some(id) = reply["result"]["tableId"].as_str() {
            self.booked.table = id.into();
        }
    }
}

pub fn run(addr: &str, tables: &[Vec<Seat>], plan: &Plan) -> Result<Found, String> {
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
    out.waits.sort_by(f64::total_cmp);
    out.warm.sort_by(f64::total_cmp);
    Ok(out)
}
fn play(wire: Wire, tables: &[Vec<Seat>], plan: &Plan, ours: &str, at: &mut [Table], out: &mut Found) -> Result<(), String> {
    let (mut to, mut from) = wire.ends();
    let (tx, rx) = channel::<(Instant, String)>();
    // Lines are timed as they arrive, whatever the players are busy with. Only questions and what
    // moves a table on are looked into.
    std::thread::spawn(move || {
        while let Ok(line) = from.next() {
            let Some(line) = line else { continue };
            let line = String::from_utf8_lossy(&line);
            let m = method(&line);
            let passing = matches!(m, "GAME_INIT" | "GAME_UPDATE" | "GAME_UPDATE_AND_INFORM" | "CHATMESSAGE" | "GAME_INFORM_PERSONAL" | "JOINED_TABLE");
            if tx.send((Instant::now(), if passing { format!("{:01$}", "", line.len() >> 10) } else { line.into_owned() })).is_err() {
                break;
            }
        }
    });
    let mut rng = Heap::default();
    rng.seed(plan.seed);
    let mut bots: HashMap<String, (Bot, String, String)> = HashMap::new();
    let mut waiting: HashMap<u64, usize> = HashMap::new();
    let mut due: BinaryHeap<Reverse<(Instant, u64, usize, String)>> = BinaryHeap::new();
    let (mut kept, mut count): (HashMap<u64, Value>, u64) = (HashMap::new(), 0);
    let start = Instant::now();
    let mut opened = 0;
    let own = [std::process::id()];
    let mut measuring: Option<(Instant, Vec<(f64, f64)>, f64)> = None;
    let mut look = Instant::now();
    out.mb = vec![0.0; plan.pids.len()];
    loop {
        let now = Instant::now();
        // A few tables sit down at a time, as they would.
        while opened < at.len() && start.elapsed() >= Duration::from_millis(40 * opened as u64) {
            let names = &at[opened].booked.names;
            let (create, joins) = table_requests(&tables[opened], names, &format!("load {opened}"));
            let mut steps: Vec<Value> = names.iter().map(|n| json!({"op": "login", "user": n})).collect();
            steps.push(create);
            steps.extend(joins);
            steps.push(json!({"op": "startMatch", "user": names[0]}));
            waiting.insert(to.tell(steps.remove(0))?, opened);
            at[opened].steps = steps;
            opened += 1;
        }
        while due.peek().is_some_and(|Reverse(d)| d.0 <= now) {
            let Reverse((_, n, t, user)) = due.pop().unwrap();
            let Some(d) = kept.remove(&n) else { continue };
            let Some((bot, game, id)) = bots.get_mut(&user) else { continue };
            let (kind, value) = bot.answer(d["method"].as_str().unwrap_or(""), &d["data"], &mut rng);
            let say = json!({"op": "send", "user": user, "gameId": game, "kind": kind, "value": value, "playerId": id});
            at[t].asked = Some(Instant::now());
            to.tell(say)?;
            at[t].answers += 1;
            if measuring.is_some() {
                out.answers += 1;
                at[t].measured = true;
            }
        }
        match &measuring {
            None if (opened == at.len() && at.iter().all(|t| t.over || t.answers >= plan.warm)) || start.elapsed() > plan.most => {
                out.ready = start.elapsed();
                measuring = Some((Instant::now(), usage(&plan.pids), usage(&own)[0].0));
            }
            Some((from, was, mine)) => {
                if look.elapsed() > Duration::from_secs(1) || from.elapsed() > plan.steady {
                    look = Instant::now();
                    let is = usage(&plan.pids);
                    for (m, u) in out.mb.iter_mut().zip(&is) {
                        *m = m.max(u.1);
                    }
                    if from.elapsed() > plan.steady {
                        out.secs = from.elapsed().as_secs_f64();
                        out.cpu = is.iter().zip(was).map(|(a, b)| a.0 - b.0).collect();
                        out.own = usage(&own)[0].0 - mine;
                        break;
                    }
                }
            }
            _ => {}
        }
        let next = due.peek().map_or(Duration::from_millis(20), |Reverse(d)| d.0.saturating_duration_since(Instant::now())).min(Duration::from_millis(20));
        let (came, line) = match rx.recv_timeout(next) {
            Ok(l) => l,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(_) => return Err("the server closed the connection".into()),
        };
        if line.starts_with(' ') || line.is_empty() {
            out.bytes += (line.len() as u64) << 10;
            continue;
        }
        out.bytes += line.len() as u64;
        let Ok(v) = serde_json::from_str::<Value>(&line) else {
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
                    at[t].over = true;
                }
                continue;
            }
            let Some(t) = what else { continue };
            if !at[t].steps.is_empty() {
                let mut next = at[t].steps.remove(0);
                next["tableId"] = json!(at[t].booked.table);
                at[t].booked.opening = next["op"] == "createTable";
                waiting.insert(to.tell(next)?, t);
            }
            continue;
        }
        let (user, method) = (v["user"].as_str().unwrap_or("").to_string(), v["method"].as_str().unwrap_or("").to_string());
        let Some(t) = user.strip_prefix(ours).and_then(|u| u.split('_').next()).and_then(|t| t.parse::<usize>().ok()) else { continue };
        match method.as_str() {
            "" => *out.errors.entry(format!("{} {}", v["event"].as_str().unwrap_or("?"), v["message"].as_str().unwrap_or("")).chars().take(120).collect()).or_default() += 1,
            "START_GAME" => {
                let id = |k: &str| v["data"][k].as_str().unwrap_or("").to_string();
                bots.insert(user, (Bot::default(), id("gameId"), id("playerId")));
            }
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
                    let ms = came.saturating_duration_since(a).as_secs_f64() * 1e3;
                    // What was asked in the rush of warming up belongs to it, whenever the reply comes.
                    if measuring.as_ref().is_some_and(|m| a >= m.0) { out.waits.push(ms) } else { out.warm.push(ms) }
                }
                at[t].turn = at[t].turn.max(v["data"]["gameView"]["turn"].as_i64().unwrap_or(0));
                // Between half and one and a half times as long as usual.
                let think = if at[t].answers < plan.warm { Duration::ZERO } else { plan.pace.mul_f64(0.5 + (rng.random() >> 44) as f64 / (1u64 << 20) as f64) };
                count += 1;
                due.push(Reverse((came + think, count, t, user)));
                kept.insert(count, v);
            }
            _ => {}
        }
    }
    // Of those that are only being opened it is still to be heard which they are.
    let until = Instant::now() + LATE;
    while at.iter().any(|t| t.booked.opening) {
        let Ok((_, line)) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) else { break };
        let v = serde_json::from_str::<Value>(&line).unwrap_or_default();
        if let Some(t) = v["id"].as_u64().and_then(|n| waiting.remove(&n)) {
            at[t].opened(&v);
            if let Some(e) = refusal(&v) {
                *out.errors.entry(e.chars().take(200).collect()).or_default() += 1;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bots::stand_in::{engine, hang_up, loses, say, takes_away, two};

    fn plan(steady: u64) -> Plan {
        Plan { pids: vec![], pace: Duration::ZERO, warm: 0, steady: Duration::from_millis(steady), most: Duration::ZERO, seed: 1 }
    }

    #[test]
    fn a_table_is_taken_away_however_the_run_ends() {
        // Its two tables are over at once, won or lost, the connection is lost, also while one opens, or the time is up
        // while one does.
        let both = &["1", "2"][..];
        let ends: [(_, fn(&Value, &mut std::net::TcpStream) -> bool, _, _); 6] = [
            (2000, |_, _| false, 0, both),
            (2000, loses, 1, both),
            (2000, |r, out| r["op"] == "startMatch" && r["tableId"] == "2" && hang_up(out), 1, both),
            // That one cannot be named, which is an error of its own.
            (2000, |r, out| r["op"] == "createTable" && hang_up(out), 2, &both[..0]),
            (1000, |r, _| r["op"] == "createTable" && { std::thread::sleep(Duration::from_millis(2000)); false }, 0, &both[..1]),
            // The same, and it is refused then.
            (1000, |r, out| r["op"] == "createTable" && { std::thread::sleep(Duration::from_millis(2000)); say(out, json!({"id": r["id"], "ok": false, "error": "no more tables"})).is_ok() }, 1, &both[..0]),
        ];
        for (steady, odd, errors, tables) in ends {
            let (at, engine) = engine(2, odd);
            let r = run(&at, &[two(), two()], &plan(steady)).unwrap();
            assert_eq!(r.errors.len(), errors, "{:?}", r.errors);
            // Nothing is reckoned from a time that was never up.
            let cut = r.errors.contains_key("the server closed the connection");
            assert_eq!(r.cost().is_none(), cut, "{:?}", r.cost());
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
