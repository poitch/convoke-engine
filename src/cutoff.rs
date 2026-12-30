//! What `crash` does, by the new protocol: kills engines with games on, and checks that whoever was
//! playing dials again and finds every game as it was.
use crate::caller::Crowd;
use crate::client::Caller;
use crate::crash::{address, behind_router, diaries, none_on, replay, returns, serve, Behind, Faults, Plays, Server, MOST_LATE, NAMES};
use crate::game::Seat;
use crate::ids;
use crate::live::FAILED;
use crate::proto::{self, reply, Code, Pick};
use serde_json::json;
use std::path::Path;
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
/// The seats at these tables.
fn seats(c: &Crowd, of: impl IntoIterator<Item = usize>) -> Vec<u32> {
    of.into_iter().flat_map(|t| (0..c.tables[t].keys.len()).map(move |i| Crowd::number(t, i))).collect()
}
/// In which run of updates each of these seats is. Whoever is shown their game from the start is in a new one.
fn streams(c: &Crowd, seats: &[u32]) -> Vec<u32> {
    seats.iter().map(|n| c.views.get(n).map_or(0, |v| v.stream)).collect()
}
/// Listens until each of these seats is in another run of updates than it was, or its game has ended, but no
/// longer than games may take to come back. Gives how many are.
fn shown_again(c: &mut Crowd, seats: &[u32], was: &[u32]) -> Res<usize> {
    let until = Instant::now() + returns();
    loop {
        let now = streams(c, seats);
        let left: Vec<u32> = (0..seats.len()).filter(|i| now[*i] == was[*i]).map(|i| seats[i]).collect();
        if left.iter().all(|n| c.tables[Crowd::place(*n).0].over.is_some()) || Instant::now() > until {
            return Ok(seats.len() - left.len());
        }
        c.play(Duration::from_millis(20), false)?;
    }
}
/// What the players have heard that went wrong, and which games were not played to their end.
fn heard(c: &Crowd) -> Vec<String> {
    let errors = c.report.errors.iter().filter(|e| *e.1 > 0).map(|(e, n)| format!("{n} times: {e}"));
    errors.chain(c.tables.iter().enumerate().filter_map(|(t, p)| Some(format!("game {t} was not played to its end: {}", p.lost()?)))).collect()
}

/// Has every file in this directory be written to so much longer ago.
fn older(dir: &std::path::Path, by: Duration) -> std::io::Result<()> {
    for f in std::fs::read_dir(dir)?.flatten().filter(|f| f.path().is_file()) {
        let f = std::fs::OpenOptions::new().append(true).open(f.path())?;
        f.set_modified(f.metadata()?.modified()? - by)?;
    }
    Ok(())
}

/// Kills the engine under these tables, `kills` times and once at rest, and then makes moves that bring
/// down a thread and all of it. Gives the tables where those were made, or an error if it cannot go on.
fn bring_down(faults: &mut Faults, server: &mut Server, c: &mut Crowd, tables: &[Vec<Seat>], kills: usize, play: Duration, dir: &Path) -> Res<Vec<usize>> {
    for k in 0..=kills {
        // Not at a round moment.
        let more = c.rng.random() >> 8 & 0xFF;
        c.play_on(play + Duration::from_millis(more as u64))?;
        let rest = k == kills;
        let before = if rest { c.settle()?; Some(look(c)) } else { None };
        let on: Vec<usize> = (0..tables.len()).filter(|t| c.tables[*t].over.is_none()).collect();
        let its = seats(c, on.iter().copied());
        let was = streams(c, &its);
        if (k == 0 || rest) && on.is_empty() {
            faults.push(none_on(&format!("kill {}", k + 1)));
        }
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
        let shown = shown_again(c, &its, &was)?;
        println!("kill {}{}: {} of {} games on, {} answers so far; {shown} of {} seats are shown their game again after {:.1?}", k + 1, if rest { ", at rest" } else { "" }, on.len(), c.tables.len(), c.report.answers, its.len(), down.elapsed());
        if shown < its.len() {
            faults.push(format!("kill {}: {shown} of {} seats are shown their game again", k + 1, its.len()));
        }
        if let Some(b) = before {
            c.settle()?;
            faults.extend(changed(&b, &look(c)));
            for t in (0..tables.len()).filter(|t| c.tables[*t].over.is_none()) {
                if !(0..tables[t].len()).any(|i| c.views.get(&Crowd::number(t, i)).is_some_and(|v| v.ask.is_some())) {
                    faults.push(format!("kill {}: game {t} is on, and nobody at it has a question", k + 1));
                }
            }
        }
    }
    c.play_on(play)?;
    let mut hit = vec![];
    // Moves that the engine cannot survive. The game is to go on as if they had not been made.
    for what in ["thread", "server"] {
        c.settle()?;
        // The first that is on, and then the last.
        let on: Vec<usize> = (0..tables.len()).filter(|t| c.tables[*t].over.is_none()).collect();
        let Some(&t) = (if what == "thread" { on.first() } else { on.last() }) else {
            faults.push(none_on(&format!("a move that brings down the {what}")));
            continue;
        };
        let Some(n) = (0..tables[t].len()).map(|i| Crowd::number(t, i)).find(|n| c.views.get(n).is_some_and(|v| v.ask.is_some())) else {
            faults.push(format!("game {t} is not over, and nobody at it has a question"));
            continue;
        };
        // At this table, and at all the others.
        let errors = |c: &Crowd| (c.tables[t].errors, c.tables.iter().map(|x| x.errors).sum::<usize>() - c.tables[t].errors);
        let (before, was) = (look(c), errors(c));
        let its = seats(c, on.into_iter().filter(|x| what == "server" || *x == t));
        let runs = streams(c, &its);
        let fallen = c.report.errors.get(FAILED).copied().unwrap_or(0);
        if !hit.contains(&t) {
            hit.push(t);
        }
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
                Err(e) => return Err(format!("a move that brings down the server: it is not back after {:.1?}, {e}", down.elapsed())),
            };
            c.again()?;
        }
        let shown = shown_again(c, &its, &runs)?;
        if shown < its.len() {
            faults.push(format!("a move that brings down the {what}: {shown} of {} seats are shown their game again", its.len()));
        }
        c.settle()?;
        let now = errors(c);
        let (told, others) = (now.0 - was.0, now.1 - was.1);
        if what == "thread" {
            // They were told that it fell, which was asked for.
            c.report.errors.insert(FAILED.into(), fallen);
        }
        let d = changed(&before, &look(c));
        println!("a move that brings down the {what}: {shown} of {} seats are shown their game again, with {} differences{}", its.len(), d.len(), if starts > 0 { format!(", after {starts} starts") } else { String::new() });
        faults.extend(d);
        // Of a server that starts again they are told nothing.
        if told != (what == "thread") as usize {
            faults.push(format!("a move that brings down the {what}: its players were told of {told} falls"));
        }
        if others > 0 {
            faults.push(format!("a move that brings down the {what}: the players of other games were told of {others} falls"));
        }
        let before = c.answered(&[t]);
        // The question is the same, and everything in it may have another number.
        let mut w = Caller::with(&server.at, "")?;
        let (game, key) = (c.tables[t].id.clone(), c.tables[t].keys[Crowd::place(n).1].clone());
        w.ask(proto::Follow { r#as: 1, game, key, ..Default::default() })?;
        let said = w.code(late)?;
        if said != Code::CODE_TOO_LATE {
            faults.push(format!("a move that brings down the {what}: an answer from before it is not refused as too late but with {said:?}"));
        }
        // Before the next of these, as a server that starts again forgets what was wrong with this one.
        c.play_on(play)?;
        if c.go_on(&[t], &before, returns())?.0 == 0 {
            faults.push(format!("a move that brings down the {what}: nobody goes on with game {t}, {:?}", c.tables[t].over));
        }
    }
    // What was just answered may end a game.
    c.settle()?;
    Ok(hit)
}
/// Somebody answers after their game has gone to sleep, and does not wait for what comes of it.
fn last_word(c: &mut Crowd) -> Res<()> {
    c.settle()?;
    std::thread::sleep(Duration::from_millis(300));
    let n = *c.views.iter().find(|v| v.1.ask.is_some()).ok_or("nobody is asked anything in a new game")?.0;
    c.answer_and_go(n)?;
    c.settle()?;
    if c.report.answers == 1 { Ok(()) } else { Err("it was not taken".into()) }
}
/// Plays these tables on one engine that is brought down again and again, and then stops them. Gives an
/// error if it cannot go on.
pub fn run(faults: &mut Faults, tables: &[Vec<Seat>], seed: u64, kills: usize, play: Duration, dir: &Path, threads: u64) -> Res<()> {
    let mut server = Server::start(&address()?, &serve("east", dir, threads), None, false)?;
    let mut old = server.dial()?;
    let mut c = Crowd::sit(&server.at, "", tables, seed)?;
    let connected = old.ask(json!({"op": "status"}))?["connections"].take();
    if connected != json!(2) {
        faults.push(format!("with one connection by each protocol it counts {connected}"));
    }
    let done = bring_down(faults, &mut server, &mut c, tables, kills, play, dir);
    // Also if that could not go on, as this may be why.
    faults.extend(heard(&c));
    println!("{} games ended, {} answers, connected {} more times", c.report.finished, c.report.answers, c.report.redialled);

    // What was written down is the game that was played, also after such a move.
    for t in done? {
        let d = dir.join(format!("engine-east/{}.jsonl", c.tables[t].id));
        // A server that goes down while it makes a game again that has ended goes on without that.
        if c.tables[t].over.is_some() && !d.exists() {
            println!("game {t} is over, and its diary is gone");
            continue;
        }
        match replay(&d) {
            Ok(()) => println!("game {t} is played again from its diary"),
            Err(why) => faults.push(format!("{} cannot be played again: {why}", d.display())),
        }
    }

    let mut one = Crowd::sit(&server.at, "", &tables[..1], seed)?;
    let said = last_word(&mut one);
    faults.extend(heard(&one).into_iter().chain(said.err()).map(|e| format!("the last word of somebody who has gone: {e}")));

    // Nobody gets into that game without its key.
    let mut w = Caller::with(&server.at, "")?;
    let id = &one.tables[0].id;
    for (what, key, game, code) in [
        ("a wrong key", "nonsense", id.clone(), Code::CODE_NOT_ALLOWED),
        ("another game's key", &c.tables[0].keys[0], id.clone(), Code::CODE_NOT_ALLOWED),
        ("a game of another engine", "", ids::new("west"), Code::CODE_NO_GAME),
    ] {
        let r = w.reply(proto::Follow { r#as: 9, game, key: key.into(), ..Default::default() }, Duration::from_secs(20))?;
        if r.error.code != code {
            faults.push(format!("{what} is not refused with {code:?}: {:?}", r.error));
        }
    }
    w.ask(proto::Stop { game: id.clone(), ..Default::default() })?;

    // Nothing is left once the games are stopped.
    let on: Vec<usize> = (0..c.tables.len()).filter(|t| c.tables[*t].over.is_none()).collect();
    for t in &c.tables {
        let r = w.reply(proto::Stop { game: t.id.clone(), ..Default::default() }, Duration::from_secs(60))?;
        // A server that has started again is without those that had ended.
        if r.error.is_set() && !(t.over.is_some() && r.error.code == Code::CODE_NO_GAME) {
            faults.push(format!("a game cannot be stopped: {}", r.error.text));
        }
    }
    // Whoever is in the middle of a long move is told after it.
    let stopped = Instant::now();
    c.play(Duration::from_secs(10), false)?;
    let heard = on.iter().filter(|t| c.tables[**t].over.is_some()).count();
    println!("{heard} of {} tables have heard that their game was stopped after {:.1?}", on.len(), stopped.elapsed());
    let (s, left) = (status(&mut w)?, diaries(dir, "east").len());
    if s.games != 0 || left > 0 || !c.is_over() {
        faults.push(format!("with every game stopped there are {} games and {left} diaries, and {heard} of {} tables were told", s.games, on.len()));
    }
    if dir.join("engine-east/lost").exists() {
        faults.push(format!("a diary was given up, in {}", dir.join("engine-east/lost").display()));
    }
    Ok(())
}

/// How long the router waits for an engine. More than any of them is away for here, but the last.
const WAIT: u64 = 20;
/// Three engines behind a router. Those who play know only the router's address, and that when their
/// connection is gone they have to dial again.
pub fn routed(faults: &mut Faults, tables: &[Vec<Seat>], seed: u64, play: Duration, dir: &Path, threads: u64) -> Res<()> {
    let mut behind = behind_router(dir, threads, WAIT)?;
    let (engines, router, key) = &behind;
    let codes = [(&engines[0], ""), (router, ""), (router, "no")].map(|(s, key)| Caller::turned_away(&s.at, key));
    faults.check(codes.iter().all(|c| *c == Ok(Code::CODE_NOT_ALLOWED)), format!("nobody gets in without the engines' key, by the router either: {codes:?}"));
    let (mut c, mut meant) = (Crowd::sit(&router.at, key, tables, seed)?, vec![]);
    let done = take_down(faults, &mut behind, &mut c, &mut meant, tables, play, dir);
    // Also if that could not go on, as this may be why.
    let lost: Vec<_> = (0..c.tables.len()).filter(|t| !meant.contains(t)).filter_map(|t| Some(format!("game {t}: {}", c.tables[t].lost()?))).collect();
    faults.check(lost.is_empty(), format!("no other game was lost {lost:?}"));
    let errors: Vec<_> = c.report.errors.iter().map(|(e, n)| format!("{n} times: {e}")).collect();
    faults.check(errors.is_empty(), format!("nothing else went wrong {errors:?}"));
    done
}
/// Takes down each part of that in turn, and notes the games that are meant to be lost. Gives an error if it
/// cannot go on.
fn take_down(faults: &mut Faults, (engines, router, key): &mut Behind, c: &mut Crowd, meant: &mut Vec<usize>, tables: &[Vec<Seat>], play: Duration, dir: &Path) -> Res<()> {
    let mut check = |ok, what| faults.check(ok, what);
    // Nobody is hung up on before an engine goes down.
    c.play_on(play)?;
    c.may_be_cut = true;
    // Also those that are over by now.
    let spread: Vec<usize> = NAMES.iter().map(|n| c.tables.iter().filter(|t| ids::engine(&t.id) == Some(n)).count()).collect();
    check(spread.iter().all(|n| *n > 0), format!("{} games are spread over the engines: {spread:?}", tables.len()));

    // The games of an engine that are on, and those elsewhere.
    let on = |c: &Crowd, i: usize| -> (Vec<usize>, Vec<usize>) { (0..c.tables.len()).filter(|t| c.tables[*t].over.is_none()).partition(|t| ids::engine(&c.tables[*t].id) == Some(NAMES[i])) };
    // All may be over by now, and then new ones begin until there is one of each.
    let mut late = 0;
    let mut some = |c: &mut Crowd, engines: &[Server], i: usize| -> Res<(Vec<usize>, Vec<usize>)> {
        loop {
            let (its, others) = on(c, i);
            let at = if its.is_empty() {
                i
            } else if others.is_empty() {
                (i + 1) % NAMES.len()
            } else {
                return Ok((its, others));
            };
            if late == MOST_LATE {
                return Err(format!("{} has no game on, though {late} more have begun", NAMES[at]));
            }
            late += 1;
            // The router would choose where.
            c.one_more(&mut Caller::with(&engines[at].at, &key)?, &tables[0])?;
        }
    };

    // Somebody who follows no game, and has something to ask of every engine.
    let mut host = Caller::with(&router.at, &key)?;
    let ask_of = |w: &mut Caller, n: &str| w.code(proto::Stop { game: ids::new(n), ..Default::default() });
    let none = Ok(Code::CODE_NO_GAME);
    let all: Vec<_> = NAMES.iter().map(|n| ask_of(&mut host, n)).collect();
    check(all.iter().all(|c| *c == none), format!("each engine says that it does not have a game: {all:?}"));

    for (i, n) in NAMES.iter().enumerate() {
        let (its, others) = some(c, &engines, i)?;
        engines[i].kill();
        let wholes = c.report.wholes;
        // The router must not give the engine up by then.
        let meanwhile = c.play_meanwhile(&others, Duration::from_secs(WAIT / 2))?;
        let again = c.report.wholes - wholes;
        let (kept, refused) = (status(&mut host).is_ok(), ask_of(&mut host, n));
        engines[i].again()?;
        let before = c.answered(&its);
        let (on, back) = c.go_on(&its, &before, returns())?;
        c.play_on(play)?;
        check(meanwhile > 0 && on == its.len(), format!("{n} is killed: {meanwhile} of the other {} games go on meanwhile, {again} seats were shown a game in full, and {on} of its own {} go on {back:.1?} after it starts again", others.len(), its.len()));
        let after = ask_of(&mut host, n);
        check(kept && refused == Ok(Code::CODE_AWAY) && after == none, format!("whoever follows no game stays connected, and hears of it when they ask: {refused:?}, and then {after:?}"));
    }

    // One hangs, which looks like a machine that lost its power, and then goes on.
    let its = some(c, &engines, 1)?.0;
    let mut other = Caller::with(&router.at, &key)?;
    let (stopped, start, dialled) = (engines[1].signal("-STOP"), Instant::now(), c.report.redialled);
    other.tell(proto::Stop { game: ids::new("west"), ..Default::default() })?;
    let (said, long) = (ask_of(&mut other, "east"), start.elapsed());
    check(said == none && long < Duration::from_secs(2), format!("whoever waits for an engine that hangs is answered by another, after {long:.1?}: {said:?}"));
    while c.report.redialled == dialled && start.elapsed() < Duration::from_secs(14) {
        c.play_on(Duration::from_millis(100))?;
    }
    let noticed = start.elapsed();
    engines[1].signal("-CONT");
    let before = c.answered(&its);
    let (on_again, _) = c.go_on(&its, &before, returns())?;
    c.play_on(play)?;
    check(stopped && noticed < Duration::from_secs(14) && on_again == its.len(), format!("west hangs, which is noticed after {noticed:.1?}, and {on_again} of its {} games go on when it does", its.len()));

    // The same at rest, so that what is shown can be compared. What was just answered may end one.
    let mut at_rest = |c: &mut Crowd, engines: &[Server], i: usize| loop {
        some(c, engines, i)?;
        c.settle()?;
        let (its, others) = on(c, i);
        if !its.is_empty() && !others.is_empty() {
            return Res::Ok((its, others));
        }
    };
    let easts = at_rest(c, &engines, 0)?.0;
    let before = look(c);
    let its = seats(c, easts);
    let was = streams(c, &its);
    engines[0].kill();
    engines[0].again()?;
    c.again()?;
    // Its games are made again, which takes about as long as they took to play, and then each seat is
    // shown its game from the start.
    let again = shown_again(c, &its, &was)?;
    c.settle()?;
    let d = changed(&before, &look(c));
    check(d.is_empty() && again == its.len(), format!("east is killed at rest, and everyone is shown what they were before, {again} of its {} seats from the start {}", its.len(), d.first().map_or("", |d| d)));
    let wholes = c.report.wholes;
    router.kill();
    router.again()?;
    c.again()?;
    c.settle()?;
    let d = changed(&before, &look(c));
    check(d.is_empty() && c.is_following() && c.report.wholes == wholes, format!("the router is killed, and everyone goes on where they were, {} of them from the start {}", c.report.wholes - wholes, d.first().map_or("", |d| d)));

    let (mut w, start) = (Caller::with(&router.at, &key)?, Instant::now());
    let (mut s, games) = (status(&mut w)?, c.tables.iter().filter(|t| t.over.is_none()).count());
    // It asks each engine now and then.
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

    // Plays until each of these games has ended, or for so long at most. Gives how many are said to be gone.
    let gone = |c: &mut Crowd, of: &[usize], start: Instant, long: u64| -> Res<usize> {
        while of.iter().any(|t| c.tables[*t].over.is_none()) && start.elapsed() < Duration::from_secs(long) {
            c.play_on(Duration::from_millis(100))?;
        }
        Ok(of.iter().filter(|t| c.tables[**t].lost().is_some()).count())
    };

    // One comes back without its files.
    let (its, others) = at_rest(c, &engines, 0)?;
    meant.extend(&its);
    engines[0].kill();
    for f in diaries(dir, "east") {
        std::fs::remove_file(f).map_err(|e| e.to_string())?;
    }
    engines[0].again()?;
    let start = Instant::now();
    let meanwhile = c.play_meanwhile(&others, Duration::from_secs(WAIT / 2))?;
    let n = gone(c, &its, start, WAIT)?;
    check(n == its.len(), format!("east comes back without its files, and {n} of its {} games are said to be gone", its.len()));
    check(meanwhile > 0, format!("{meanwhile} of the other {} go on meanwhile", others.len()));

    // And one goes for good. Its games are not said to be gone until it has been away for long.
    let its = at_rest(c, &engines, 1)?.0;
    meant.extend(&its);
    engines[1].kill();
    let down = Instant::now();
    let soon = gone(c, &its, down, WAIT - 5)?;
    let n = gone(c, &its, down, WAIT + 15)?;
    check(soon == 0 && n == its.len(), format!("west does not come back: {soon} of its {} games are said to be gone at once, and {n} after {:.0?}", its.len(), down.elapsed()));
    Ok(())
}
