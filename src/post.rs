//! What each server here does with a connection: sees whether whoever is there has the key, reads
//! what they ask, and sends what there is to say from a thread of its own.
use crate::desk::Out;
use serde_json::Value;
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::Duration;

/// A client that lets this many bytes gather is not reading any more.
const BEHIND: usize = 64 << 20;
/// The longest request by the old protocol, which has a deck in it.
const LONGEST: u64 = 8 << 20;

/// Gives everyone who connects a thread of their own. Where there is none to be had, whoever has just
/// come is sent away and the others stay. `who` is what this server calls itself.
pub fn listen(who: &str, on: TcpListener, serve: impl Fn(TcpStream) + Clone + Send + 'static) {
    for socket in on.incoming() {
        let Ok(socket) = socket else {
            // There are too many open files, for one, which takes a moment to pass.
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        let serve = serve.clone();
        if let Err(e) = std::thread::Builder::new().spawn(move || serve(socket)) {
            eprintln!("[{who}] a connection is turned away: {e}");
        }
    }
}

/// Sends what it is given to this socket, with `end` after each, and hangs up on whoever does not
/// read it.
pub fn sender(socket: &TcpStream, end: &'static [u8]) -> Option<Out> {
    let (tx, rx) = channel::<Arc<[u8]>>();
    let held = Arc::new(AtomicUsize::new(0));
    let (to, own, sent) = (socket.try_clone().ok()?, socket.try_clone().ok()?, held.clone());
    let send = move || {
        let mut w = BufWriter::with_capacity(1 << 16, to);
        while let Ok(b) = rx.recv() {
            let mut next = Some(b);
            // Whatever has gathered goes out together.
            while let Some(b) = next {
                if w.write_all(&b).and_then(|()| w.write_all(end)).is_err() {
                    return;
                }
                sent.fetch_sub(b.len(), Ordering::Relaxed);
                next = rx.try_recv().ok();
            }
            if w.flush().is_err() {
                return;
            }
        }
    };
    std::thread::Builder::new().spawn(send).ok()?;
    Some(Arc::new(move |b| {
        if held.fetch_add(b.len(), Ordering::Relaxed) > BEHIND {
            let _ = own.shutdown(Shutdown::Both);
            return;
        }
        let _ = tx.send(b);
    }))
}

/// Has a client of the old protocol say the key before anything else, if there is one. `None` if it
/// does not, and otherwise what it said. Until then it gets nothing, and not much is read of what
/// it says.
pub fn admit(who: &str, from: &mut BufReader<TcpStream>, socket: &TcpStream, key: Option<&str>) -> Option<Option<Value>> {
    let Some(key) = key else { return Some(None) };
    let mut l = String::new();
    let _ = socket.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = from.take(4096).read_line(&mut l);
    let _ = socket.set_read_timeout(None);
    let r = serde_json::from_str::<Value>(&l).unwrap_or_default();
    if r["op"] == "hello" && same(r["key"].as_str().unwrap_or(""), key) {
        return Some(Some(r));
    }
    let _ = (&mut &*socket).write_all(format!("{{\"id\":{},\"ok\":false,\"error\":\"this {who} wants its key first\"}}\n", r["id"]).as_bytes());
    None
}
/// Compares keys in a time that does not tell how much of one was right.
pub fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (a, b)| d | a ^ b) == 0
}

/// The requests of the old protocol, a line of JSON each, until there is no more or something else
/// comes. A web page can have the browser it is in send this machine whatever it likes, but only
/// after a line of HTTP.
pub fn requests(mut from: impl BufRead) -> impl Iterator<Item = Value> {
    std::iter::from_fn(move || loop {
        let mut l = vec![];
        if (&mut from).take(LONGEST).read_until(b'\n', &mut l).ok()? == 0 {
            return None;
        }
        if !l.trim_ascii().is_empty() {
            return serde_json::from_slice::<Value>(&l).ok().filter(Value::is_object);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;
    use std::time::Instant;

    fn pair() -> (TcpStream, TcpStream) {
        let on = TcpListener::bind("127.0.0.1:0").unwrap();
        let one = TcpStream::connect(on.local_addr().unwrap()).unwrap();
        (one, on.accept().unwrap().0)
    }

    #[test]
    fn a_web_page_gets_nowhere() {
        let ops = |t: &str| requests(t.as_bytes()).map(|r| r["op"].as_str().unwrap_or("").to_string()).collect::<Vec<_>>();
        assert_eq!(ops("{\"op\":\"ping\"}\n\n  \n{\"op\":\"status\"}"), ["ping", "status"]);
        assert_eq!(ops("POST / HTTP/1.1\r\nHost: 127.0.0.1:17200\r\n\r\n{\"op\":\"drain\"}\n"), [""; 0]);
        assert_eq!(ops("{\"op\":\"ping\"}\n[1]\n{\"op\":\"drain\"}\n"), ["ping"]);
        assert_eq!(ops("{\"op\":\n{\"op\":\"drain\"}\n"), [""; 0]);
    }

    #[test]
    fn the_key_comes_first() {
        let say = |what: &str, key: Option<&str>| {
            let (mut client, server) = pair();
            client.write_all(what.as_bytes()).unwrap();
            let r = admit("engine", &mut BufReader::new(server.try_clone().unwrap()), &server, key);
            drop(server);
            let mut heard = String::new();
            client.read_to_string(&mut heard).unwrap();
            (r.map(|r| r.is_some()), heard.contains("this engine wants its key"))
        };
        assert_eq!(say("", None), (Some(false), false));
        assert_eq!(say("{\"op\":\"hello\",\"key\":\"abc\"}\n", Some("abc")), (Some(true), false));
        for wrong in ["{\"op\":\"hello\",\"key\":\"abd\"}\n", "{\"op\":\"hello\"}\n", "{\"op\":\"status\",\"key\":\"abc\"}\n", "\n"] {
            assert_eq!(say(wrong, Some("abc")), (None, true), "{wrong}");
        }
    }

    #[test]
    fn whoever_does_not_read_is_hung_up_on() {
        let (mut client, server) = pair();
        let out = sender(&server, b"\n").unwrap();
        out(Arc::from(&b"one"[..]));
        out(Arc::from(&b"two"[..]));
        let mut heard = [0; 8];
        client.read_exact(&mut heard).unwrap();
        assert_eq!(&heard, b"one\ntwo\n");
        // It stops reading, and nothing of what is piled up for it is kept for ever.
        let much: Arc<[u8]> = vec![0; 1 << 20].into();
        server.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        (0..80).for_each(|_| out(much.clone()));
        let start = Instant::now();
        // Some systems say it that way, now and then.
        let end = (&server).read(&mut heard).or_else(|e| if e.kind() == ErrorKind::ConnectionReset { Ok(0) } else { Err(e) });
        assert_eq!(end.unwrap(), 0);
        while Arc::strong_count(&much) > 1 && start.elapsed() < Duration::from_secs(4) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(Arc::strong_count(&much), 1);
    }
}
