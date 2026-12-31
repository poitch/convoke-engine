//! What the command line and the environment say. What makes no sense is refused: an engine that does
//! something else than it was told looks just like one that does as it was told.
use std::env::VarError;
use std::fmt::Display;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::str::FromStr;

type Res<T> = Result<T, String>;

pub struct Flags<'a>(&'a [String]);
impl Flags<'_> {
    /// `with` are the flags that something follows, and `alone` the others. There may be nothing else.
    pub fn new<'a>(args: &'a [String], with: &[&str], alone: &[&str]) -> Res<Flags<'a>> {
        let mut all = args.iter();
        while let Some(a) = all.next() {
            if with.contains(&a.as_str()) {
                if all.next().is_none_or(|v| v.is_empty() || v.starts_with("--")) {
                    return Err(format!("{a} needs something after it"));
                }
            } else if !alone.contains(&a.as_str()) {
                return Err(format!("{a:?} means nothing here"));
            }
            if all.clone().any(|b| a == b) {
                return Err(format!("{a} is there twice"));
            }
        }
        Ok(Flags(args))
    }
    pub fn has(&self, flag: &str) -> bool {
        self.0.iter().any(|a| a == flag)
    }
    /// What the flag says, or else the setting of this name, if there is one.
    pub fn text(&self, flag: &str, or: &str) -> Res<Option<String>> {
        match self.0.iter().position(|a| a == flag) {
            Some(i) => Ok(self.0.get(i + 1).cloned()),
            None if or.is_empty() => Ok(None),
            None => setting(or),
        }
    }
    /// The same if it has to be a number.
    pub fn number<T: FromStr<Err: Display>>(&self, flag: &str, or: &str) -> Res<Option<T>> {
        let name = if self.has(flag) { flag } else { or };
        self.text(flag, or)?.map(|t| t.parse().map_err(|e| format!("{name} cannot be {t:?}: {e}"))).transpose()
    }
}

/// What the environment says about this. One that is there and empty says nothing: that is how Docker
/// Compose passes on what was not set.
pub fn setting(name: &str) -> Res<Option<String>> {
    said(name, std::env::var(name))
}
fn said(name: &str, it: Result<String, VarError>) -> Res<Option<String>> {
    match it {
        Ok(v) => Ok(Some(v).filter(|v| !v.is_empty())),
        Err(VarError::NotPresent) => Ok(None),
        // A key nobody can read must not leave the door open.
        Err(VarError::NotUnicode(_)) => Err(format!("{name} has something in it that is no text (UTF-8)")),
    }
}
/// Whether a setting is on.
pub fn is_on(name: &str, it: Option<&str>) -> Res<bool> {
    match it {
        None | Some("0") => Ok(false),
        Some("1") => Ok(true),
        Some(v) => Err(format!("{name} is 1 or 0, and not {v:?}")),
    }
}

/// The key that hosts say, and whether players may come without it. Without a key everybody is a host.
pub fn keys(key: Option<String>, players: Option<&str>) -> Res<(Option<String>, bool)> {
    let players = is_on("ENGINE_PLAYERS", players)?;
    if players && key.is_none() {
        return Err("with ENGINE_PLAYERS=1 set ENGINE_KEY too: without it, whoever comes to play may do all that you may".into());
    }
    Ok((key, players))
}
/// The addresses of engines, with commas or spaces between them.
pub fn engines(said: &[String]) -> Res<Vec<String>> {
    let mut all: Vec<String> = vec![];
    for part in said.iter().flat_map(|s| s.split(',')) {
        if part.trim().is_empty() {
            return Err("one of the engines' addresses is empty".into());
        }
        for a in part.split_whitespace() {
            // One of version 6 is a number in brackets. No name has any of these in it.
            let port = match a.parse::<std::net::SocketAddr>() {
                Ok(a) => a.port(),
                Err(_) => a.rsplit_once(':').filter(|(host, _)| !host.is_empty() && !host.contains([':', '/', '[', ']'])).and_then(|x| x.1.parse().ok()).unwrap_or(0),
            };
            if port == 0 {
                return Err(format!("{a:?} is not the address of an engine, as in east.lan:17200"));
            }
            if all.iter().any(|b| a == b) {
                return Err(format!("{a} is there twice"));
            }
            all.push(a.into());
        }
    }
    Ok(all)
}

/// What an engine is told that is to find mistakes in itself.
#[derive(Default)]
pub struct Trials {
    /// CHECK=1: runs the Java behind each shortcut as well.
    pub check: bool,
    /// STRESS=n: packs a game away whenever it waits.
    pub stress: usize,
    /// TRIP=1: two answers bring it down. See `live::trips`.
    pub trip: bool,
}
pub fn trials() -> Res<Trials> {
    let on = |name| is_on(name, setting(name)?.as_deref());
    Ok(Trials { check: on("CHECK")?, stress: Flags(&[]).number("", "STRESS")?.unwrap_or(0), trip: on("TRIP")? })
}

/// What a command that tests things is to say besides.
#[derive(Default)]
pub struct Talk {
    /// TRACE=1: what it is at, and what everybody is asked and answers.
    pub trace: bool,
    /// LOG=1: the log of each game.
    pub log: bool,
    /// ASKED=1, for reading along with `replay`, and MARKS=1, for comparing two runs of it.
    pub asked: bool,
    pub marks: bool,
    /// WEIGH=1: what the memory goes on.
    pub weigh: bool,
}
pub fn talk() -> Res<Talk> {
    let on = |name| is_on(name, setting(name)?.as_deref());
    Ok(Talk { trace: on("TRACE")?, log: on("LOG")?, asked: on("ASKED")?, marks: on("MARKS")?, weigh: on("WEIGH")? })
}
/// A path that the environment names, which need not be text. An empty one says nothing here either.
pub fn path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Where this machine finds what listens on that address and port.
pub fn near(host: &str, port: u16) -> String {
    match host.parse() {
        Ok(ip) => SocketAddr::new(match ip {
            IpAddr::V4(Ipv4Addr::UNSPECIFIED) => Ipv4Addr::LOCALHOST.into(),
            IpAddr::V6(Ipv6Addr::UNSPECIFIED) => Ipv6Addr::LOCALHOST.into(),
            ip => ip,
        }, port).to_string(),
        Err(_) => format!("{host}:{port}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::num::NonZeroUsize;

    #[test]
    fn engines_have_addresses() {
        let all = |said: &[&str]| engines(&said.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let two = Ok(vec!["east.lan:17200".to_string(), "[::1]:17201".into()]);
        for said in [&["east.lan:17200", "[::1]:17201"][..], &["east.lan:17200,[::1]:17201"], &["east.lan:17200, [::1]:17201"], &["east.lan:17200 [::1]:17201"]] {
            assert_eq!(all(said), two, "{said:?}");
        }
        assert_eq!(all(&[]), Ok(vec![]));
        for said in ["", " ", ",west:1", "east:1,,west:1", "east.lan", "east:", ":17200", "east:0", "east:70000", "::1:17200", "[::1:17200", "[east]:17200", "[::1]:0", "http://east:17200", "east/x:17200", "east:1 east:1"] {
            assert!(all(&[said]).is_err(), "{said:?}");
        }
        assert!(all(&["", "west:17200"]).is_err());
    }

    #[test]
    fn players_only_come_without_a_key_where_there_is_one() {
        let key = || Some("the key".to_string());
        assert_eq!((keys(key(), Some("1")), keys(key(), None), keys(None, Some("0"))), (Ok((key(), true)), Ok((key(), false)), Ok((None, false))));
        assert!(keys(None, Some("1")).is_err() && keys(key(), Some("yes")).is_err());
    }

    #[test]
    fn a_flag_that_makes_no_sense_is_refused() {
        let args = |line: &str| line.split_whitespace().map(String::from).collect::<Vec<_>>();
        let read = |line: &str| Flags::new(&args(line), &["--port", "--diary"], &["--keep"]).map(|_| ());
        for fine in ["", "--keep", "--port 1 --keep --diary d"] {
            assert_eq!(read(fine), Ok(()), "{fine}");
        }
        for wrong in ["--diary", "--diary --keep", "--keep d", "--prot 1", "d", "--port=1", "--port 1 --port 2", "--keep --port 1 --keep"] {
            assert!(read(wrong).is_err(), "{wrong}");
        }
        assert!(Flags::new(&["--diary".into(), "".into()], &["--diary"], &[]).is_err());

        let all = args("--port 65535 --more 65536 --none 0 --word four --keep");
        let f = Flags::new(&all, &["--port", "--more", "--none", "--word"], &["--keep"]).unwrap();
        assert_eq!((f.has("--keep"), f.has("--left"), f.text("--word", ""), f.text("--left", "")), (true, false, Ok(Some("four".into())), Ok(None)));
        assert_eq!((f.number("--port", ""), f.number::<u16>("--left", "")), (Ok(Some(65535u16)), Ok(None)));
        // It says which flag that is.
        assert!(f.number::<u16>("--more", "").unwrap_err().starts_with("--more cannot be \"65536\""));
        assert!(f.number::<NonZeroUsize>("--none", "").is_err() && f.number::<u64>("--none", "") == Ok(Some(0)));
        assert!(f.number::<u64>("--word", "").is_err());
    }

    #[test]
    fn a_setting_that_nobody_can_read_is_not_taken_for_none() {
        assert_eq!(said("KEY", Ok("k".into())), Ok(Some("k".into())));
        assert_eq!((said("KEY", Ok("".into())), said("KEY", Err(VarError::NotPresent))), (Ok(None), Ok(None)));
        assert!(said("KEY", Err(VarError::NotUnicode("k".into()))).unwrap_err().starts_with("KEY "));
        assert_eq!([None, Some("0"), Some("1")].map(|v| is_on("ON", v)), [Ok(false), Ok(false), Ok(true)]);
        assert!(["yes", "true", "2"].iter().all(|v| is_on("ON", Some(v)).is_err()));
    }

    #[test]
    fn a_server_is_asked_where_it_listens() {
        let all = [("0.0.0.0", "127.0.0.1:7"), ("::", "[::1]:7"), ("192.168.1.5", "192.168.1.5:7"), ("::1", "[::1]:7"), ("engine", "engine:7")];
        all.iter().for_each(|(host, at)| assert_eq!(near(host, 7), *at));
    }
}
