use convoke_engine::game;
use convoke_engine::ids;
use convoke_engine::server;
use convoke_engine::vm::program::Program;
use convoke_engine::wire::{self, setting};
use std::path::PathBuf;

fn checkout() -> PathBuf {
    std::env::var_os("XMAGE_SRC").map_or("xmage".into(), PathBuf::from)
}
fn roots() -> Vec<PathBuf> {
    game::roots(&checkout())
}

/// Runs this where Java calls can nest deeply, which they do on the machine's own stack.
fn deep<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| std::thread::Builder::new().stack_size(1 << 30).spawn_scoped(s, work).unwrap().join()).unwrap_or_else(|_| std::process::exit(101))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("serve") => serve(&args[1..]),
        Some("status") => ask(&args[1..], serde_json::json!({"op": "status"})),
        Some("drain") => ask(&args[1..], serde_json::json!({"op": "drain", "on": !Flags(&args).has("--undo")})),
        _ => {
            eprintln!("usage: convoke-engine serve [--port n] [--threads n] [--sleep secs] [--name name] [--diary dir [--keep]] | status [--at host:port] | drain [--at host:port] [--undo]");
            std::process::exit(2);
        }
    }
}

/// Hosts games for whatever speaks one of its two protocols.
fn serve(args: &[String]) {
    let f = Flags(args);
    let mut config = server::Config::default();
    config.threads = f.num("--threads", config.threads as u64) as usize;
    config.sleep = std::time::Duration::from_secs(f.num("--sleep", config.sleep.as_secs()));
    config.name = f.text("--name").cloned().or(setting("ENGINE_NAME")).unwrap_or_default();
    if !config.name.is_empty() && !ids::is_name(&config.name) {
        stop("an engine's name is up to 32 letters, digits, dashes and underscores");
    }
    config.key = setting("ENGINE_KEY");
    config.players = setting("ENGINE_PLAYERS").is_some_and(|p| p == "1");
    if config.players && config.key.is_none() {
        stop("with ENGINE_PLAYERS=1 set ENGINE_KEY too: without it, whoever comes to play may do all that you may");
    }
    config.diary = f.text("--diary").cloned().or(setting("ENGINE_DIARY")).map(PathBuf::from);
    config.keep = f.has("--keep");
    let start = std::time::Instant::now();
    let prog = Program::new(&roots());
    let cards = deep(|| {
        prog.data.facts();
        prog.data.cards().by_name.len()
    });
    if cards == 0 {
        stop("no cards found; set XMAGE_SRC to a checkout of XMage's sources")
    }
    let (on, at) = listen(&f);
    let (name, threads) = (config.name.clone(), config.threads);
    let s = server::Server::new(prog, config).unwrap_or_else(|e| stop(&e));
    println!("[engine] {cards} cards read in {:.1?}; {} is listening on {at} with {threads} threads", start.elapsed(), ids::called(&name));
    match s.returning() {
        0 => {}
        n => println!("[engine] {n} games were on when the last server went down, and are coming back"),
    }
    s.listen(on);
}
/// Listens where the flags or the environment say.
fn listen(f: &Flags) -> (std::net::TcpListener, String) {
    let port = f.num("--port", setting("BRIDGE_PORT").and_then(|p| p.parse().ok()).unwrap_or(17200)) as u16;
    // Only this machine is let in unless told otherwise.
    let host = setting("BRIDGE_HOST").unwrap_or("127.0.0.1".into());
    let on = std::net::TcpListener::bind((host.as_str(), port)).unwrap_or_else(|e| stop(&format!("cannot listen on {host}:{port}: {e}")));
    if setting("ENGINE_KEY").is_none() && on.local_addr().is_ok_and(|a| !a.ip().is_loopback()) {
        eprintln!("[engine] other machines can reach {host}:{port} and there is no ENGINE_KEY, so whoever does may start, see and stop every game");
    }
    (on, format!("{host}:{port}"))
}
fn stop(why: &str) -> ! {
    eprintln!("{why}");
    std::process::exit(1)
}

/// Asks a running server something, and prints what it says. Fails if it does not answer, so that
/// `status` serves as a health check.
fn ask(args: &[String], what: serde_json::Value) {
    let at = Flags(args).text("--at").cloned().unwrap_or_else(|| format!("127.0.0.1:{}", setting("BRIDGE_PORT").unwrap_or("17200".into())));
    match wire::ask(&at, what) {
        Ok(v) => println!("{}", serde_json::to_string_pretty(&v).unwrap()),
        Err(e) => stop(&e),
    }
}

struct Flags<'a>(&'a [String]);
impl Flags<'_> {
    fn num(&self, n: &str, or: u64) -> u64 {
        self.0.iter().position(|a| a == n).and_then(|i| self.0.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(or)
    }
    fn has(&self, n: &str) -> bool {
        self.0.iter().any(|a| a == n)
    }
    fn text(&self, n: &str) -> Option<&String> {
        self.0.iter().position(|a| a == n).and_then(|i| self.0.get(i + 1))
    }
}
