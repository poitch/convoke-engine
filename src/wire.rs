//! The other end of the wire: a connection to an engine, or to a router in front of some.
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

type Res<T> = Result<T, String>;

/// Connects, or gives up soon: a machine that is off does not even refuse.
pub fn dial(addr: &str) -> std::io::Result<TcpStream> {
    let mut why = std::io::Error::other("no such address");
    for a in addr.to_socket_addrs()? {
        match TcpStream::connect_timeout(&a, Duration::from_secs(2)) {
            Ok(s) => return s.set_nodelay(true).map(|_| s),
            Err(e) => why = e,
        }
    }
    Err(why)
}
/// What the environment says about this. One that is there and empty says nothing: that is how Docker
/// Compose passes on what was not set.
pub fn setting(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}
/// Connects by the old protocol and says the key first, if the environment has one. That request has
/// the number 0.
pub fn dial_in(addr: &str) -> std::io::Result<TcpStream> {
    let mut s = dial(addr)?;
    if let Some(key) = setting("ENGINE_KEY") {
        let mut first = hello(Some(&key), true);
        first["id"] = json!(0);
        s.write_all(format!("{first}\n").as_bytes())?;
    }
    Ok(s)
}
/// What a connection may start with.
pub fn hello(key: Option<&str>, events: bool) -> Value {
    json!({"op": "hello", "key": key, "events": events})
}

/// One connection, as convoke's game server holds one.
pub struct Wire {
    out: TcpStream,
    from: BufReader<TcpStream>,
    line: String,
    sent: u64,
    /// Events not looked at yet.
    pub events: VecDeque<Value>,
}

impl Wire {
    /// The key, where the engine wants one, is taken from the environment.
    pub fn open(addr: &str) -> Res<Wire> {
        Wire::with(addr, setting("ENGINE_KEY").as_deref(), true)
    }
    /// Without `events` it only hears the answers to what it asks.
    pub fn with(addr: &str, key: Option<&str>, events: bool) -> Res<Wire> {
        let out = dial(addr).map_err(|e| format!("cannot connect to {addr}: {e}"))?;
        out.set_read_timeout(Some(Duration::from_millis(100))).map_err(|e| e.to_string())?;
        let from = BufReader::with_capacity(1 << 20, out.try_clone().map_err(|e| e.to_string())?);
        let mut w = Wire { out, from, line: String::new(), sent: 0, events: VecDeque::new() };
        if key.is_some() || !events {
            w.ask(hello(key, events))?;
        }
        Ok(w)
    }
    pub fn read(&mut self, until: Instant) -> Res<Option<Value>> {
        while Instant::now() < until {
            match self.from.read_line(&mut self.line) {
                Ok(0) => return Err("the server closed the connection".into()),
                Ok(_) if self.line.ends_with('\n') => {
                    let v = serde_json::from_str(&self.line).map_err(|e| format!("not JSON: {e}"));
                    self.line.clear();
                    return v.map(Some);
                }
                Ok(_) => {}
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        Ok(None)
    }
    /// What came while something else was waited for, and then whatever comes.
    pub fn next(&mut self, until: Instant) -> Res<Option<Value>> {
        match self.events.pop_front() {
            Some(e) => Ok(Some(e)),
            None => self.read(until),
        }
    }
    /// Sends a request and does not wait for its reply, which has this number.
    pub fn tell(&mut self, mut v: Value) -> Res<u64> {
        self.sent += 1;
        v["id"] = json!(self.sent);
        self.out.write_all(format!("{v}\n").as_bytes()).map_err(|e| e.to_string())?;
        Ok(self.sent)
    }
    pub fn ask(&mut self, v: Value) -> Res<Value> {
        self.ask_for(v, 20)
    }
    /// Gives up after so many seconds.
    pub fn ask_for(&mut self, v: Value, secs: u64) -> Res<Value> {
        self.tell(v.clone())?;
        let until = Instant::now() + Duration::from_secs(secs);
        while let Some(r) = self.read(until)? {
            if r["id"].as_u64() == Some(self.sent) {
                return refusal(&r).map_or(Ok(r["result"].clone()), |e| Err(format!("{}: {e}", v["op"])));
            }
            self.events.push_back(r);
        }
        Err(format!("no reply to {}", v["op"]))
    }
    /// The next event this accepts, leaving out those before it.
    pub fn event(&mut self, what: &str, secs: u64, mut is: impl FnMut(&Value) -> bool) -> Res<Value> {
        let until = Instant::now() + Duration::from_secs(secs);
        loop {
            let e = self.next(until)?.ok_or_else(|| format!("waited {secs} s for {what}"))?;
            if is(&e) {
                return Ok(e);
            }
        }
    }
}

/// Why this reply refuses what was asked, if it does. Some say so in a result, and a table names the cards
/// of a deck that it does not know. When a deck is only looked up, those are what was asked for.
pub fn refusal(reply: &Value) -> Option<String> {
    let r = &reply["result"];
    if let Some(why) = reply["error"].as_str().or(r["error"].as_str()) {
        return Some(why.into());
    }
    let missing = &r["unresolved"];
    (r["joined"] == false).then(|| if missing.is_null() { "not let in".into() } else { format!("unknown cards: {missing}") })
}

/// Asks a server one thing that needs no login.
pub fn ask(addr: &str, op: Value) -> Res<Value> {
    Wire::with(addr, setting("ENGINE_KEY").as_deref(), false)?.ask(op)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_says_in_several_ways_that_it_refuses() {
        let why = |reply: Value| refusal(&reply);
        assert_eq!(why(json!({"ok": false, "error": "no such table"})), Some("no such table".into()));
        assert_eq!(why(json!({"ok": true, "result": {"done": false, "error": "closed"}})), Some("closed".into()));
        assert_eq!(why(json!({"ok": true, "result": {"joined": false, "unresolved": ["Sol Rink"]}})), Some("unknown cards: [\"Sol Rink\"]".into()));
        assert_eq!(why(json!({"ok": true, "result": {"joined": false}})), Some("not let in".into()));
        // A deck that is only looked up is read all the same.
        for fine in [json!({"joined": true}), json!({"deck": {}, "unresolved": ["Sol Rink"]}), json!({"over": false}), Value::Null] {
            assert_eq!(why(json!({"ok": true, "result": fine})), None);
        }
    }
}
