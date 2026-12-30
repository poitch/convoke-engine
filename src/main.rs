use convoke_engine::flags::{self, setting, Flags};
use convoke_engine::game;
use convoke_engine::ids;
use convoke_engine::router;
use convoke_engine::server;
use convoke_engine::vm::program::Program;
use convoke_engine::wire;
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::time::Duration;

fn checkout() -> PathBuf {
    std::env::var_os("XMAGE_SRC").filter(|v| !v.is_empty()).map_or("xmage".into(), PathBuf::from)
}
fn roots() -> Vec<PathBuf> {
    game::roots(&checkout())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("serve") => done(serve(&args[1..])),
        Some("route") => done(route(&args[1..])),
        Some("status") => done(ask(&args[1..], &[], |_| serde_json::json!({"op": "status"}))),
        Some("drain") => done(ask(&args[1..], &["--undo"], |f| serde_json::json!({"op": "drain", "on": !f.has("--undo")}))),
        _ => {
            eprintln!("usage: convoke-engine serve [--port n] [--threads n] [--sleep secs] [--name name] [--diary dir [--keep]] | route <host:port>... [--port n] [--wait secs] | status [--at host:port] | drain [--at host:port] [--undo]");
            std::process::exit(2);
        }
    }
}

/// Hosts games for whatever speaks one of its two protocols.
fn serve(args: &[String]) -> Result<(), String> {
    let f = Flags::new(args, &["--port", "--threads", "--sleep", "--name", "--diary"], &["--keep"])?;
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
    flags::trials()?;
    config.key = setting("ENGINE_KEY")?;
    config.players = flags::is_on("ENGINE_PLAYERS", setting("ENGINE_PLAYERS")?.as_deref())?;
    if config.players && config.key.is_none() {
        return Err("with ENGINE_PLAYERS=1 set ENGINE_KEY too: without it, whoever comes to play may do all that you may".into());
    }
    config.diary = f.text("--diary", "ENGINE_DIARY")?.map(PathBuf::from);
    config.keep = f.has("--keep");
    if config.keep && config.diary.is_none() {
        return Err("--keep is about diaries, and none are written without --diary or ENGINE_DIARY".into());
    }
    let place = place(&f)?;
    let start = std::time::Instant::now();
    let prog = Program::new(&roots());
    // All that every game reads, while there is nothing else to do.
    prog.data.facts();
    let cards = prog.data.cards().by_name.len();
    if cards == 0 || prog.data.tokens().all.is_empty() {
        return Err(format!("no {} found; set XMAGE_SRC to a checkout of XMage's sources", if cards == 0 { "cards" } else { "tokens" }));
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
fn place(f: &Flags) -> Result<(String, u16), String> {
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
    let f = Flags::new(&args[to.len()..], &["--port", "--wait"], &[])?;
    if to.is_empty() {
        to = setting("ENGINES")?.unwrap_or_default().split([',', ' ']).filter(|a| !a.is_empty()).map(String::from).collect();
    }
    if to.is_empty() {
        return Err("name the engines: convoke-engine route <host:port>...".into());
    }
    let wait = f.number("--wait", "")?.unwrap_or(600);
    let key = setting("ENGINE_KEY")?;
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

/// Asks a running server something, and prints what it says. Fails if it does not answer, so that
/// `status` serves as a health check.
fn ask(args: &[String], alone: &[&str], what: impl FnOnce(&Flags) -> serde_json::Value) -> Result<(), String> {
    let f = Flags::new(args, &["--at"], alone)?;
    let at = match f.text("--at", "")? {
        Some(at) => at,
        None => place(&f).map(|(host, port)| flags::near(&host, port))?,
    };
    println!("{}", serde_json::to_string_pretty(&wire::ask(&at, what(&f))?).unwrap());
    Ok(())
}
