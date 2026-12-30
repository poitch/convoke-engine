//! Many tables played at once at a person's pace, against any server that speaks the bridge's
//! protocol, and what that costs the server: processor time, memory, and how long players wait.
use crate::bots::{clear_requests, own, table_requests, Bot};
use crate::game::Seat;
use crate::server::asks;
use crate::vm::value::Heap;
use crate::wire::{dial_in, refusal};
use serde_json::{json, Value};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap};
use std::io::{BufRead, BufReader, Write};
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

/// The first text given for a key, which in a message comes before its data.
fn head<'a>(line: &'a str, key: &str) -> &'a str {
    let at = line.find(key).map(|i| i + key.len());
    at.and_then(|i| line[i..].find('"').map(|n| &line[i..i + n])).unwrap_or("")
}

/// What an event is called, which is near its start.
fn method(line: &str) -> &str {
    // If a letter lies across the end of that, all of the line will do.
    head(line.get(..400).unwrap_or(line), "\"method\":\"")
}

#[derive(Default)]
struct Table {
    id: String,
    names: Vec<String>,
    /// What is still to be done to start it, one thing after another.
    steps: Vec<Value>,
    answers: u32,
    turn: i64,
    asked: Option<Instant>,
    over: bool,
    started: bool,
    measured: bool,
}

pub fn run(addr: &str, tables: &[Vec<Seat>], plan: &Plan) -> std::io::Result<Found> {
    let mut socket = dial_in(addr)?;
    let from = BufReader::with_capacity(1 << 20, socket.try_clone()?);
    let (tx, rx) = channel::<(Instant, String)>();
    // Lines are timed as they arrive, whatever the players are busy with. Only questions and what
    // moves a table on are looked into.
    std::thread::spawn(move || {
        for line in from.lines() {
            let Ok(line) = line else { break };
            let m = method(&line);
            let passing = matches!(m, "GAME_INIT" | "GAME_UPDATE" | "GAME_UPDATE_AND_INFORM" | "CHATMESSAGE" | "GAME_INFORM_PERSONAL" | "JOINED_TABLE");
            if tx.send((Instant::now(), if passing { format!("{:01$}", "", line.len() >> 10) } else { line })).is_err() {
                break;
            }
        }
    });
    let mut out = Found { tables: tables.len(), ..Default::default() };
    let mut rng = Heap::default();
    rng.seed(plan.seed);
    let mut sent = 0u64;
    let mut tell = move |mut v: Value| -> std::io::Result<u64> {
        sent += 1;
        v["id"] = json!(sent);
        socket.write_all(format!("{v}\n").as_bytes())?;
        Ok(sent)
    };
    let mut bots: HashMap<String, (Bot, String, String)> = HashMap::new();
    let mut waiting: HashMap<u64, usize> = HashMap::new();
    let mut due: BinaryHeap<Reverse<(Instant, u64, usize, String)>> = BinaryHeap::new();
    let (mut kept, mut count): (HashMap<u64, Value>, u64) = (HashMap::new(), 0);
    // The seats of a table are named after it.
    let ours = own("load") + "_";
    let mut at: Vec<Table> = (0..tables.len()).map(|t| Table { names: (0..tables[t].len()).map(|s| format!("{ours}{t}_{s}")).collect(), ..Default::default() }).collect();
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
            let (create, joins) = table_requests(&tables[opened], &at[opened].names, &format!("load {opened}"));
            let mut steps: Vec<Value> = at[opened].names.iter().map(|n| json!({"op": "login", "user": n})).collect();
            steps.push(create);
            steps.extend(joins);
            waiting.insert(tell(steps.remove(0))?, opened);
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
            tell(say)?;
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
            Err(_) => {
                *out.errors.entry("the server closed the connection".into()).or_default() += 1;
                break;
            }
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
            let r = &v["result"];
            let what = waiting.remove(&n);
            if let Some(e) = refusal(&v) {
                *out.errors.entry(e.chars().take(200).collect()).or_default() += 1;
                if let Some(t) = what {
                    at[t].over = true;
                }
                continue;
            }
            let Some(t) = what else { continue };
            if let Some(id) = r["tableId"].as_str() {
                at[t].id = id.into();
            }
            let mut next = if at[t].steps.is_empty() {
                if std::mem::replace(&mut at[t].started, true) {
                    continue;
                }
                json!({"op": "startMatch", "user": at[t].names[0]})
            } else {
                at[t].steps.remove(0)
            };
            next["tableId"] = json!(at[t].id);
            waiting.insert(tell(next)?, t);
            continue;
        }
        let (user, method) = (v["user"].as_str().unwrap_or("").to_string(), v["method"].as_str().unwrap_or("").to_string());
        let Some(t) = user.strip_prefix(&ours).and_then(|u| u.split('_').next()).and_then(|t| t.parse::<usize>().ok()) else { continue };
        match method.as_str() {
            "" => *out.errors.entry(format!("{} {}", v["event"].as_str().unwrap_or("?"), v["message"].as_str().unwrap_or("")).chars().take(120).collect()).or_default() += 1,
            "START_GAME" => {
                let id = |k: &str| v["data"][k].as_str().unwrap_or("").to_string();
                bots.insert(user, (Bot::default(), id("gameId"), id("playerId")));
            }
            "GAME_ERROR" => *out.errors.entry(v["data"].to_string().chars().take(160).collect()).or_default() += 1,
            "GAME_OVER" => {
                if !std::mem::replace(&mut at[t].over, true) {
                    out.ended += 1;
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
    // The server may be gone, which has been said.
    let mut last = Ok(0);
    for v in at.iter().filter(|t| !t.id.is_empty()).flat_map(|t| clear_requests(&t.id, &t.names)) {
        last = last.and_then(|_| tell(v));
    }
    let until = Instant::now() + Duration::from_secs(5);
    // It might not read what has been sent to it if this hung up with something unread.
    while let (Ok(n @ 1..), Ok((_, line))) = (&last, rx.recv_timeout(until.saturating_duration_since(Instant::now()))) {
        if serde_json::from_str::<Value>(&line).is_ok_and(|v| v["id"] == json!(n)) {
            break;
        }
    }
    let seen: Vec<&Table> = at.iter().filter(|t| t.measured).collect();
    out.live = seen.len();
    out.turn = seen.iter().map(|t| t.turn as f64).sum::<f64>() / seen.len().max(1) as f64;
    out.waits.sort_by(f64::total_cmp);
    out.warm.sort_by(f64::total_cmp);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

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
