//! What `crash` does, by the new protocol: kills engines with games on, and checks that whoever was
//! playing dials again and finds every game as it was.
use crate::caller::{Caller, Crowd};
use crate::crash::{address, behind_router, diaries, is_played, serve, Server, NAMES};
use crate::game::Seat;
use crate::ids;
use crate::live::FAILED;
use crate::proto::{self, reply, Pick};
use serde_json::json;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

type Res<T> = Result<T, String>;

/// What everyone at every table sees, in words, and the log.
type Seen = Vec<Vec<(Vec<String>, Vec<String>)>>;
fn look(c: &Crowd) -> Seen {
    let table = |t: usize| (0..c.tables[t].keys.len()).map(move |i| c.views.get(&Crowd::number(t, i)).map(|v| (v.told(), v.log.clone())).unwrap_or_default()).collect();
    (0..c.tables.len()).map(table).collect()
}
fn changed(before: &Seen, after: &Seen) -> Vec<String> {
    let mut out = vec![];
    for (t, (a, b)) in before.iter().zip(after).enumerate() {
        for (i, (a, b)) in a.iter().zip(b).enumerate() {
            if a.0 != b.0 {
                let d = a.0.iter().zip(&b.0).find(|x| x.0 != x.1);
                out.push(format!("game {t}, seat {i} is shown something else: {} things were {}; {:.700?}", b.0.len(), a.0.len(), d));
            }
            // It may have been sent less of the log this time, or more, but not much less.
            let n = a.1.len().min(150);
            if b.1.len() < n {
                out.push(format!("game {t}, seat {i}: the log had {} lines, and now {}", a.1.len(), b.1.len()));
            }
            let n = n.min(b.1.len());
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
    let mut server = Server::start(&address()?, &serve("east", &dir, threads), None)?;
    let mut old = server.dial()?;
    let mut c = Crowd::sit(&server.at, "", tables, seed)?;
    let mut faults = vec![];
    let connected = old.ask(json!({"op": "status"}))?["connections"].take();
    if connected != json!(2) {
        faults.push(format!("with one connection by each protocol it counts {connected}"));
    }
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
                server.dial()?.ask(json!({"op": "status"}))?;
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
            faults.extend(changed(&b, &look(&c)));
            for t in (0..tables.len()).filter(|t| c.tables[*t].over.is_none()) {
                if !(0..tables[t].len()).any(|i| c.views.get(&Crowd::number(t, i)).is_some_and(|v| v.ask.is_some())) {
                    faults.push(format!("kill {}: game {t} is on, and nobody at it has a question", k + 1));
                }
            }
        }
    }
    c.play_on(play)?;
    // How often somebody was told that a thread fell, and how often because it was made to here.
    let falls = |c: &Crowd| c.report.errors.get(FAILED).copied().unwrap_or(0);
    let mut tripped = 0;
    // Moves that the engine cannot survive. The game is to go on as if they had not been made.
    for (what, t) in [("thread", 0), ("server", tables.len() - 1)] {
        c.settle()?;
        let n = (0..tables[t].len()).map(|i| Crowd::number(t, i)).find(|n| c.views.get(n).is_some_and(|v| v.ask.is_some()));
        if c.tables[t].over.is_some() {
            // How it ended is looked at below.
            println!("not tried, since game {t} is over: a move that brings down the {what}");
            continue;
        }
        let Some(n) = n else {
            faults.push(format!("game {t} is not over, and nobody at it has a question"));
            continue;
        };
        // At this table, and at all the others.
        let errors = |c: &Crowd| (c.tables[t].errors, c.tables.iter().map(|x| x.errors).sum::<usize>() - c.tables[t].errors);
        let (before, was, fallen) = (look(&c), errors(&c), falls(&c));
        let (a, stream) = (c.views[&n].ask.clone().unwrap(), c.views[&n].stream);
        let late = proto::Answer { game: 1, q: a.q, stream, ..Default::default() };
        c.send(n, a, vec![Pick { text: format!("trip {what}"), ..Default::default() }])?;
        let mut starts = 0;
        if what == "server" {
            // It goes down with the move, then with the diary, and twice more to be sure where.
            let follow = proto::Follow { r#as: 1, game: c.tables[t].id.clone(), key: c.tables[t].keys[0].clone(), ..Default::default() };
            let down = Instant::now();
            starts = match server.outlive(|s| Caller::with(&s.at, "")?.ask(follow.clone())) {
                Ok(x) => x.1,
                Err(e) => {
                    faults.push(format!("a move that brings down the server: it is not back after {:.1?}, {e}", down.elapsed()));
                    return Ok(faults);
                }
            };
            c.again()?;
        }
        c.settle()?;
        let now = errors(&c);
        let (told, others) = (now.0 - was.0, now.1 - was.1);
        if what == "thread" {
            tripped += falls(&c) - fallen;
        }
        let d = changed(&before, &look(&c));
        println!("a move that brings down the {what}: {} seats of {} are shown something else{}", d.len(), c.views.len(), if starts > 0 { format!(", after {starts} starts") } else { String::new() });
        faults.extend(d);
        // Of a server that starts again they are told nothing.
        if told != (what == "thread") as usize {
            faults.push(format!("a move that brings down the {what}: its players were told of {told} falls"));
        }
        if others > 0 {
            faults.push(format!("a move that brings down the {what}: the players of other games were told of {others} falls"));
        }
        let before = c.tables[t].answers;
        // The question is the same, and everything in it may have another number.
        let mut w = Caller::with(&server.at, "")?;
        let (game, key) = (c.tables[t].id.clone(), c.tables[t].keys[Crowd::place(n).1].clone());
        w.ask(proto::Follow { r#as: 1, game, key, ..Default::default() })?;
        let said = w.ask(late).err().unwrap_or_default();
        if !said.contains("not open any more") {
            faults.push(format!("a move that brings down the {what}: an answer from before it is taken: {said:?}"));
        }
        // Before the next of these, as a server that starts again forgets what was wrong with this one.
        let start = Instant::now();
        c.play_on(play)?;
        while !c.has_gone_on(t, before) && c.tables[t].over.is_none() && start.elapsed() < Duration::from_secs(30) {
            c.play_on(Duration::from_millis(50))?;
        }
        if !c.has_gone_on(t, before) {
            faults.push(format!("a move that brings down the {what}: nobody goes on with game {t}, {:?}", c.tables[t].over));
        }
    }
    // What the players are told of the two moves above, and of nothing else.
    let others = c.report.errors.iter().map(|(e, n)| (e, n - if e == FAILED { tripped } else { 0 }));
    faults.extend(others.filter(|e| e.1 > 0).map(|(e, n)| format!("{n} times: {e}")));
    faults.extend(c.tables.iter().enumerate().filter_map(|(t, p)| Some(format!("game {t} was not played to its end: {}", p.over.as_deref().filter(|o| !is_played(o))?))));
    println!("{} games ended, {} answers, connected {} more times", c.report.finished, c.report.answers, c.report.redialled);

    // What was written down is the game that was played, also after all that.
    c.settle()?;
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    for d in diaries(&dir, "east").into_iter().take(2) {
        let out = Command::new(&me).arg("replay").arg(&d).output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            let all = String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned();
            let said = all.lines().find(|l| l.starts_with("after move")).or(all.lines().last()).unwrap_or("");
            faults.push(format!("{} cannot be played again: {said}", d.display()));
        }
    }

    // Somebody answers after the game has gone to sleep, and does not wait for what comes of it.
    let mut one = Crowd::sit(&server.at, "", &tables[..1], seed)?;
    one.settle()?;
    std::thread::sleep(Duration::from_millis(300));
    let n = *one.views.iter().find(|v| v.1.ask.is_some()).ok_or("nobody is asked anything in a new game")?.0;
    one.answer_and_go(n)?;
    one.settle()?;
    faults.extend(one.report.errors.keys().map(|e| format!("the last word of somebody who has gone: {e}")));
    Caller::with(&server.at, "")?.ask(proto::Stop { game: one.tables[0].id.clone(), ..Default::default() })?;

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
    let (mut engines, mut router, key) = behind_router(&dir, threads, WAIT)?;
    let mut faults: Vec<String> = vec![];
    let mut check = |ok: bool, what: String| {
        println!("{}  {what}", if ok { "ok  " } else { "FAIL" });
        if !ok {
            faults.push(what);
        }
    };
    check(Caller::with(&engines[0].at, "").is_err() && Caller::with(&router.at, "").is_err() && Caller::with(&router.at, "no").is_err(), "nobody gets in without the engines' key, by the router either".into());
    let mut c = Crowd::sit(&router.at, &key, tables, seed)?;
    c.play_on(play)?;
    let on = |c: &Crowd, n: &str| -> Vec<usize> { (0..c.tables.len()).filter(|t| ids::engine(&c.tables[*t].id) == Some(n) && c.tables[*t].over.is_none()).collect() };
    let spread: Vec<usize> = NAMES.iter().map(|n| on(&c, n).len()).collect();
    check(spread.iter().all(|n| *n > 0), format!("{} games are spread over the engines: {spread:?}", tables.len()));

    // Somebody who follows no game, and has something to ask of every engine.
    let mut host = Caller::with(&router.at, &key)?;
    let ask_of = |w: &mut Caller, n: &str| w.ask(proto::Stop { game: ids::new(n), ..Default::default() }).err().unwrap_or_default();
    let all: Vec<String> = NAMES.iter().map(|n| ask_of(&mut host, n)).collect();
    check(all.iter().all(|e| e.contains("no game")), format!("each engine says that it does not have a game: {all:?}"));

    let answers = |c: &Crowd, of: &[usize]| of.iter().map(|t| c.tables[*t].answers).collect::<Vec<_>>();
    // Plays until each of these games has gone on since it had so many answers, but not for ever: a game
    // takes about as long to come back as it took to play. Gives how many have, and how long that took.
    let go_on = |c: &mut Crowd, of: &[usize], before: &[usize]| -> Res<(usize, Duration)> {
        let start = Instant::now();
        loop {
            let went = of.iter().zip(before).filter(|(t, b)| c.has_gone_on(**t, **b)).count();
            if went == of.len() || start.elapsed() > Duration::from_secs(90) {
                return Ok((went, start.elapsed()));
            }
            c.play_on(Duration::from_millis(50))?;
        }
    };
    for (i, n) in NAMES.iter().enumerate() {
        let its = on(&c, n);
        let others: Vec<usize> = (0..c.tables.len()).filter(|t| c.tables[*t].over.is_none() && !its.contains(t)).collect();
        engines[i].kill();
        let (before, wholes) = (answers(&c, &others).iter().sum::<usize>(), c.report.wholes);
        // For a second, or until somebody has answered, who may have to wait for a computer first. The
        // router must not give the engine up by then.
        let (down, mut meanwhile) = (Instant::now(), 0);
        while down.elapsed() < Duration::from_secs(1) || meanwhile == 0 && down.elapsed() < Duration::from_secs(WAIT / 2) {
            c.play_on(Duration::from_millis(50))?;
            meanwhile = answers(&c, &others).iter().sum::<usize>() - before;
        }
        let again = c.report.wholes - wholes;
        let (kept, refused) = (status(&mut host).is_ok(), ask_of(&mut host, n));
        engines[i].again()?;
        let before = answers(&c, &its);
        let (on, back) = go_on(&mut c, &its, &before)?;
        c.play_on(play)?;
        check(meanwhile > 0 && on == its.len(), format!("{n} is killed: {meanwhile} answers in the other games meanwhile, {again} seats were shown a game in full, and {on} of its own {} go on {back:.1?} after it starts again", its.len()));
        let after = ask_of(&mut host, n);
        check(kept && refused.contains("cannot be reached") && after.contains("no game"), format!("whoever follows no game stays connected, and hears of it when they ask: {refused:?}, and then {after:?}"));
    }

    // One hangs, which looks like a machine that lost its power, and then goes on.
    let its = on(&c, "west");
    let mut other = Caller::with(&router.at, &key)?;
    let (stopped, start, dialled) = (engines[1].signal("-STOP"), Instant::now(), c.report.redialled);
    other.tell(proto::Stop { game: ids::new("west"), ..Default::default() })?;
    let (said, long) = (ask_of(&mut other, "east"), start.elapsed());
    check(said.contains("no game") && long < Duration::from_secs(2), format!("whoever waits for an engine that hangs is answered by another, after {long:.1?}: {said:?}"));
    while c.report.redialled == dialled && start.elapsed() < Duration::from_secs(14) {
        c.play_on(Duration::from_millis(100))?;
    }
    let noticed = start.elapsed();
    engines[1].signal("-CONT");
    let before = answers(&c, &its);
    let (on_again, _) = go_on(&mut c, &its, &before)?;
    c.play_on(play)?;
    check(stopped && noticed < Duration::from_secs(14) && on_again == its.len(), format!("west hangs, which is noticed after {noticed:.1?}, and {on_again} of its {} games go on when it does", its.len()));

    // At rest, so that what is shown can be compared.
    c.settle()?;
    let before = look(&c);
    let seats: Vec<u32> = on(&c, "east").into_iter().flat_map(|t| (0..c.tables[t].keys.len()).map(move |i| Crowd::number(t, i))).collect();
    let streams = |c: &Crowd| seats.iter().map(|n| c.views[n].stream).collect::<Vec<_>>();
    let (was, start) = (streams(&c), Instant::now());
    engines[0].kill();
    engines[0].again()?;
    c.again()?;
    // Its games are made again, which takes about as long as they took to play, and then each seat is
    // shown its game from the start.
    let shown = |c: &Crowd| streams(c).iter().zip(&was).filter(|(a, b)| a != b).count();
    while shown(&c) < seats.len() && start.elapsed() < Duration::from_secs(120) {
        c.play(Duration::from_millis(50), false)?;
    }
    c.settle()?;
    let (d, again) = (changed(&before, &look(&c)), shown(&c));
    check(d.is_empty() && again == seats.len(), format!("east is killed at rest, and everyone is shown what they were before, {again} of its {} seats from the start {}", seats.len(), d.first().map_or("", |d| d)));
    let wholes = c.report.wholes;
    router.kill();
    router.again()?;
    c.again()?;
    c.settle()?;
    let d = changed(&before, &look(&c));
    check(d.is_empty() && c.is_following() && c.report.wholes == wholes, format!("the router is killed, and everyone goes on where they were, {} of them from the start {}", c.report.wholes - wholes, d.first().map_or("", |d| d)));

    let (mut w, start) = (Caller::with(&router.at, &key)?, Instant::now());
    let (mut s, games) = (status(&mut w)?, c.tables.iter().filter(|t| t.over.is_none()).count());
    // One that has ended comes back too, and is counted until then.
    while s.games as usize != games && start.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(200));
        s = status(&mut w)?;
    }
    check(s.games as usize == games && s.memory_mb > 0 && !s.draining, format!("the router counts {} games of {games}, in {} MB", s.games, s.memory_mb));

    for (t, p) in c.tables.iter().enumerate() {
        if let Some(o) = &p.over {
            println!("game {t} is over, after {} answers: {o}", p.answers);
        }
    }
    check(c.tables.iter().all(|t| !t.gone), "no game has gone missing".into());

    // An engine that has games to lose. All of its games may have been won by now.
    let some = |c: &Crowd| NAMES.iter().position(|n| !on(c, n).is_empty());
    // Its files are lost.
    if let Some(i) = some(&c) {
        let its = on(&c, NAMES[i]);
        engines[i].kill();
        for f in diaries(&dir, NAMES[i]) {
            std::fs::remove_file(f).map_err(|e| e.to_string())?;
        }
        engines[i].again()?;
        c.play_on(Duration::from_secs(3))?;
        let gone = its.iter().filter(|t| c.tables[**t].over.is_some()).count();
        check(gone == its.len(), format!("{} comes back without its files, and {gone} of its {} games are said to be gone", NAMES[i], its.len()));
        let (rest, answers) = (NAMES.iter().map(|n| on(&c, n).len()).sum::<usize>(), c.report.answers);
        c.play_on(play)?;
        check(rest == 0 || c.report.answers > answers, format!("the other {rest} go on"));
    } else {
        println!("not tried, since every game is over: an engine that comes back without its files");
    }
    // And one goes for good. Its games are not said to be gone until it has been away for long.
    if let Some(i) = some(&c) {
        let its = on(&c, NAMES[i]);
        engines[i].kill();
        let down = Instant::now();
        c.play_on(Duration::from_secs(WAIT - 5))?;
        let soon = its.iter().filter(|t| c.tables[**t].over.is_some()).count();
        while its.iter().any(|t| c.tables[*t].over.is_none()) && down.elapsed() < Duration::from_secs(WAIT + 15) {
            c.play_on(Duration::from_millis(200))?;
        }
        let gone = its.iter().filter(|t| c.tables[**t].over.is_some()).count();
        check(soon == 0 && gone == its.len(), format!("{} does not come back: {soon} of its {} games are said to be gone at once, and {gone} after {:.0?}", NAMES[i], its.len(), down.elapsed()));
    } else {
        println!("not tried, since every game is over: an engine that does not come back");
    }
    let errors: Vec<_> = c.report.errors.iter().map(|(e, n)| format!("{n} times: {e}")).collect();
    check(errors.is_empty(), format!("nothing else went wrong {errors:?}"));
    Ok(faults)
}
