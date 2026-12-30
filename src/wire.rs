//! The other end of the wire: a connection to an engine, or to a router in front of some.
use crate::flags::setting;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

type Res<T> = Result<T, String>;

/// How long one try to read goes on, after which it is seen whether there is still time.
const PATIENCE: Duration = Duration::from_millis(100);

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

/// What a connection may start with.
pub fn hello(key: Option<&str>, events: bool) -> Value {
    json!({"op": "hello", "key": key, "events": events})
}

/// The end of a connection that sends requests, each with the next number.
pub struct Sender {
    out: TcpStream,
    sent: u64,
}
impl Sender {
    /// Sends a request and does not wait for its reply, which has this number.
    pub fn tell(&mut self, mut v: Value) -> Res<u64> {
        self.sent += 1;
        v["id"] = json!(self.sent);
        self.out.write_all(format!("{v}\n").as_bytes()).map_err(|e| e.to_string())?;
        Ok(self.sent)
    }
}
impl Drop for Sender {
    /// Hangs up, also for whoever still reads on another thread.
    fn drop(&mut self) {
        let _ = self.out.shutdown(Shutdown::Both);
    }
}
/// The end that hears replies and events.
pub struct Lines {
    from: BufReader<TcpStream>,
    /// What has come of the next line.
    line: Vec<u8>,
}
impl Lines {
    /// The next line as it came, whoever it is for, if all of it is there before the socket gives up waiting.
    pub fn next(&mut self) -> Res<Option<Vec<u8>>> {
        match self.from.read_until(b'\n', &mut self.line) {
            Ok(0) => Err("the server closed the connection".into()),
            Ok(_) if self.line.ends_with(b"\n") => Ok(Some(std::mem::take(&mut self.line))),
            Ok(_) => Ok(None),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// One connection by the bridge's protocol, as a game server holds one.
pub struct Wire {
    to: Sender,
    from: Lines,
    /// What the names of those begin with whose events it hears. A server sends every event to everybody.
    whose: String,
    /// Events not looked at yet.
    pub events: VecDeque<Value>,
}

impl Wire {
    /// For the players whose names begin with this. The key, where the engine wants one, is taken from the
    /// environment.
    pub fn open(addr: &str, whose: &str) -> Res<Wire> {
        let w = Wire::with(addr, setting("ENGINE_KEY")?.as_deref(), true)?;
        Ok(Wire { whose: whose.into(), ..w })
    }
    /// Without `events` it only hears the answers to what it asks.
    pub fn with(addr: &str, key: Option<&str>, events: bool) -> Res<Wire> {
        let out = dial(addr).map_err(|e| format!("cannot connect to {addr}: {e}"))?;
        out.set_read_timeout(Some(PATIENCE)).map_err(|e| e.to_string())?;
        let from = Lines { from: BufReader::with_capacity(1 << 20, out.try_clone().map_err(|e| e.to_string())?), line: vec![] };
        let mut w = Wire { to: Sender { out, sent: 0 }, from, whose: String::new(), events: VecDeque::new() };
        if key.is_some() || !events {
            w.ask(hello(key, events))?;
        }
        Ok(w)
    }
    /// Its two ends, for whoever looks at every line as it comes.
    pub fn ends(self) -> (Sender, Lines) {
        (self.to, self.from)
    }
    /// The next line, whoever it is for, if one is there before the socket gives up waiting.
    fn line(&mut self) -> Res<Option<Value>> {
        self.from.next()?.map(|l| serde_json::from_slice(&l).map_err(|e| format!("not JSON: {e}"))).transpose()
    }
    fn is_ours(&self, v: &Value) -> bool {
        v["user"].as_str().is_none_or(|u| u.starts_with(&self.whose))
    }
    pub fn read(&mut self, until: Instant) -> Res<Option<Value>> {
        while Instant::now() < until {
            if let Some(v) = self.line()?.filter(|v| self.is_ours(v)) {
                return Ok(Some(v));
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
    /// Reads what has come by now and keeps it, for a connection that is not looked at for a while. A server
    /// hangs up on whoever lets too much gather.
    pub fn keep_up(&mut self) -> Res<()> {
        self.to.out.set_read_timeout(Some(Duration::from_millis(1))).map_err(|e| e.to_string())?;
        // No longer than this, however much there is.
        let until = Instant::now() + Duration::from_secs(1);
        while let Some(e) = self.line()? {
            if self.is_ours(&e) {
                self.events.push_back(e);
            }
            if Instant::now() > until {
                break;
            }
        }
        self.to.out.set_read_timeout(Some(PATIENCE)).map_err(|e| e.to_string())
    }
    /// Sends a request and does not wait for its reply, which has this number.
    pub fn tell(&mut self, v: Value) -> Res<u64> {
        self.to.tell(v)
    }
    pub fn ask(&mut self, v: Value) -> Res<Value> {
        let what = v["op"].as_str().unwrap_or("").to_string();
        let failed = |why: String| format!("{what}: {why}");
        let sent = self.tell(v).map_err(failed)?;
        let until = Instant::now() + Duration::from_secs(20);
        while let Some(mut r) = self.read(until).map_err(failed)? {
            if r["id"].as_u64() == Some(sent) {
                return refusal(&r).map_or_else(|| Ok(r["result"].take()), |why| Err(failed(why)));
            }
            self.events.push_back(r);
        }
        Err(failed("no reply".into()))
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

/// Asks a server one thing that needs no login. The key, where it wants one, is taken from the environment.
pub fn ask(addr: &str, op: Value) -> Res<Value> {
    Wire::with(addr, setting("ENGINE_KEY")?.as_deref(), false)?.ask(op)
}

/// The next one to connect to an engine that a test plays. If nobody does, that is a failure and not a wait
/// without an end.
#[cfg(test)]
pub fn accept(l: &std::net::TcpListener) -> TcpStream {
    l.set_nonblocking(true).unwrap();
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        match l.accept() {
            Ok((s, _)) => {
                s.set_nonblocking(false).unwrap();
                return s;
            }
            Err(e) if Instant::now() > until => panic!("nobody connects: {e}"),
            Err(_) => std::thread::sleep(Duration::from_millis(2)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_has_an_answer_or_says_why_not() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        let fine = r#"{"id":1,"ok":true,"result":{}}"#;
        let event = r#"{"event":"callback","method":"GAME_UPDATE"}"#;
        for (replies, says) in [
            ([fine, r#"{"id":2,"ok":true,"result":{"games":2}}"#], Ok(json!({"games": 2}))),
            ([&format!("{event}\n{event}\n{fine}"), r#"{"id":2,"ok":true,"result":{"games":3}}"#], Ok(json!({"games": 3}))),
            ([r#"{"id":1,"ok":false,"error":"wrong key"}"#, ""], Err("hello: wrong key")),
            ([fine, r#"{"id":2,"ok":true,"result":{"done":false,"error":"it cannot"}}"#], Err("status: it cannot")),
            ([fine, "what"], Err("status: not JSON: expected value at line 1 column 1")),
            ([fine, ""], Err("status: the server closed the connection")),
        ] {
            let said = std::thread::scope(|s| {
                let server = s.spawn(|| {
                    let (mut to, _) = l.accept().unwrap();
                    let from = BufReader::new(to.try_clone().unwrap()).lines();
                    // An empty one is where it hangs up, and so it does after the last.
                    replies.iter().zip(from).take_while(|(r, _)| !r.is_empty()).map(|(r, line)| {
                        let v: Value = serde_json::from_str(&line.unwrap()).unwrap();
                        writeln!(to, "{r}").unwrap();
                        v["op"].as_str().unwrap().to_string()
                    }).collect::<Vec<_>>()
                });
                let heard = Wire::with(&addr, None, false).and_then(|mut w| w.ask(json!({"op": "status"})));
                assert_eq!(heard, says.map_err(String::from));
                server.join().unwrap()
            });
            assert!(["hello", "status"].starts_with(&said.iter().map(String::as_str).collect::<Vec<_>>()));
        }
    }

    #[test]
    fn a_line_may_come_in_pieces() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        std::thread::scope(|s| {
            s.spawn(|| {
                let (mut to, _) = l.accept().unwrap();
                BufReader::new(to.try_clone().unwrap()).read_line(&mut String::new()).unwrap();
                // Cut in the middle of the é, for longer than one try to read goes on.
                let line = "{\"id\":1,\"ok\":true,\"result\":{\"name\":\"Séance\"}}\n".as_bytes();
                let (a, b) = line.split_at(line.iter().position(|b| *b > 127).unwrap() + 1);
                to.write_all(a).unwrap();
                std::thread::sleep(Duration::from_millis(250));
                to.write_all(b).unwrap();
            });
            let mut w = Wire::with(&addr, None, true).unwrap();
            assert_eq!(w.ask(json!({"op": "status"})), Ok(json!({"name": "Séance"})));
        });
    }

    #[test]
    fn whatever_others_on_the_server_are_told_is_left_out() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        std::thread::scope(|s| {
            let (sent, all) = std::sync::mpsc::channel();
            s.spawn(move || {
                let mut to = l.accept().unwrap().0;
                // It takes longer to read what the first is told than to wait for more once.
                for e in [json!({"user": "bot_1", "n": 1, "data": vec![json!({"": 0}); 20_000]}), json!({"user": "tour_2", "n": 2}), json!({"user": "tour_1_guest", "n": 3}), json!({"method": "TABLE_REMOVED", "n": 4})] {
                    writeln!(to, "{e}").unwrap();
                }
                sent.send(()).unwrap();
                // More once it is asked for, and then nothing until the other end hangs up.
                let mut from = BufReader::new(to.try_clone().unwrap());
                from.read_line(&mut String::new()).unwrap();
                writeln!(to, "{}\n{}", json!({"user": "tour_2", "n": 5}), json!({"user": "tour_1_guest", "n": 6})).unwrap();
                let _ = from.read_line(&mut String::new());
            });
            let mut w = Wire { whose: "tour_1_".into(), ..Wire::with(&addr, None, true).unwrap() };
            // It all lies there. If this machine has no room for that, the rest comes as it is read.
            let _ = all.recv_timeout(Duration::from_secs(2));
            w.keep_up().unwrap();
            let heard: Vec<Value> = w.events.iter().map(|e| e["n"].clone()).collect();
            assert_eq!(heard, [3, 4]);
            w.tell(json!({"op": "status"})).unwrap();
            assert_eq!(w.read(Instant::now() + Duration::from_secs(5)).unwrap().unwrap()["n"], 6);
            // Nothing more comes, and it waits for that as before.
            let asked = Instant::now();
            assert_eq!(w.read(asked + Duration::from_millis(50)), Ok(None));
            assert!(asked.elapsed() > PATIENCE * 9 / 10);
        });
    }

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
