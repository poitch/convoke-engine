use convoke_engine::autopilot::{self, Autopilot};
use convoke_engine::bots;
use convoke_engine::caller;
use convoke_engine::client;
use convoke_engine::crash;
use convoke_engine::cutoff;
use convoke_engine::desk::{lock, Desk, Follower, Out};
use convoke_engine::diary;
use convoke_engine::disk;
use convoke_engine::flags::{self, setting};
use convoke_engine::ids;
use convoke_engine::live;
use convoke_engine::load;
use convoke_engine::game::{self, Deck, Game, Seat, Status};
use convoke_engine::java::parse::parse;
use convoke_engine::java::sym::intern;
use convoke_engine::proto::{event::Kind, packet::What, Packet};
use convoke_engine::router;
use convoke_engine::server;
use convoke_engine::suite;
use convoke_engine::tour;
use convoke_engine::upstream;
use convoke_engine::wire;
use convoke_engine::vm::host;
use convoke_engine::vm::program::Program;
use convoke_engine::vm::run::{Exc, Vm};
use convoke_engine::vm::value::V;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

fn walk(d: &Path, out: &mut Vec<PathBuf>) {
    for p in disk::list(d) {
        if disk::is_dir(&p) {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "java") {
            out.push(p);
        }
    }
}

/// Where the cards are: where `scripts/setup` puts them, unless the environment names another place.
fn sources() -> Result<PathBuf, String> {
    let at = flags::path("XMAGE_SRC").unwrap_or_else(game::checkout);
    if disk::is_dir(&at.join(game::ITS_CARDS)) { Ok(at) } else { Err(missing("cards", &at)) }
}
/// What to say if what the cards consist of is not there, or not all of it.
fn missing(what: &str, at: &Path) -> String {
    let at = std::path::absolute(at).unwrap_or(at.into());
    match flags::path("XMAGE_SRC") {
        Some(_) => format!("there are no {what} at {}, where XMAGE_SRC says they are", at.display()),
        None => format!("there are no {what} at {}. scripts/setup gets them. Started from elsewhere, the engine needs XMAGE_SRC to say where they are", at.display()),
    }
}
fn roots() -> Vec<PathBuf> {
    game::roots(&sources().unwrap_or_else(|e| stop(&e)))
}

/// Runs this where Java calls can nest deeply, which they do on the machine's own stack.
fn deep<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| std::thread::Builder::new().stack_size(1 << 30).spawn_scoped(s, work).unwrap().join()).unwrap_or_else(|_| std::process::exit(101))
}
/// So many tables with the decks the flags name, to be played over the wire.
fn tables(f: &Flags, prog: &Arc<Program>, n: u64, seed: u64) -> Vec<Vec<Seat>> {
    let all: Vec<Vec<Seat>> = deep(|| (0..n).map(|i| f.table(prog, seed + i)).collect());
    if let Some(s) = all.iter().flatten().find(|s| !f.has("--new") && !s.deck.stickers.is_empty()) {
        stop(&format!("{}: the bridge's protocol cannot say which sticker sheets are with a deck", s.name));
    }
    all
}
/// What went wrong, of a thread that went down.
fn panicked(e: Box<dyn std::any::Any + Send>) -> String {
    let why = match e.downcast::<disk::Unread>() {
        Ok(e) => e.0,
        Err(e) => e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|x| x.to_string())).unwrap_or_default(),
    };
    format!("panicked: {why}")
}
/// What a test is to say besides.
fn talk() -> flags::Talk {
    flags::talk().unwrap_or_else(|e| stop(&e))
}

const USAGE: &str = "\
usage: convoke-engine <command>. `<deck>...` is the files of decks, or --random for four that are made up.
  serve [--port n] [--threads n] [--sleep secs] [--name name] [--diary dir [--keep]]
  route <host:port>... [--port n] [--wait secs]
  status [--at host:port]
  drain [--at host:port] [--undo]
  replay <diary> [--moves n] [--quiet] [--doubt] [--most n]
  listen <host:port> <game> [key] [--raw]
  play <deck>... [--seed n] [--turns n] [--secs n] [--quiet] [--profile]
  games <deck>... [--games n] [--threads n] [--seed n] [--turns n] [--secs n] [--errors n]
  bots <deck>... [--new [--all] | --save file] [--at host:port | --threads n --sleep secs --diary dir] [--games n] [--seed n] [--secs n] [--ai n] [--skill n]
  tour <deck>... [--new | --at host:port | --threads n --sleep secs --diary dir] [--seed n]
  crash <deck>... [--new] [--routed | --kills n] [--games n] [--play secs] [--threads n] [--seed n] [--ai n] [--skill n]
  load <deck>... --at host:port [--pids a,b] [--games n] [--pace ms] [--warm n] [--secs n] [--most secs] [--seed n] [--ai n] [--skill n]
  bench <deck>... [--new] [--answers n] [--secs n] [--seed n] [--ai n] [--skill n] [--think n] [--profile]
  test [name part]... [--part i/n] [--known file] [--out file] [--again file] [--threads n] [--secs n] [--each secs] [--groups n] [--lines n] [--notes n]
  cards [name part]...
  convert [class]... [--add] [--check] [--out dir [--again]] [--words dir] [--java] [--quiet]
  check [package]...
  natives [--against file]
  parse <dir>...
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // A check that was misspelled must not look like one that found nothing.
    done(flags::trials().map(|_| ()));
    // These say nothing besides, and whoever starts one may have a LOG of their own.
    if !matches!(args.first().map(String::as_str), Some("serve" | "route" | "status" | "drain")) {
        talk();
    }
    match args.first().map(String::as_str) {
        Some("parse") => parse_all(&args[1..]),
        Some("cards") => cards(&args[1..]),
        Some("convert") => done(deep(|| convert(&args[1..]))),
        Some("play") => play(&args[1..]),
        Some("games") => games(&args[1..]),
        Some("test") => test(&args[1..]),
        Some("check") => check(&args[1..]),
        Some("serve") => done(serve(&args[1..])),
        Some("route") => done(route(&args[1..])),
        Some("status") => done(ask(&args[1..], &[], |_| serde_json::json!({"op": "status"}))),
        Some("drain") => done(ask(&args[1..], &["--undo"], |f| serde_json::json!({"op": "drain", "on": !f.has("--undo")}))),
        Some("replay") => replay(&args[1..]),
        Some("bots") => play_bots(&args[1..]),
        Some("listen") => listen_in(&args[1..]),
        Some("load") => load(&args[1..]),
        Some("crash") => take_down(&args[1..]),
        Some("tour") => take_tour(&args[1..]),
        Some("bench") => bench(&args[1..]),
        Some("natives") => done(natives(&args[1..])),
        _ => {
            eprint!("{USAGE}");
            std::process::exit(2);
        }
    }
}

/// Prints what is said in a game.
fn listen_in(args: &[String]) {
    let f = Flags::new(args, &[], &["--raw"]);
    let (at, game, key) = match f.names {
        [at, game] => (at, game, ""),
        [at, game, key] => (at, game, &**key),
        _ => stop("listen <host:port> <game> [key] [--raw]"),
    };
    done(caller::listen(at, game, key, f.has("--raw")));
}

/// Lists the Java this engine stands in for, or with `--against file` what has changed in it.
fn natives(args: &[String]) -> Result<(), String> {
    let f = flags::Flags::new(args, &["--against"], &[])?;
    // This is about XMage's Java, whatever cards have a definition.
    let prog = Program::with(&roots(), Default::default());
    let now = upstream::marks(&prog);
    if now.is_empty() {
        return Err("there is none of the Java that this engine stands in for".into());
    }
    let Some(file) = f.text("--against", "")? else {
        now.iter().for_each(|(k, v)| println!("{k} {v}"));
        return Ok(());
    };
    let was = read(&file);
    let lost = upstream::changes(&prog, &was, &now);
    lost.iter().for_each(|l| println!("{l}"));
    println!("{} methods this engine stands in for, {} to look at", now.len(), lost.len());
    std::process::exit(!lost.is_empty() as i32);
}

/// Hosts games for whatever speaks one of its two protocols.
fn serve(args: &[String]) -> Result<(), String> {
    let f = flags::Flags::new(args, &["--port", "--threads", "--sleep", "--name", "--diary"], &["--keep"])?;
    let mut config = server::Config::default();
    if let Some(n) = f.number::<NonZeroUsize>("--threads", "")? {
        config.threads = n.get();
    }
    if let Some(n) = f.number("--sleep", "")? {
        config.sleep = Duration::from_secs(n);
    }
    config.name = f.text("--name", "ENGINE_NAME")?.unwrap_or_default();
    if !config.name.is_empty() && !ids::is_name(&config.name) {
        return Err("an engine's name is up to 32 letters, digits, dashes and underscores".into());
    }
    (config.key, config.players) = flags::keys(setting("ENGINE_KEY")?, setting("ENGINE_PLAYERS")?.as_deref())?;
    config.diary = f.text("--diary", "ENGINE_DIARY")?.map(PathBuf::from);
    config.keep = f.has("--keep");
    if config.keep && config.diary.is_none() {
        return Err("--keep is about diaries, and none are written without --diary or ENGINE_DIARY".into());
    }
    let place = place(&f)?;
    let start = std::time::Instant::now();
    let from = sources()?;
    let prog = Program::new(&game::roots(&from));
    prog.warm();
    let cards = prog.data.cards().by_name.len();
    // Without XMage's list of them there would still be those few that its code names.
    if cards == 0 || prog.data.tokens().by_class.is_empty() {
        return Err(missing(if cards == 0 { "cards" } else { "tokens" }, &from));
    }
    let (on, at) = listen("engine", place, config.key.is_some())?;
    let (name, threads) = (config.name.clone(), config.threads);
    let s = server::Server::new(prog, config)?;
    println!("[engine] {cards} cards read in {:.1?}; {} is listening on {at} with {threads} threads", start.elapsed(), ids::called(&name));
    match s.returning() {
        0 => {}
        n => println!("[engine] {n} games of the last server are coming back"),
    }
    if s.is_closing() {
        println!("[engine] it was draining then, and still is: it takes no new tables until `drain --undo`");
    }
    s.listen(on);
    Ok(())
}
/// Where to listen, by the flags or the environment. Only this machine is let in unless told otherwise.
fn place(f: &flags::Flags) -> Result<(String, u16), String> {
    Ok((setting("BRIDGE_HOST")?.unwrap_or("127.0.0.1".into()), f.number("--port", "BRIDGE_PORT")?.unwrap_or(17200)))
}
/// `keyed` if whoever connects needs the key.
fn listen(who: &str, (host, port): (String, u16), keyed: bool) -> Result<(std::net::TcpListener, std::net::SocketAddr), String> {
    let on = std::net::TcpListener::bind((host.as_str(), port)).map_err(|e| format!("cannot listen on {host}:{port}: {e}"))?;
    let at = on.local_addr().map_err(|e| format!("{host}:{port}: {e}"))?;
    if !keyed && !at.ip().is_loopback() {
        eprintln!("[{who}] other machines can reach {at} and there is no ENGINE_KEY, so whoever does may start, see and stop every game");
    }
    Ok((on, at))
}
/// Stands in front of the engines at these addresses as if it were one.
fn route(args: &[String]) -> Result<(), String> {
    let mut to: Vec<String> = args.iter().take_while(|a| !a.starts_with("--")).cloned().collect();
    let f = flags::Flags::new(&args[to.len()..], &["--port", "--wait"], &[])?;
    if to.is_empty() {
        to.extend(setting("ENGINES")?);
    }
    let to = flags::engines(&to)?;
    if to.is_empty() {
        return Err("name the engines: convoke-engine route <host:port>...".into());
    }
    let wait = f.number("--wait", "")?.unwrap_or(600);
    // Who may come is for the engines to say. A setting that they would refuse is refused here too.
    let (key, _) = flags::keys(setting("ENGINE_KEY")?, setting("ENGINE_PLAYERS")?.as_deref())?;
    let (on, at) = listen("router", place(&f)?, key.is_some())?;
    println!("[router] listening on {at}, in front of {}", to.join(", "));
    router::Router::new(to, key, Duration::from_secs(wait)).listen(on);
    Ok(())
}
fn done(r: Result<(), String>) {
    r.unwrap_or_else(|e| stop(&e))
}
fn stop(why: &str) -> ! {
    eprintln!("{why}");
    std::process::exit(1)
}
fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| stop(&format!("{path}: {e}")))
}
fn write(path: &str, text: &str) {
    std::fs::write(path, text).unwrap_or_else(|e| stop(&format!("{path}: {e}")))
}
/// Stops now if this cannot be written, and not after a long run. What is in it stays there until then.
fn writable(path: &str) {
    if let Err(e) = std::fs::OpenOptions::new().append(true).create(true).open(path) {
        stop(&format!("{path}: {e}"));
    }
}

/// The same for a directory in which files are going to be written. If it is not there it is made.
fn has_room(dir: &Path) -> Result<(), String> {
    let new = dir.join(format!("try-{}.new", std::process::id()));
    std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&new, "")).and_then(|_| std::fs::remove_file(&new)).map_err(|e| format!("{}: {e}", dir.display()))
}

/// Asks a running server something, and prints what it says. Fails if it does not answer, so that
/// `status` serves as a health check.
fn ask(args: &[String], alone: &[&str], what: impl FnOnce(&flags::Flags) -> serde_json::Value) -> Result<(), String> {
    let f = flags::Flags::new(args, &["--at"], alone)?;
    let at = match f.text("--at", "")? {
        Some(at) => at,
        None => place(&f).map(|(host, port)| flags::near(&host, port))?,
    };
    println!("{}", serde_json::to_string_pretty(&wire::ask(&at, what(&f))?).unwrap());
    Ok(())
}

/// Plays a game again from its diary, and says what went wrong in it, how long the moves took and
/// how big it got.
fn replay(args: &[String]) {
    let f = Flags::new(args, &["--moves", "--most"], &["--quiet", "--doubt"]);
    let [path] = f.names else { stop("which diary?") };
    if f.has("--most") && !f.has("--doubt") {
        stop("--most is how many doubts to print, and without --doubt there are none");
    }
    let past = diary::read(Path::new(path)).unwrap_or_else(|e| stop(&e.to_string()));
    // The way a server makes a game again after going down, showing nobody anything until the end.
    let (most, quiet, doubt, lines) = (f.num("--moves", u64::MAX) as usize, f.has("--quiet"), f.has("--doubt"), f.num("--most", 40) as usize);
    let say = talk();
    let work = move || {
        let prog = Program::new(&roots());
        let hash = Arc::new(std::sync::Mutex::new((0u64, 0usize)));
        let h = hash.clone();
        let send: convoke_engine::live::Send = Arc::new(move |user, method, data| {
            let mut h = h.lock().unwrap();
            // Lines of the log carry the time of day.
            if method == "CHATMESSAGE" {
                if say.log && data.contains("GAME") {
                    println!("{data}");
                }
                return;
            }
            for b in user.bytes().chain(method.bytes()).chain(data.bytes()) {
                h.0 = (h.0 ^ b as u64).wrapping_mul(0x100_0000_01b3);
            }
            h.1 += data.len();
            if method == "GAME_ERROR" || method == "GAME_OVER" || method == "GAME_INFORM_PERSONAL" && say.asked {
                println!("{user}: {method} {}", data.chars().rev().take(200).collect::<Vec<_>>().into_iter().rev().collect::<String>());
            }
        });
        // Plays it by the new protocol, and compares what that shows and offers with the old one.
        let mut wrong: std::collections::BTreeMap<String, (u32, usize)> = Default::default();
        // As it was played, unless there are doubts.
        let desk = (doubt || past.start.rules.plain).then(|| Arc::new(std::sync::Mutex::new(Desk::new(false))));
        let dealt = match &desk {
            Some(d) => past.start.deal_at(&prog, d.clone()),
            None => past.start.deal(&prog, send),
        };
        let mut l = dealt.unwrap_or_else(|e| stop(&e));
        if desk.is_some() {
            let watch = past.start.seats.len();
            for i in if doubt { 0..=watch } else { watch..=watch } {
                // One of them is enough to hear it from.
                let out: Out = if i < watch { Arc::new(|_| {}) } else { Arc::new(move |p| overheard(&p, say.log)) };
                l.follow(i, Follower { peer: 1, game: i as u32 + 1, out }, 0, 0);
            }
        }
        if quiet {
            l.quiet();
        }
        let (n, went, began) = (past.moves.len(), past.went(), std::time::Instant::now());
        l.recalls(went.start());
        l.start();
        let (mut slow, mut big, mut same) = ((Duration::ZERO, 0), (0, 0), true);
        let mut marks = vec![];
        for (i, x) in past.moves.into_iter().enumerate().take(most) {
            marks.push(l.mark());
            if let Some(why) = x.differs(&marks) {
                println!("{why}");
                same = false;
                break;
            }
            if doubt {
                let a = x.m.answer(&l);
                // Everybody now and then, and more often whoever is to answer.
                let all: Vec<usize> = if i % 10 == 0 { (0..past.start.seats.len()).collect() } else { past.start.seats.iter().position(|s| s.name == x.user).filter(|_| i % 2 == 0).into_iter().collect() };
                let was = l.about();
                let mut found = l.doubt(&all, a.as_ref().map(|a| (&*x.user, a)));
                if let Some(w) = found.last_mut().filter(|w| w.starts_with("not offered")) {
                    // Whatever is not offered should do nothing either.
                    l.recalls(x.recall(i, &went));
                    x.m.make(&mut l, &x.user);
                    *w = format!("{} {w}", if l.about() == was { "(did nothing)" } else { "(DID SOMETHING)" });
                    found.into_iter().for_each(|w| wrong.entry(w).or_insert((0, i)).0 += 1);
                    continue;
                }
                found.into_iter().for_each(|w| wrong.entry(w).or_insert((0, i)).0 += 1);
            }
            if say.asked {
                println!("{} {} {} {}", i + 1, x.user, l.about().chars().take(200).collect::<String>(), l.name_of(x.m.answer(&l)));
            }
            // The rounds of a loop are only for what is shown when all of it is over.
            if let Some(d) = desk.as_ref().filter(|_| quiet) {
                lock(d).at_lap(x.lap.as_ref());
            }
            let t = std::time::Instant::now();
            l.recalls(x.recall(i, &went));
            x.m.make(&mut l, &x.user);
            slow = slow.max((t.elapsed(), i + 1));
            big = big.max((l.vm().heap.len(), i + 1));
            if say.marks {
                println!("mark {} {:08x}", i + 1, l.mark());
            }
        }
        let took = began.elapsed();
        let mut wrong: Vec<_> = wrong.into_iter().collect();
        wrong.sort_by_key(|w| std::cmp::Reverse(w.1 .0));
        wrong.iter().take(lines).for_each(|(w, (n, at))| println!("{n:5}  {}  (first before move {})", w.chars().take(420).collect::<String>(), at + 1));
        if doubt {
            println!("{} different doubts", wrong.len());
        }
        if quiet {
            l.loud();
        }
        if say.weigh {
            println!("{}", l.vm().weigh());
        }
        let h = hash.lock().unwrap();
        // What is shown at a desk has numbers in it that are up to chance.
        let sent = if desk.is_some() { String::new() } else { format!("; {:.0} MB sent, print {:016x}", h.1 as f64 / 1e6, h.0) };
        let made = marks.len() - usize::from(!same);
        println!("{made} of {n} moves in {:.1?}; the slowest, {}, took {:.1?}; at most {} objects, after move {}{sent}", took, slow.1, slow.0, big.0, big.1);
        if !l.is_over() {
            println!("open: {}", l.about().chars().take(400).collect::<String>());
        }
        // No move came after the last one, to say what that had come to.
        let ends = made < n || !past.over || l.is_over();
        if !ends {
            println!("it had ended, and now it has not");
        }
        if l.went_wrong() {
            // What is old news is not told.
            println!("an error came up in it{}", if quiet { ", which is told without --quiet" } else { "" });
        }
        // What was answered and did nothing, back then either, need not be offered.
        if made == 0 || !same || !ends || l.went_wrong() || wrong.iter().any(|w| !w.0.starts_with("(did nothing)")) {
            std::process::exit(1);
        }
    };
    deep(work);
}

/// Says what of this update somebody who plays a game again wants to know: what went wrong, and how
/// it ended, and everything if it is all to be printed.
fn overheard(packet: &[u8], all: bool) {
    let Ok(Packet { what: Some(What::Update(u)), .. }) = buffa::Message::decode_from_slice(&packet[4..]) else { return };
    for e in &u.events {
        if e.kind == Kind::KIND_ERROR {
            println!("error: {}", client::said(e));
        } else if all {
            println!("{}", client::said(e));
        }
    }
    if u.over.is_set() {
        println!("over: {}", u.over.text);
    }
}

/// What there is to say of a server that is started here.
const SERVER: &[&str] = &["--threads", "--sleep", "--diary"];
/// The server named with `--at`, if there is one.
fn named(f: &Flags) -> Option<String> {
    let at = f.text("--at")?;
    if let Some(x) = SERVER.iter().find(|x| f.has(x)) {
        stop(&format!("{x} is for a server that is started here, and --at names one that is there"));
    }
    Some(at)
}
/// That one, or else one that is started here.
fn server_for(f: &Flags, prog: &Arc<Program>, seed: u64) -> String {
    named(f).unwrap_or_else(|| {
        let on = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = on.local_addr().unwrap().to_string();
        let mut config = server::Config { threads: f.some("--threads", 4) as usize, seed: Some(seed), ..Default::default() };
        config.sleep = std::time::Duration::from_secs(f.num("--sleep", config.sleep.as_secs()));
        // Kept, to play them again by `replay`.
        config.diary = f.text("--diary").map(PathBuf::from);
        config.keep = config.diary.is_some();
        let s = server::Server::new(prog.clone(), config).unwrap_or_else(|e| stop(&e));
        std::thread::spawn(move || s.listen(on));
        at
    })
}

/// Tries what a table can do besides answering questions, over the wire.
fn take_tour(args: &[String]) {
    // With --new it starts the engines itself.
    let new = args.iter().any(|a| a == "--new");
    let f = Flags::decks(args, &if new { vec![] } else { [&["--at"], SERVER].concat() }, &["--new"]);
    named(&f);
    if f.names.len() == 1 {
        stop("two decks or more, for somebody to play against");
    }
    let seed = f.num("--seed", 1);
    let prog = Program::new(&roots());
    let seats = tables(&f, &prog, 1, seed).remove(0);
    if new {
        std::process::exit(!convoke_engine::manners::run(&seats, seed).is_empty() as i32);
    }
    let at = server_for(&f, &prog, seed);
    std::process::exit(!tour::run(&at, &seats, seed).is_empty() as i32);
}

/// Kills a server with games on, and checks that the next one has them as they were.
fn take_down(args: &[String]) {
    let routed = args.iter().any(|a| a == "--routed");
    let f = Flags::decks(args, &[&["--ai", "--skill", "--games", "--play", "--threads"][..], if routed { &[] } else { &["--kills"] }].concat(), &["--new", "--routed"]);
    let (n, seed) = (f.some("--games", 6), f.num("--seed", 1));
    if routed && n < crash::NAMES.len() as u64 {
        stop(&format!("--games {n}: with --routed there are {} engines, and each has to have one", crash::NAMES.len()));
    }
    let prog = Program::new(&roots());
    let tables: Vec<Vec<Seat>> = tables(&f, &prog, n, seed);
    // What an earlier run left there to be looked at stays as it is.
    let dir = std::env::temp_dir().join(format!("convoke-engine-crash-{:x}", ids::random()));
    let (play, threads, kills) = (Duration::from_secs(f.num("--play", 5)), f.some("--threads", 3), f.num("--kills", 4) as usize);
    let mut faults = crash::Faults::default();
    // What an engine says that these do not expect can bring them down, too.
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match (f.has("--new"), routed) {
        (true, true) => cutoff::routed(&mut faults, &tables, seed, play, &dir, threads),
        (true, false) => cutoff::run(&mut faults, &tables, seed, kills, play, &dir, threads),
        (false, true) => crash::routed(&mut faults, &tables, seed, play, &dir, threads),
        (false, false) => crash::run(&mut faults, &tables, seed, kills, play, &dir, threads),
    }));
    // What kept it from going on may have come of what was found before.
    faults.extend(r.unwrap_or_else(|_| Err("it stopped: a check fell over what it was told".into())).err());
    faults.extend(crash::given_up(&dir));
    if faults.is_empty() {
        println!("ok");
        let _ = std::fs::remove_dir_all(&dir);
    } else if dir.exists() {
        println!("the diaries are in {}", dir.display());
    }
    std::process::exit(!faults.is_empty() as i32);
}

/// What went wrong, and how often.
fn print_errors(errors: &BTreeMap<String, u32>) {
    errors.iter().for_each(|(e, n)| println!("{n:5}  {e}"));
}
/// How games ended, and what they consisted of.
fn print_games(ends: &[String], kinds: &BTreeMap<String, u32>) {
    ends.iter().for_each(|e| println!("over: {e}"));
    println!("{}", kinds.iter().map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", "));
}
/// The end of a line, if anybody waited.
fn waited(w: &bots::Waits) -> String {
    w.told().map(|w| format!("; wait for the next question {w}")).unwrap_or_default()
}
/// Ends well if questions were answered and nothing went wrong.
fn judge(answers: u64, errors: &BTreeMap<String, u32>) -> ! {
    std::process::exit((answers == 0 || !errors.is_empty()) as i32)
}

/// Plays games over the wire, against a server started here unless one is named.
fn play_bots(args: &[String]) {
    let new = args.iter().any(|a| a == "--new");
    let (with, alone): (&[&str], &[&str]) = if new { (&[], &["--new", "--all"]) } else { (&["--save"], &[]) };
    let f = Flags::decks(args, &[&["--ai", "--skill", "--at", "--games", "--secs"], SERVER, with].concat(), alone);
    named(&f);
    let (n, seed) = (f.some("--games", 4) as usize, f.num("--seed", 1));
    let save = f.text("--save").inspect(|p| writable(p));
    let prog = Program::new(&roots());
    let tables: Vec<Vec<Seat>> = tables(&f, &prog, n as u64, seed);
    let at = server_for(&f, &prog, seed);
    let start = std::time::Instant::now();
    let until = start + Duration::from_secs(f.num("--secs", 45));
    if new {
        let r = caller::play(&at, &tables, seed, until).unwrap_or_else(|e| stop(&e));
        print_errors(&r.errors);
        r.nowhere.iter().filter(|n| *n.1 > 1 || f.has("--all")).for_each(|(e, n)| println!("{n:5}  led nowhere: {}", e.replace('\n', " / ").chars().take(300).collect::<String>()));
        print_games(&r.ends, &r.kinds);
        println!(
            "{} of {} games finished, {} turns, the longest {}, {} answers in {:.1?}; {} updates, {} KB, {} of it for {} cards; {} whole, {} compared, {} resumed; {} answers led nowhere, {} loops, {} cards named in the log{}",
            r.finished, r.games, r.turns, r.latest, r.answers, start.elapsed(), r.updates, r.bytes >> 10, r.card_bytes >> 10, r.cards, r.wholes, r.compared, r.resumed, r.nowhere.values().sum::<u32>(), r.loops, r.named, waited(&r.waits)
        );
        judge(r.answers, &r.errors);
    }
    let r = bots::play(&at, &tables, seed, until).unwrap_or_else(|e| stop(&e));
    let took = start.elapsed();
    print_errors(&r.errors);
    print_games(&r.ends, &r.kinds);
    println!(
        "{} of {} games finished, {} turns, the longest {}, {} answers in {took:.1?}; {} lines, {} MB{}",
        r.finished, r.games, r.turns, r.latest, r.answers, r.lines, r.bytes >> 20, waited(&r.waits)
    );
    if let Some(p) = save {
        write(&p, &r.samples.values().flatten().map(String::as_str).collect::<Vec<_>>().join("\n"));
    }
    judge(r.answers, &r.errors);
}

/// Many tables at a person's pace against a running server, and what they cost it.
fn load(args: &[String]) {
    let f = Flags::decks(args, &["--ai", "--skill", "--at", "--games", "--pids", "--pace", "--warm", "--secs", "--most"], &[]);
    let Some(at) = f.text("--at") else { stop("--at host:port, a server that is running") };
    let (n, seed) = (f.some("--games", 10) as usize, f.num("--seed", 1));
    let prog = Program::new(&roots());
    let tables: Vec<Vec<Seat>> = tables(&f, &prog, n as u64, seed);
    drop(prog);
    let plan = load::Plan {
        pids: f.text("--pids").map(|p| p.split(',').map(|p| p.parse().unwrap_or_else(|_| stop(&format!("{p:?} is not the number of a process")))).collect()).unwrap_or_default(),
        pace: Duration::from_millis(f.num("--pace", 2000)),
        warm: f.num("--warm", 250) as u32,
        steady: Duration::from_secs(f.num("--secs", 30)),
        most: Duration::from_secs(f.num("--most", 300)),
        seed,
    };
    let r = load::run(&at, &tables, &plan).unwrap_or_else(|e| stop(&e));
    print_errors(&r.errors);
    println!("{}", r.report());
    judge(r.answers, &r.errors);
}

/// How fast one game goes with everything its players would be sent, and where the time goes.
fn bench(args: &[String]) {
    let f = Flags::decks(args, &["--ai", "--skill", "--answers", "--secs", "--think"], &["--new", "--profile"]);
    let (seed, most, profile) = (f.num("--seed", 1), f.num("--answers", 400), f.has("--profile"));
    // LOADED=Combat lists the files it has read with that in their names, and how much there is of all.
    let loaded = setting("LOADED").unwrap_or_else(|e| stop(&e));
    let until = std::time::Instant::now() + Duration::from_secs(f.num("--secs", 50));
    let prog = Program::new(&roots());
    // Before what is told of so many answers: whether there was more to play.
    let played = |n: u64| {
        let more = n < most && std::time::Instant::now() < until;
        if n == 0 {
            stop("nobody was asked anything");
        }
        if let Some(v) = &loaded {
            println!("files, classes, linked, methods, run: {:?}", prog.loaded());
            prog.read_files().iter().filter(|p| p.to_string_lossy().contains(v.as_str())).for_each(|p| println!("{}", p.display()));
        }
        more
    };
    // After it: what went wrong. An error was told when it came up.
    let end = |mut live: convoke_engine::live::Live, more: bool| {
        if profile {
            println!("{}", live.vm().profile_text());
        }
        if live.went_wrong() {
            stop("an error came up in the game");
        }
        if more && !live.is_over() {
            stop("the game did not go on");
        }
    };
    let work = || {
        let seats = f.table(&prog, seed);
        // As a server would.
        let config = server::Config::default();
        let start = diary::Start { rules: game::Rules::commander(seats.len()), seats, seed, secret: 1, room: config.room, think: f.num("--think", config.think), at: 0 };
        if f.has("--new") {
            let (n, took, bytes, live) = caller::bench(&prog, &start, seed, most, until, profile).unwrap_or_else(|e| stop(&e));
            let more = played(n);
            println!("{n} answers: {:.1} ms and {:.1} KB each; {:?}", took.as_secs_f64() * 1e3 / n as f64, bytes as f64 / 1024.0 / n as f64, convoke_engine::desk::spent());
            return end(live, more);
        }
        let (b, mut live) = bots::bench(
            |send| {
                let mut l = start.deal(&prog, send).unwrap_or_else(|e| stop(&e));
                if profile {
                    l.vm().start_profile();
                }
                l
            },
            seed, most, until,
        );
        let more = played(b.answers);
        let v: Vec<f64> = convoke_engine::live::VIEWS.iter().map(|n| n.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1e6).collect();
        let (ms, n) = (b.took.as_secs_f64() * 1e3, b.answers as f64);
        println!(
            "{} answers to turn {}{}: {:.1} ms each; of which {:.1} plain views, {:.1} views with what can be played, {:.1} writing them; {} views, {} KB an answer; {} objects; print {:016x}",
            b.answers, b.turn, if b.over { ", over" } else { "" }, ms / n, v[0] / n, v[1] / n, v[2] / n, v[3] * 1e6, b.bytes as usize / 1024 / n as usize, live.vm().heap.len(), b.print
        );
        #[cfg(feature = "count")]
        for calls in [false, true] {
            let mut all: Vec<_> = live.vm().counts.iter().filter(|c| c.0.starts_with('>') == calls).collect();
            all.sort_by_key(|c| std::cmp::Reverse(c.1));
            println!("{} in all, an answer:", all.iter().map(|c| *c.1).sum::<u64>() / b.answers);
            all.iter().take(60).for_each(|c| println!("{:9} {}", c.1 / b.answers, c.0));
        }
        end(live, more);
    };
    deep(work);
}

/// Reads every Java file and reports the ones it cannot.
fn parse_all(dirs: &[String]) {
    let mut files = vec![];
    for d in Flags::new(dirs, &[], &[]).names {
        if !disk::is_dir(Path::new(d)) {
            stop(&format!("{d} is not a directory"));
        }
        walk(Path::new(d), &mut files);
    }
    let start = std::time::Instant::now();
    let (next, bad, bytes) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| loop {
                let Some(f) = files.get(next.fetch_add(1, Ordering::Relaxed)) else { break };
                let src = disk::read(f).and_then(|s| s.ok_or_else(|| std::io::ErrorKind::NotFound.into()));
                bytes.fetch_add(src.as_ref().map_or(0, String::len), Ordering::Relaxed);
                if let Err(e) = src.map_err(|e| e.to_string()).and_then(|s| parse(&s).map_err(|e| e.to_string())) {
                    if bad.fetch_add(1, Ordering::Relaxed) < 40 {
                        println!("{}: {e}", f.display());
                    }
                }
            });
        }
    });
    let bad = bad.into_inner();
    println!("{} files, {} MB, {bad} failed, {:?}", files.len(), bytes.into_inner() >> 20, start.elapsed());
    std::process::exit((bad > 0 || files.is_empty()) as i32);
}

/// Writes our definitions of XMage's cards, or says what they still need a word for. Nothing is written
/// before all of it is there and, with `--check`, found to be the same cards.
fn convert(args: &[String]) -> Result<(), String> {
    use convoke_engine::own::{as_written, definitions_in, lib::{on_threads, Lib}, tool, words, Definitions};
    let f = Flags::new(args, &["--words", "--out"], &["--add", "--again", "--java", "--check", "--quiet"]);
    let out = f.text("--out").map(PathBuf::from);
    // Those that are there already, for `--again`.
    let mut there = BTreeSet::new();
    if f.has("--again") {
        let out = out.as_ref().ok_or("--again is about the definitions in a directory, and --out has to name it")?;
        there = definitions_in(out).map_err(|e| format!("{}: {e}", out.display()))?.keys().map(|c| c.to_string()).collect();
        if there.is_empty() && f.names.is_empty() {
            return Err(format!("{} has no definitions to write again, and no class is named", out.display()));
        }
    }
    let prog = Program::with(&roots(), Default::default());
    let lib = Arc::new(Lib::new(&prog));
    let mut files: Vec<&(String, PathBuf)> = lib.cards().collect();
    let is = |c: &str, name: &String| c.rsplit('.').next() == Some(name);
    if let Some(n) = f.names.iter().find(|n| !files.iter().any(|(c, _)| is(c, n))) {
        return Err(format!("XMage has no class {n} for a card"));
    }
    let gone: Vec<&String> = there.iter().filter(|c| c.rsplit('.').next().and_then(|n| lib.card(n)) != Some(*c)).collect();
    let all = f.names.is_empty() && there.is_empty();
    files.retain(|(c, _)| all || there.contains(c) || f.names.iter().any(|n| is(c, n)));
    files.sort();
    let dir = PathBuf::from(f.text("--words").unwrap_or("cards".into()));
    let file = |n: &str| disk::read(&dir.join(n)).map_err(|e| format!("{}: {e}", dir.join(n).display()));
    let first = file("words.txt")?.ok_or(format!("there is no words.txt in {}", dir.display()))?;
    // The tool begins this one by itself.
    let was = file("more-words.txt")?.unwrap_or_default();
    let mut more = was.clone();
    // Before all the work, and not when half of it is written.
    out.iter().chain(f.has("--add").then_some(&dir)).try_for_each(|d| has_room(d))?;
    // Every card is looked at by itself.
    let each = |wants: &(dyn Fn(&str) -> bool + Sync), to: &(dyn Fn(&str, &str) + Sync)| {
        on_threads(&files, &|(c, p)| {
            if !wants(c) {
                return;
            }
            if talk().trace {
                eprintln!("{c}");
            }
            to(c, &disk::there(p));
        });
    };
    if f.has("--add") {
        let not;
        (more, not) = tool::add(&lib, &first, &more, &each)?;
        not.iter().for_each(|x| println!("! no way to name {x}"));
        println!("{} new words", tool::rows_of(&more).count() - tool::rows_of(&was).count());
    }
    let table = words::keep(tool::words(&lib, &first, &more)?);
    let done = std::sync::Mutex::new(BTreeMap::new());
    each(&|_| true, &|c, src| {
        let one = tool::one(&lib, table, c, src);
        done.lock().unwrap().insert(c.to_string(), one);
    });
    let (mut good, mut constants) = (Definitions::default(), HashMap::new());
    let done = done.into_inner().unwrap();
    for (c, r) in &done {
        match r {
            Err(e) => println!("! {c}: {e}"),
            Ok(one) => {
                if !f.has("--quiet") {
                    println!("== {c}\n{}", one.definition);
                }
                if f.has("--java") {
                    println!("{}", one.java);
                }
                good.insert(intern(c), one.definition.clone().into());
                constants.insert(c.as_str(), one.constants.as_slice());
            }
        }
    }
    println!("{} of {} cards", good.len(), files.len());
    let writes = out.is_some() || f.has("--add");
    // Whoever asked for one by its name has to hear that it is not there.
    if let Some((c, _)) = done.iter().find(|(c, r)| r.is_err() && f.names.iter().any(|n| is(c, n))) {
        return Err(format!("{c} cannot be converted{}", if writes { ", so nothing was written" } else { "" }));
    }
    if good.is_empty() {
        return Err("there is nothing to show for it".into());
    }
    if f.has("--check") && writes {
        compare(&prog, good.clone(), &constants).map_err(|e| format!("{e}, so nothing was written"))?;
    }
    // The words first: with more of them than are used nothing is wrong.
    if more != was {
        tool::replace(&dir.join("more-words.txt"), &more).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    if let Some(out) = &out {
        let none = gone.into_iter().inspect(|c| println!("XMage has no {c} any more")).map(|c| (c, None));
        for (c, def) in done.iter().map(|(c, r)| (c, r.as_ref().ok().map(|r| r.definition.as_str()))).chain(none) {
            if tool::keep(out, c, def)? {
                println!("the definition of {c} is gone from {}", out.display());
            }
        }
    }
    if out.is_some() || !f.has("--check") {
        return Ok(());
    }
    let mut played = as_written();
    played.retain(|c, _| f.names.is_empty() || f.names.iter().any(|n| is(c.str(), n)));
    let behind = tool::behind(&played, &good);
    behind.iter().for_each(|b| println!("! {b}"));
    let same = if writes { Ok(()) } else { compare(&prog, good, &constants) };
    if behind.is_empty() {
        return same;
    }
    same.err().iter().for_each(|e| println!("{e}"));
    Err(format!("{} of the definitions that are played have to be written again", behind.len()))
}
/// Builds cards from XMage's Java and from our definitions, and looks whether anything about them differs, or
/// about the constants that they share. Those are at `constants` in XMage's.
fn compare(theirs: &Arc<Program>, own: convoke_engine::own::Definitions, constants: &HashMap<&str, &[(String, String)]>) -> Result<(), String> {
    use convoke_engine::own::{lib::on_threads, same};
    let mut names: Vec<_> = own.keys().map(|k| k.str()).collect();
    names.sort();
    let ours = Program::with(&roots(), own);
    let bad = std::sync::Mutex::new(vec![]);
    on_threads(&names, &|name| {
        // Each begins with nothing there, or a long run would fill the memory.
        let one = |prog: &Arc<Program>, constants: &[(String, String)]| {
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut vm = builder(prog);
                let card = made(&mut vm, name).map_err(|e| vm.describe(&e))?;
                same::look(&mut vm, name, &card, constants)
            }));
            made.unwrap_or_else(|e| Err(panicked(e)))
        };
        let package = name.rsplit_once('.').map_or("", |n| n.0);
        let there: Vec<_> = constants[name].iter().map(|(c, n)| (format!("{package}.{c}"), n.clone())).collect();
        let here: Vec<_> = (1..=there.len()).map(|i| (name.to_string(), format!("shared{i}"))).collect();
        let how = match (one(theirs, &there), one(&ours, &here)) {
            (Ok(a), Ok(b)) => same::differs(&a, &b).map(|how| {
                if talk().trace {
                    eprintln!("== {name}, XMage's\n{a}\n== {name}, ours\n{b}");
                }
                format!("is another card. XMage's and ours: {how}")
            }),
            (Err(e), _) => Some(format!("cannot be built from XMage's Java: {}", e.lines().next().unwrap_or_default())),
            (_, Err(e)) => Some(format!("cannot be built from our definition: {}", e.lines().next().unwrap_or_default())),
        };
        bad.lock().unwrap().extend(how.map(|how| format!("! {name} {how}")));
    });
    let mut bad = bad.into_inner().unwrap();
    bad.sort();
    bad.iter().for_each(|b| println!("{b}"));
    let same = format!("{} of {} cards are the same as XMage's", names.len() - bad.len(), names.len());
    if !bad.is_empty() {
        return Err(same);
    }
    println!("{same}");
    Ok(())
}
/// Builds every card, and copies it, by running its own constructor.
fn cards(args: &[String]) {
    let wanted = Flags::new(args, &[], &[]).names;
    let roots = roots();
    let mut files = vec![];
    walk(&roots[1].join("mage/cards"), &mut files);
    files.sort();
    let part = |f: &PathBuf| f.file_name().unwrap().to_string_lossy().to_string();
    let theirs = files.iter().map(|f| format!("mage.cards.{}.{}", part(&f.parent().unwrap().into()), part(&f.with_extension(""))));
    let ours = convoke_engine::vm::ours::classes().filter(|c| c.starts_with("convoke.cards.")).map(String::from);
    let mut classes: Vec<_> = theirs.chain(ours).collect();
    classes.retain(|c| wanted.is_empty() || wanted.iter().any(|w| c.rsplit('.').next().unwrap().contains(w.as_str())));
    let start = std::time::Instant::now();
    let prog = Program::new(&roots);
    let c = prog.data.cards();
    println!("{} printings in {} sets, {:?}", c.cards.len(), c.sets.len(), start.elapsed());
    for p in convoke_engine::vm::ours::printings() {
        if !c.cards.iter().any(|x| x.class.str() == p.class) {
            println!("ours is not used, since XMage has the card now or not its set: {} ({})", p.name, p.class);
        } else if !c.sets.iter().any(|s| s.code == p.set) {
            println!("left out, since XMage does not have the set: {} {} {}", p.set, p.number, p.name);
        }
    }
    let (next, say) = (AtomicUsize::new(0), talk());
    let results = std::sync::Mutex::new((0usize, BTreeMap::<String, Vec<String>>::new()));
    std::thread::scope(|s| {
        for _ in 0..8 {
            std::thread::Builder::new()
                .stack_size(256 << 20)
                .spawn_scoped(s, || {
                    let mut vm = builder(&prog);
                    loop {
                        let Some(name) = classes.get(next.fetch_add(1, Ordering::Relaxed)) else { break };
                        if say.trace {
                            eprintln!("{name}");
                        }
                        vm.stack.clear();
                        vm.frames.clear();
                        vm.ops = 0;
                        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build(&mut vm, name).map_err(|e| vm.describe(&e))));
                        let r = r.unwrap_or_else(|e| {
                            // It may have been left in the middle of something.
                            vm = builder(&prog);
                            Err(panicked(e))
                        });
                        let mut out = results.lock().unwrap();
                        match r {
                            Ok(()) => out.0 += 1,
                            Err(e) => {
                                let first = e.lines().next().unwrap_or("").to_string();
                                out.1.entry(first).or_default().push(format!("{name}\n{e}"));
                            }
                        }
                    }
                })
                .unwrap();
        }
    });
    let (ok, bad) = results.into_inner().unwrap();
    let mut bad: Vec<_> = bad.into_iter().collect();
    bad.sort_by_key(|b| std::cmp::Reverse(b.1.len()));
    for (why, who) in bad.iter().take(25) {
        println!("\n{:5}  {why}", who.len());
        println!("       {}", who[0].lines().take(9).collect::<Vec<_>>().join("\n       "));
    }
    println!("\n{ok} of {} cards built, {} kinds of failure, {:?}", classes.len(), bad.len(), start.elapsed());
    std::process::exit((ok == 0 || !bad.is_empty()) as i32);
}

/// Something to build a card with. One that goes on for ever is stopped.
fn builder(prog: &Arc<Program>) -> Vm {
    let mut vm = Vm::new(prog.clone());
    vm.budget = 2_000_000;
    vm
}
fn build(vm: &mut Vm, class: &str) -> Result<(), Exc> {
    let card = made(vm, class)?;
    vm.call(&card, intern("copy"), &[])?;
    Ok(())
}
/// A card of this class, as it was first printed.
fn made(vm: &mut Vm, class: &str) -> Result<V, Exc> {
    let p = vm.prog.clone();
    let Some(cls) = p.find(intern(class)) else { return Err(vm.fatal("no such class")) };
    let all = p.data.cards();
    let Some(c) = all.by_class.get(&intern(class)).map(|v| &all.cards[v[0] as usize]) else { return Err(vm.fatal("in no set")) };
    let rarity = host::constant(vm, "mage.constants.Rarity", c.rarity.str())?;
    let info = host::make(vm, "mage.cards.CardSetInfo", &[V::str(&c.name), V::str(&all.sets[c.set as usize].code), V::str(&c.number), rarity])?;
    let owner = vm.uuid();
    vm.construct(cls, &[owner, info])
}

/// What a command was told: names first, such as those of files, and then flags. Whatever makes no sense
/// is refused, or else it would test something other than it was asked to.
struct Flags<'a> {
    names: &'a [String],
    flags: flags::Flags<'a>,
}
impl<'a> Flags<'a> {
    /// `with` are the flags that something follows, and `alone` the others.
    fn new(args: &'a [String], with: &[&str], alone: &[&str]) -> Flags<'a> {
        let (names, rest) = args.split_at(args.iter().position(|a| a.starts_with("--")).unwrap_or(args.len()));
        Flags { names, flags: flags::Flags::new(rest, with, alone).unwrap_or_else(|e| stop(&e)) }
    }
    /// The same for a command that plays decks.
    fn decks(args: &'a [String], with: &[&str], alone: &[&str]) -> Flags<'a> {
        let f = Flags::new(args, &[&["--seed"], with].concat(), &[&["--random"], alone].concat());
        if f.names.is_empty() != f.has("--random") {
            stop("which decks? Name their files, before any flags, or say --random");
        }
        f
    }
    fn num(&self, n: &str, or: u64) -> u64 {
        self.flags.number(n, "").unwrap_or_else(|e| stop(&e)).unwrap_or(or)
    }
    /// A number of things there has to be at least one of.
    fn some(&self, n: &str, or: u64) -> u64 {
        self.flags.number::<std::num::NonZeroU64>(n, "").unwrap_or_else(|e| stop(&e)).map_or(or, |n| n.get())
    }
    fn has(&self, n: &str) -> bool {
        self.flags.has(n)
    }
    fn text(&self, n: &str) -> Option<String> {
        self.flags.text(n, "").unwrap_or_else(|e| stop(&e))
    }
    /// The decks named, or four made up; `--ai n` leaves the last ones to computers.
    fn table(&self, prog: &Arc<Program>, seed: u64) -> Vec<Seat> {
        let mut seats = if self.has("--random") { game::random_seats(prog, 4, seed) } else { self.seats() };
        let ai = self.num("--ai", 0) as usize;
        if let Some(x) = ["--skill", "--think"].iter().find(|x| ai == 0 && self.has(x)) {
            stop(&format!("{x} is for computers, and without --ai there are none"));
        }
        if ai >= seats.len() {
            stop(&format!("--ai {ai}: of {} players one at least has to be a person", seats.len()));
        }
        let people = seats.len() - ai;
        seats[people..].iter_mut().for_each(|s| s.skill = Some(self.num("--skill", 6) as i32));
        seats
    }
    fn seats(&self) -> Vec<Seat> {
        let mut out = vec![];
        for f in self.names {
            out.push(Seat { name: Path::new(f).file_stem().unwrap().to_string_lossy().into(), deck: Deck::parse(&read(f)).unwrap_or_else(|e| stop(&format!("{f}: {e}"))), skill: None });
        }
        out
    }
}

/// Plays decks against each other with nobody thinking, printing the game log.
fn play(args: &[String]) {
    let f = Flags::decks(args, &["--turns", "--secs"], &["--quiet", "--profile"]);
    let start = std::time::Instant::now();
    let prog = Program::new(&roots());
    let seed = f.num("--seed", 1);
    let seats = f.table(&prog, seed);
    let (turns, secs, quiet, profile) = (f.num("--turns", 200) as i32, f.num("--secs", 50), f.has("--quiet"), f.has("--profile"));
    let r = deep(|| run_game(&prog, &seats, seed, turns, start + Duration::from_secs(secs), !quiet, profile));
    println!("{}\n{}", r.end, r.detail);
    println!("{} turns, {} answers, {:.1}M calls, {:.1?}, {} KB of objects", r.turns, r.answers, r.ops as f64 / 1e6, r.time, r.pages * 64 / 10);
    println!("{}", r.profile);
    std::process::exit((r.went_wrong() || !r.was_played()) as i32);
}

/// The ways for a game to end in which nothing went wrong.
const PLAYED: &str = "played to the end";
const TURNS: &str = "reached the turn limit";
const TIME: &str = "ran out of time";

#[derive(Default)]
struct Report {
    /// How it finished, in a line; games that broke the same way say the same.
    end: String,
    detail: String,
    errors: Vec<String>,
    turns: i32,
    answers: u32,
    ops: u64,
    time: Duration,
    pages: usize,
    profile: String,
}
impl Report {
    fn went_wrong(&self) -> bool {
        !self.errors.is_empty() || ![PLAYED, TURNS, TIME].contains(&&*self.end)
    }
    /// If not, it says nothing: it was cut short before anybody had answered anything.
    fn was_played(&self) -> bool {
        self.answers > 0 || self.end == PLAYED
    }
}

fn run_game(prog: &Arc<Program>, seats: &[Seat], seed: u64, turns: i32, until: std::time::Instant, echo: bool, profile: bool) -> Report {
    let mut r = Report::default();
    let mut g = match Game::commander(prog.clone(), seats, seed) {
        Ok(g) => g,
        Err(e) => {
            r.end = format!("no game: {}", e.lines().next().unwrap_or(""));
            r.detail = e;
            return r;
        }
    };
    // Far more than any one answer should set off, so a loop shows where it is.
    g.vm.budget = 15_000_000;
    if profile {
        g.vm.start_profile();
    }
    let start = std::time::Instant::now();
    let mut pilots: BTreeMap<u32, Autopilot> = BTreeMap::new();
    let mut status = g.start();
    let say = talk();
    loop {
        r.ops += g.vm.ops;
        for l in autopilot::log(&mut g) {
            if echo {
                println!("{l}");
            }
            if l.starts_with("ERROR") || l.starts_with("LOG") {
                r.errors.push(l);
            }
        }
        let q = match status {
            Status::Over => {
                let game = g.game.clone();
                r.end = PLAYED.into();
                r.detail = g.text(&game, "getWinner");
                break;
            }
            Status::Deserted => {
                r.end = live::DESERTED.into();
                break;
            }
            Status::Failed(e) | Status::Late(e) => {
                r.end = format!("failed: {}", e.lines().next().unwrap_or(""));
                r.detail = e;
                break;
            }
            Status::Asking(q) => q,
        };
        let game = g.game.clone();
        r.turns = g.call(&game, "getTurnNum", &[]).ok().map_or(0, |v| if let V::Int(n) = v { n } else { 0 });
        if r.turns > turns || std::time::Instant::now() > until {
            r.end = if r.turns > turns { TURNS } else { TIME }.into();
            break;
        }
        let a = match pilots.entry(q.player).or_insert_with(|| Autopilot::new(seed ^ (q.player as u64) << 32)).answer(&mut g, &q) {
            Ok(a) => a,
            Err(e) => {
                r.detail = format!("on {} {:?}: {}", q.kind, q.text, g.vm.describe(&e));
                r.end = format!("autopilot: {}", g.vm.describe(&e).lines().next().unwrap_or(""));
                break;
            }
        };
        if say.trace {
            println!("  ? {} {} -> {a:?}", q.kind, convoke_engine::see::plain(&q.text));
        }
        r.answers += 1;
        g.rest();
        status = g.answer(a);
    }
    r.time = start.elapsed();
    r.pages = g.vm.heap.pages();
    r.profile = g.vm.profile_text();
    if profile {
        g.vm.gc();
        r.profile += &g.vm.live_text();
    }
    if say.weigh {
        let mut at = std::time::Instant::now();
        let mut lap = || std::mem::replace(&mut at, std::time::Instant::now()).elapsed().as_secs_f64() * 1e3;
        g.rest();
        let rest = lap();
        g.sleep();
        let (sleep, kept) = (lap(), g.vm.heap.slept() / 1024);
        g.wake();
        r.profile += &format!("resting took {rest:.1} ms, sleeping {sleep:.1} ms, waking {:.1} ms; {kept} KB while asleep\n", lap());
        r.profile += &g.vm.weigh();
    }
    r
}

/// Plays many games at once and groups how they ended.
fn games(args: &[String]) {
    let f = Flags::decks(args, &["--games", "--turns", "--threads", "--secs", "--errors"], &[]);
    let start = std::time::Instant::now();
    let prog = Program::new(&roots());
    prog.take_notes();
    let (n, first, turns, threads) = (f.some("--games", 24), f.num("--seed", 1), f.num("--turns", 200) as i32, f.some("--threads", 6));
    let until = start + Duration::from_secs(f.num("--secs", 50));
    let fixed = if f.has("--random") { None } else { Some(f.seats()) };
    let next = AtomicUsize::new(0);
    let all = std::sync::Mutex::new(vec![]);
    std::thread::scope(|s| {
        for _ in 0..threads {
            std::thread::Builder::new()
                .stack_size(1 << 30)
                .spawn_scoped(s, || loop {
                    let seed = first + next.fetch_add(1, Ordering::Relaxed) as u64;
                    if seed >= first + n || std::time::Instant::now() > until {
                        break;
                    }
                    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let random;
                        let seats = match &fixed {
                            Some(s) => s,
                            None => {
                                random = game::random_seats(&prog, 4, seed);
                                &random
                            }
                        };
                        run_game(&prog, seats, seed, turns, until, false, false)
                    }));
                    let r = r.unwrap_or_else(|e| Report { end: panicked(e), ..Default::default() });
                    all.lock().unwrap().push((seed, r));
                })
                .unwrap();
        }
    });
    let all = all.into_inner().unwrap();
    let mut by: BTreeMap<&str, Vec<&(u64, Report)>> = BTreeMap::new();
    for r in &all {
        by.entry(&r.1.end).or_default().push(r);
    }
    let mut by: Vec<_> = by.into_iter().collect();
    by.sort_by_key(|b| std::cmp::Reverse(b.1.len()));
    for (end, who) in &by {
        let seeds: Vec<String> = who.iter().take(12).map(|r| format!("{}@{}", r.0, r.1.turns)).collect();
        println!("\n{:4}  {end}   (seed@turn {})", who.len(), seeds.join(" "));
        if *end != PLAYED {
            println!("      {}", who[0].1.detail.lines().skip(1).take(7).collect::<Vec<_>>().join("\n      "));
        }
    }
    let mut errors: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    // They differ from game to game.
    let ids = regex::Regex::new(r"\[[0-9a-f]{3}\]|[0-9a-f]{8}-[0-9a-f-]+").unwrap();
    for (seed, r) in &all {
        for e in &r.errors {
            let e = ids.replace_all(e.lines().take(5).collect::<Vec<_>>().join("\n").as_str(), "#").into_owned();
            errors.entry(e).or_insert((0, *seed)).0 += 1;
        }
    }
    let mut errors: Vec<_> = errors.into_iter().collect();
    errors.sort_by_key(|e| std::cmp::Reverse(e.1 .0));
    println!("\n{} kinds of error logged by the game", errors.len());
    for (e, (n, seed)) in errors.iter().take(f.num("--errors", 25) as usize) {
        println!("{n:5} (seed {seed}) {}", e.chars().take(500).collect::<String>());
    }
    for n in prog.noted().iter().take(20) {
        println!("note: {n}");
    }
    let sum = |g: fn(&Report) -> u64| all.iter().map(|r| g(&r.1)).sum::<u64>();
    let answers = sum(|r| r.answers as u64);
    let each = if answers == 0 { String::new() } else { format!(", {:.2} ms an answer", all.iter().map(|r| r.1.time.as_secs_f64()).sum::<f64>() * 1000.0 / answers as f64) };
    println!("\n{} games, {} turns, {answers} answers, {}M calls{each}, {:.1?}", all.len(), sum(|r| r.turns as u64), sum(|r| r.ops) / 1_000_000, start.elapsed());
    std::process::exit((!all.iter().any(|r| r.1.was_played()) || all.iter().any(|r| r.1.went_wrong())) as i32);
}

/// Runs XMage's own tests and groups what fails. It ends well only if there was something to run, all of it
/// was reached, and nothing failed but what `--known` lists or, without that, what `suite::not_ours` names.
fn test(args: &[String]) {
    let f = Flags::new(args, &["--part", "--known", "--out", "--again", "--threads", "--secs", "--each", "--groups", "--lines", "--notes"], &[]);
    let start = std::time::Instant::now();
    let until = start + Duration::from_secs(f.num("--secs", 55));
    let known = f.text("--known").map(|p| read(&p));
    let out = f.text("--out").inspect(|p| writable(p));
    let prog = Program::new(&game::test_roots(&sources().unwrap_or_else(|e| stop(&e))));
    prog.take_notes();
    let (mut cases, unread) = deep(|| suite::cases(&prog, |n| f.names.is_empty() || f.names.iter().any(|p| n.contains(p.as_str()))));
    let found = cases.len();
    cases.retain(|c| !c.ignored);
    let ignored = found - cases.len();
    // Only those that failed in a run whose results were kept with --out.
    if let Some(old) = f.text("--again") {
        let old = read(&old);
        let failed: std::collections::HashSet<&str> = old.lines().filter(|l| l.starts_with("FAILED")).filter_map(|l| l.split('\t').nth(1)).collect();
        cases.retain(|c| failed.contains(c.title(&prog).as_str()));
    }
    if let Some(part) = f.text("--part") {
        let of = part.split_once('/').and_then(|(i, n)| Some((i.parse().ok()?, n.parse().ok()?)));
        let Some((i, n)) = of.filter(|(i, n)| (1..=*n).contains(i)) else { stop(&format!("--part is as in 1/8, and not {part:?}")) };
        cases = cases.into_iter().enumerate().filter(|c| c.0 % n == i - 1).map(|c| c.1).collect();
    }
    println!("{} tests to run, {ignored} switched off by XMage, found in {:.1?}", cases.len(), start.elapsed());
    let next = AtomicUsize::new(0);
    let all = std::sync::Mutex::new(vec![]);
    let running: Arc<std::sync::Mutex<Vec<String>>> = Default::default();
    // Every test stops itself in time. If one does not, that is a mistake here, so say which.
    let seen = running.clone();
    std::thread::spawn(move || {
        std::thread::sleep((until + Duration::from_secs(20)).saturating_duration_since(std::time::Instant::now()));
        println!("these do not stop: {}", seen.lock().unwrap().join(", "));
        std::process::exit(3);
    });
    let (each, say) = (Duration::from_secs(f.num("--each", 20)), talk());
    std::thread::scope(|s| {
        for _ in 0..f.some("--threads", 8) {
            std::thread::Builder::new()
                .stack_size(1 << 30)
                .spawn_scoped(s, || {
                    while let Some(c) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if std::time::Instant::now() > until {
                            break;
                        }
                        let title = c.title(&prog);
                        if say.trace {
                            println!("  {title}");
                        }
                        running.lock().unwrap().push(title.clone());
                        let limit = until.min(std::time::Instant::now() + each);
                        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| suite::run(&prog, c, limit)));
                        let r = r.unwrap_or_else(|e| suite::Outcome { failed: Some(panicked(e)), late: false, time: Duration::ZERO });
                        running.lock().unwrap().retain(|x| *x != title);
                        // Cut short by the end of the whole run, so it says nothing.
                        if limit < until || !r.late {
                            all.lock().unwrap().push((title, r));
                        }
                    }
                })
                .unwrap();
        }
    });
    let mut all = all.into_inner().unwrap();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    let digits = regex::Regex::new(r"\[[0-9a-f]{3}\]|[0-9a-f]{8}-[0-9a-f-]+|\d+").unwrap();
    let mut by: BTreeMap<String, Vec<&(String, suite::Outcome)>> = BTreeMap::new();
    let mut theirs: BTreeMap<&str, usize> = BTreeMap::new();
    for r in &all {
        if let Some(f) = &r.1.failed {
            if let Some(what) = suite::not_ours(&r.0) {
                *theirs.entry(what).or_default() += 1;
                continue;
            }
            by.entry(digits.replace_all(f.lines().next().unwrap_or(""), "#").chars().take(110).collect()).or_default().push(r);
        }
    }
    let mut by: Vec<_> = by.into_iter().collect();
    by.sort_by_key(|b| std::cmp::Reverse(b.1.len()));
    for (_, who) in by.iter().take(f.num("--groups", 40) as usize) {
        let mut l = who[0].1.failed.as_deref().unwrap().lines();
        println!("\n{:4}  {}", who.len(), l.next().unwrap_or("").chars().take(260).collect::<String>());
        println!("      in {}", who.iter().take(3).map(|w| w.0.as_str()).collect::<Vec<_>>().join(", "));
        l.take(f.num("--lines", 5) as usize).for_each(|l| println!("      {}", l.chars().take(200).collect::<String>()));
    }
    for n in prog.noted().iter().take(f.num("--notes", 15) as usize) {
        println!("note: {n}");
    }
    let mut slow: Vec<_> = all.iter().collect();
    slow.sort_by_key(|r| std::cmp::Reverse(r.1.time));
    println!("\nslowest: {}", slow.iter().take(5).map(|r| format!("{} {:.1?}", r.0, r.1.time)).collect::<Vec<_>>().join(", "));
    let ok = all.iter().filter(|r| r.1.failed.is_none()).count();
    let time: Duration = all.iter().map(|r| r.1.time).sum();
    let not_ours: usize = theirs.values().sum();
    if not_ours > 0 {
        println!("{not_ours} failed that test what this server does not have: {}", theirs.iter().map(|(w, n)| format!("{w} ({n})")).collect::<Vec<_>>().join(", "));
    }
    println!("{} other tests failed", all.len() - ok - not_ours);
    let known: Option<std::collections::HashSet<&str>> = known.as_ref().map(|k| k.lines().filter_map(|l| l.split('\t').next()).collect());
    // A list of those that may fail has them all.
    let may = |title: &str| known.as_ref().map_or_else(|| suite::not_ours(title).is_some(), |k| k.contains(title));
    let new: Vec<&str> = all.iter().filter(|r| r.1.failed.is_some() && !may(&r.0)).map(|r| r.0.as_str()).collect();
    if known.is_some() && !new.is_empty() {
        println!("not known to fail: {}", new.join(", "));
    }
    let left = cases.len() - all.len();
    println!(
        "{ok} of {} passed ({:.1}%), {left} not reached, {:.0} ms each, {:.1?}",
        all.len(), ok as f64 * 100.0 / all.len().max(1) as f64, time.as_secs_f64() * 1000.0 / all.len().max(1) as f64, start.elapsed()
    );
    if left > 0 {
        println!("--secs gives it longer");
    }
    if !unread.is_empty() {
        println!("no Java that this engine can read, so nobody knows what tests are in there: {}", unread.join(", "));
    }
    if let Some(out) = out {
        let lines: Vec<String> = all.iter().map(|(n, r)| format!("{}\t{n}\t{}", if r.failed.is_none() { "ok" } else { "FAILED" }, r.failed.as_deref().unwrap_or("").replace('\n', "\\n"))).collect();
        write(&out, &(lines.join("\n") + "\n"));
    }
    std::process::exit((!new.is_empty() || !unread.is_empty() || left > 0 || all.is_empty()) as i32);
}

/// Compiles whole packages at once and groups what the machine does not know.
fn check(args: &[String]) {
    let wanted = Flags::new(args, &[], &[]).names;
    let start = std::time::Instant::now();
    let prog = Program::new(&roots());
    prog.take_notes();
    let n = deep(|| prog.compile_all(|c| wanted.is_empty() || wanted.iter().any(|a| c.starts_with(a.as_str()))));
    let mut by: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for n in &prog.noted() {
        let (at, why) = n.trim_start_matches("cannot compile ").split_once(": ").unwrap_or(("", n));
        by.entry(why.split(", line").next().unwrap().into()).or_default().push(at.into());
    }
    let mut by: Vec<_> = by.into_iter().collect();
    by.sort_by_key(|b| std::cmp::Reverse(b.1.len()));
    for (why, who) in by.iter().take(80) {
        println!("{:5}  {why}   {}", who.len(), who.iter().take(3).cloned().collect::<Vec<_>>().join(", "));
    }
    println!("{n} methods, {} kinds of problem, {:?}", by.len(), start.elapsed());
}
