//! What `crash` does, by the new protocol: kills engines with games on, and checks that whoever was
//! playing dials again and finds every game as it was.
use crate::caller::{Caller, Crowd};
use crate::crash::{address, diaries, Server};
use crate::game::Seat;
use crate::ids;
use crate::proto::{self, reply, Pick};
use std::path::PathBuf;
use std::time::{Duration, Instant};

type Res<T> = Result<T, String>;

/// What everyone at every table sees, in words, and the log.
type Seen = Vec<Vec<(Vec<String>, Vec<String>)>>;
fn look(c: &Crowd) -> Seen {
    let table = |t: usize| (0..c.tables[t].keys.len()).map(move |i| c.views.get(&Crowd::number(t, i)).map(|v| (v.told(), v.log.clone())).unwrap_or_default()).collect();
    (0..c.tables.len()).map(table).collect()
}
fn changed(before: &Seen, after: &Seen, but: impl Fn(usize) -> bool) -> Vec<String> {
    let mut out = vec![];
    for (t, (a, b)) in before.iter().zip(after).enumerate().filter(|x| !but(x.0)) {
        for (i, (a, b)) in a.iter().zip(b).enumerate() {
            if a.0 != b.0 {
                let d = a.0.iter().zip(&b.0).find(|x| x.0 != x.1);
                out.push(format!("game {t}, seat {i} is shown something else: {} things were {}; {:.700?}", b.0.len(), a.0.len(), d));
            }
            // It may have been sent less of the log this time, or more.
            let n = a.1.len().min(b.1.len()).min(150);
            if let Some(k) = (1..=n).find(|k| a.1[a.1.len() - k] != b.1[b.1.len() - k]) {
                out.push(format!("game {t}, seat {i}: the log is another, {k} lines from its end: it had {:?}, and now {:?}", a.1[a.1.len() - k], b.1[b.1.len() - k]));
            }
        }
    }
    out
}
fn status(c: &mut Caller) -> Res<proto::Status> {
    match c.ask(proto::GetStatus::default())? {
        Some(reply::What::Status(s)) => Ok(*s),
        r => Err(format!("no status but {r:?}")),
    }
}

/// Has every file in this directory be written to so much longer ago.
fn older(dir: &std::path::Path, by: Duration) -> std::io::Result<()> {
    for f in std::fs::read_dir(dir)?.flatten().filter(|f| f.path().is_file()) {
        let f = std::fs::OpenOptions::new().append(true).open(f.path())?;
        f.set_modified(f.metadata()?.modified()? - by)?;
    }
    Ok(())
}

/// Plays these tables on one engine, kills it `kills` times and once at rest, and then makes moves
/// that bring down a thread and all of it. Gives what went wrong.
pub fn run(tables: &[Vec<Seat>], seed: u64, kills: usize, play: Duration, dir: PathBuf, threads: u64) -> Res<Vec<String>> {
    let args = ["serve", "--name", "east", "--sleep", "1", "--threads", &threads.to_string(), "--diary", &dir.display().to_string()].map(String::from);
    let mut server = Server::start(&address()?, &args, None)?;
    server.dial()?;
    let mut c = Crowd::sit(&server.at, "", tables, seed)?;
    let mut faults = vec![];
    for k in 0..=kills {
        // Not at a round moment.
        let more = c.rng.random() >> 8 & 0xFF;
        c.play_on(play + Duration::from_millis(more as u64))?;
        let rest = k == kills;
        let before = if rest { c.settle()?; Some(look(&c)) } else { None };
        let (on, wholes) = (c.tables.iter().filter(|t| t.over.is_none()).count(), c.report.wholes);
        server.kill();
        let mut down = Instant::now();
        if rest {
            // Nobody starts it for two days, and then it is stopped twice before the games are back.
            older(&dir.join("engine-east"), Duration::from_secs(48 * 3600)).map_err(|e| e.to_string())?;
            for _ in 0..2 {
                server.again()?;
                // It answers once it has found them.
                server.dial()?.ask(serde_json::json!({"op": "status"}))?;
                server.kill();
            }
            down = Instant::now();
        }
        server.again()?;
        c.again()?;
        let seats: u64 = c.tables.iter().filter(|t| t.over.is_none()).map(|t| t.keys.len() as u64).sum();
        while c.report.wholes < wholes + seats && down.elapsed() < Duration::from_secs(40) {
            c.play(Duration::from_millis(20), false)?;
        }
        println!("kill {}{}: {on} of {} games on, {} answers so far; every game is back after {:.1?}", k + 1, if rest { ", at rest" } else { "" }, c.tables.len(), c.report.answers, down.elapsed());
        if c.report.wholes < wholes + seats {
            faults.push(format!("kill {}: {} of {seats} seats are shown their game again", k + 1, c.report.wholes - wholes));
        }
        if let Some(b) = before {
            c.settle()?;
            faults.extend(changed(&b, &look(&c), |_| false));
            for t in (0..tables.len()).filter(|t| c.tables[*t].over.is_none()) {
                if !(0..tables[t].len()).any(|i| c.views.get(&Crowd::number(t, i)).is_some_and(|v| v.ask.is_some())) {
                    faults.push(format!("kill {}: game {t} is on, and nobody at it has a question", k + 1));
                }
            }
        }
    }
    c.play_on(play)?;
    // Moves that the engine cannot survive. The game is to go on as if they had not been made.
    for (what, t) in [("thread", 0), ("server", tables.len() - 1)] {
        c.settle()?;
        let n = (0..tables[t].len()).map(|i| Crowd::number(t, i)).find(|n| c.views.get(n).is_some_and(|v| v.ask.is_some()));
        if c.tables[t].over.is_some() {
            println!("not tried, since game {t} is over: a move that brings down the {what}");
            continue;
        }
        let Some(n) = n else {
            faults.push(format!("game {t} is not over, and nobody at it has a question"));
            continue;
        };
        let (before, errors) = (look(&c), c.tables[t].errors);
        let a = c.views[&n].ask.clone().unwrap();
        c.send(n, a, vec![Pick { text: format!("trip {what}"), ..Default::default() }])?;
        let mut starts = 0;
        if what == "server" {
            let until = Instant::now() + Duration::from_secs(60);
            // It goes down with the move, then with the diary, and twice more to be sure where.
            loop {
                let up = Caller::with(&server.at, "").and_then(|mut w| {
                    w.ask(proto::Follow { r#as: 1, game: c.tables[t].id.clone(), key: c.tables[t].keys[0].clone(), ..Default::default() })
                });
                if up.is_ok() && starts > 0 {
                    break;
                }
                if Instant::now() > until || starts > 5 {
                    return Err(format!("it does not stay up after {starts} starts"));
                }
                if server.child.try_wait().is_ok_and(|x| x.is_some()) {
                    server.again()?;
                    starts += 1;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            c.again()?;
        }
        c.settle()?;
        let told = what == "server" || c.tables[t].errors > errors;
        let d = changed(&before, &look(&c), |_| false);
        println!("a move that brings down the {what}: {} seats of {} are shown something else{}", d.len(), c.views.len(), if starts > 0 { format!(", after {starts} starts") } else { String::new() });
        faults.extend(d);
        if !told {
            faults.push(format!("a move that brings down the {what}: nobody was told"));
        }
    }
    let before = c.report.answers;
    c.play_on(play)?;
    if c.report.answers == before && !c.is_over() {
        faults.push("nobody can go on".into());
    }
    faults.extend(c.report.errors.iter().filter(|e| !e.0.contains("could not carry that out")).map(|(e, n)| format!("{n} times: {e}")));
    println!("{} games ended, {} answers, connected {} more times", c.report.finished, c.report.answers, c.report.redialled);

    // Nobody gets in without a key, and nothing is left once the games are stopped.
    let mut w = Caller::with(&server.at, "")?;
    let id = c.tables[0].id.clone();
    for (what, key, game) in [("a wrong key", "nonsense".to_string(), id.clone()), ("another game's key", c.tables[1 % c.tables.len()].keys[0].clone(), id), ("a game of another engine", String::new(), ids::new("west"))] {
        if tables.len() > 1 && w.ask(proto::Follow { r#as: 9, game, key, ..Default::default() }).is_ok() {
            faults.push(format!("{what} is let in"));
        }
    }
    for t in &c.tables {
        w.ask(proto::Stop { game: t.id.clone(), ..Default::default() })?;
    }
    // Whoever is in the middle of a long move is told after it.
    let stopped = Instant::now();
    c.play(Duration::from_secs(10), false)?;
    println!("everybody has heard that the games were stopped after {:.1?}", stopped.elapsed());
    let (s, left) = (status(&mut w)?, diaries(&dir, "east").len());
    if s.games != 0 || left > 0 || !c.is_over() {
        faults.push(format!("with every game stopped there are {} games and {left} diaries, and {} tables were told", s.games, c.tables.iter().filter(|t| t.over.is_some()).count()));
    }
    if dir.join("engine-east/lost").exists() {
        faults.push(format!("a diary was given up, in {}", dir.join("engine-east/lost").display()));
    }
    Ok(faults)
}

/// Three engines behind a router. Those who play know only the router's address, and that when their
/// connection is gone they have to dial again.
pub fn routed(tables: &[Vec<Seat>], seed: u64, play: Duration, dir: PathBuf, threads: u64) -> Res<Vec<String>> {
    /// How long the router waits for an engine. More than any of them is away for here, but the last.
    const WAIT: u64 = 20;
    let names = ["east", "west", "attic_2"];
    let key = format!("{:x}{:x}", ids::random(), ids::random());
    let mut engines = vec![];
    for n in names {
        let args = ["serve", "--name", n, "--sleep", "1", "--threads", &threads.to_string(), "--diary", &dir.display().to_string()].map(String::from);
        engines.push(Server::start(&address()?, &args, Some(&key))?);
    }
    let mut args = vec!["route".to_string()];
    args.extend(engines.iter().map(|e| e.at.clone()));
    args.extend(["--wait".into(), WAIT.to_string()]);
    let mut router = Server::start(&address()?, &args, Some(&key))?;
    let mut faults: Vec<String> = vec![];
    let mut check = |ok: bool, what: String| {
        println!("{}  {what}", if ok { "ok  " } else { "FAIL" });
        if !ok {
            faults.push(what);
        }
    };
    for e in &mut engines {
        e.dial()?;
    }
    router.dial()?;
    check(Caller::with(&engines[0].at, "").is_err() && Caller::with(&router.at, "").is_err() && Caller::with(&router.at, "no").is_err(), "nobody gets in without the engines' key, by the router either".into());
    // The router has to have heard of all of them, or it gives the games to those it has.
    let (mut wire, start) = (router.dial()?, Instant::now());
    while wire.ask(serde_json::json!({"op": "status"}))?["up"] != serde_json::json!(names.len()) && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut c = Crowd::sit(&router.at, &key, tables, seed)?;
    c.play_on(play)?;
    let on = |c: &Crowd, n: &str| -> Vec<usize> { (0..c.tables.len()).filter(|t| ids::engine(&c.tables[*t].id) == Some(n) && c.tables[*t].over.is_none()).collect() };
    let spread: Vec<usize> = names.iter().map(|n| on(&c, n).len()).collect();
    check(spread.iter().all(|n| *n > 0), format!("{} games are spread over the engines: {spread:?}", tables.len()));

    let count = |c: &Crowd, of: &[usize]| of.iter().map(|t| c.tables[*t].answers).sum::<usize>();
    for (i, n) in names.iter().enumerate() {
        let its = on(&c, n);
        let others: Vec<usize> = (0..c.tables.len()).filter(|t| c.tables[*t].over.is_none() && !its.contains(t)).collect();
        engines[i].kill();
        let (before, wholes) = (count(&c, &others), c.report.wholes);
        c.play_on(Duration::from_millis(1000))?;
        let (meanwhile, again) = (count(&c, &others) - before, c.report.wholes - wholes);
        engines[i].again()?;
        let (up, before) = (Instant::now(), count(&c, &its));
        while count(&c, &its) == before && up.elapsed() < Duration::from_secs(30) && !its.is_empty() {
            c.play_on(Duration::from_millis(50))?;
        }
        let back = up.elapsed();
        c.play_on(play)?;
        check(meanwhile > 0 && (its.is_empty() || count(&c, &its) > before), format!("{n} is killed: {meanwhile} answers in the other games meanwhile, {again} seats were shown a game in full, and its own {} go on {back:.1?} after it starts again", its.len()));
    }

    // One hangs, which looks like a machine that lost its power, and then goes on.
    let its = on(&c, "west");
    let (stopped, start, dialled) = (engines[1].signal("-STOP"), Instant::now(), c.report.redialled);
    while c.report.redialled == dialled && start.elapsed() < Duration::from_secs(14) {
        c.play_on(Duration::from_millis(100))?;
    }
    let noticed = start.elapsed();
    engines[1].signal("-CONT");
    let before = count(&c, &its);
    c.play_on(play + Duration::from_secs(3))?;
    check(stopped && noticed < Duration::from_secs(14) && (its.is_empty() || count(&c, &its) > before), format!("west hangs, which is noticed after {noticed:.1?}, and its {} games go on when it does", its.len()));

    // At rest, so that what is shown can be compared.
    c.settle()?;
    let before = look(&c);
    engines[0].kill();
    engines[0].again()?;
    c.again()?;
    c.settle()?;
    let d = changed(&before, &look(&c), |_| false);
    check(d.is_empty(), format!("east is killed at rest, and everyone is shown what they were before {}", d.first().map_or("", |d| d)));
    let wholes = c.report.wholes;
    router.kill();
    router.again()?;
    c.again()?;
    c.settle()?;
    let d = changed(&before, &look(&c), |_| false);
    check(d.is_empty() && c.report.wholes == wholes, format!("the router is killed, and everyone goes on where they were, {} of them from the start {}", c.report.wholes - wholes, d.first().map_or("", |d| d)));

    let mut w = Caller::with(&router.at, &key)?;
    let (s, games) = (status(&mut w)?, c.tables.iter().filter(|t| t.over.is_none()).count());
    check(s.games as usize == games && s.memory_mb > 0 && !s.draining, format!("the router counts {} games of {games}, in {} MB", s.games, s.memory_mb));

    for (t, p) in c.tables.iter().enumerate() {
        if let Some(o) = &p.over {
            println!("game {t} is over, after {} answers: {o}", p.answers);
        }
    }

    // Its files are lost.
    let its = on(&c, "east");
    engines[0].kill();
    for f in diaries(&dir, "east") {
        std::fs::remove_file(f).map_err(|e| e.to_string())?;
    }
    engines[0].again()?;
    c.play_on(Duration::from_secs(3))?;
    let gone = its.iter().filter(|t| c.tables[**t].over.is_some()).count();
    check(!its.is_empty() && gone == its.len(), format!("east comes back without its files, and {gone} of its {} games are said to be gone", its.len()));
    let (rest, answers) = (on(&c, "attic_2").len() + on(&c, "west").len(), c.report.answers);
    c.play_on(play)?;
    check(rest == 0 || c.report.answers > answers, format!("the other {rest} go on"));

    // And one goes for good. Its games are not said to be gone until it has been away for long.
    let its = on(&c, "west");
    engines[1].kill();
    let down = Instant::now();
    c.play_on(Duration::from_secs(WAIT - 5))?;
    let soon = its.iter().filter(|t| c.tables[**t].over.is_some()).count();
    while its.iter().any(|t| c.tables[*t].over.is_none()) && down.elapsed() < Duration::from_secs(WAIT + 15) {
        c.play_on(Duration::from_millis(200))?;
    }
    let gone = its.iter().filter(|t| c.tables[**t].over.is_some()).count();
    check(!its.is_empty() && soon == 0 && gone == its.len(), format!("west does not come back: {soon} of its {} games are said to be gone at once, and {gone} after {:.0?}", its.len(), down.elapsed()));
    let errors: Vec<_> = c.report.errors.iter().map(|(e, n)| format!("{n} times: {e}")).collect();
    check(errors.is_empty(), format!("nothing else went wrong {errors:?}"));
    Ok(faults)
}
