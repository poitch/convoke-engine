//! The other end of the wire, by the old protocol: one question to an engine.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, ErrorKind, Write};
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

/// Asks a server one thing that needs no login.
pub fn ask(addr: &str, op: Value) -> Res<Value> {
    let mut out = dial(addr).map_err(|e| format!("cannot connect to {addr}: {e}"))?;
    out.set_read_timeout(Some(Duration::from_secs(20))).map_err(|e| e.to_string())?;
    let mut from = BufReader::new(out.try_clone().map_err(|e| e.to_string())?);
    // It says that it wants no events. Some may come before that is read.
    let hello = json!({"op": "hello", "key": setting("ENGINE_KEY"), "events": false});
    let mut result = Value::Null;
    for (id, mut v) in [hello, op].into_iter().enumerate() {
        let what = v["op"].as_str().unwrap_or("").to_string();
        let failed = |why: &str| format!("{what}: {why}");
        let lost = |e: std::io::Error| failed(&if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) { "no reply".into() } else { e.to_string() });
        v["id"] = json!(id);
        writeln!(out, "{v}").map_err(lost)?;
        let until = Instant::now() + Duration::from_secs(20);
        let mut r = Value::Null;
        while r["id"] != v["id"] {
            if Instant::now() > until {
                return Err(failed("no reply"));
            }
            let mut line = String::new();
            if from.read_line(&mut line).map_err(lost)? == 0 {
                return Err(failed("the server closed the connection"));
            }
            r = serde_json::from_str(&line).map_err(|e| failed(&format!("not JSON: {e}")))?;
        }
        // Some say why not in the result.
        if let Some(why) = r["error"].as_str().or(r["result"]["error"].as_str()) {
            return Err(failed(why));
        }
        result = r["result"].take();
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_has_an_answer_or_says_why_not() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        let fine = r#"{"id":0,"ok":true,"result":{}}"#;
        let event = r#"{"event":"callback","method":"GAME_UPDATE"}"#;
        for (replies, says) in [
            ([fine, r#"{"id":1,"ok":true,"result":{"games":2}}"#], Ok(json!({"games": 2}))),
            ([&format!("{event}\n{event}\n{fine}"), r#"{"id":1,"ok":true,"result":{"games":3}}"#], Ok(json!({"games": 3}))),
            ([r#"{"id":0,"ok":false,"error":"wrong key"}"#, ""], Err("hello: wrong key")),
            ([fine, r#"{"id":1,"ok":true,"result":{"done":false,"error":"it cannot"}}"#], Err("status: it cannot")),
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
                assert_eq!(ask(&addr, json!({"op": "status"})), says.map_err(String::from));
                server.join().unwrap()
            });
            assert!(["hello", "status"].starts_with(&said.iter().map(String::as_str).collect::<Vec<_>>()));
        }
    }
}
