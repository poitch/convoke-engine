//! The router's side of the new protocol. A client has one connection to the router, and the router
//! has one for it to each engine that has a game of the client's. Updates pass through unread.
//!
//! When an engine goes down, so does the connection of each client that was talking to it. It dials
//! again as it would for any other reason and says what it still has of each game. That way there
//! is one way back and not two, and nothing to be kept here.
use crate::desk::{framed, Out};
use crate::door::{longest, no, read, request, sender, Answer, Refused, MAGIC, VERSION};
use crate::proto::{packet, reply, request::What, Code, Hello, Packet, Request, Status, Unfollow, Welcome};
use crate::router::{Place, Router, SILENT};
use crate::wire::dial;
use buffa::Message;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// An engine's plain "yes" to a request with no number, which are the router's own.
const DONE: &[u8] = &[10, 0];

struct Relay {
    router: Arc<Router>,
    out: Out,
    socket: TcpStream,
    /// What the client said first. Every engine is told the same, and decides what it may do.
    hello: Hello,
    lines: Vec<Mutex<Option<TcpStream>>>,
    /// Which engine has the game it knows by a number.
    follows: Mutex<HashMap<u32, usize>>,
    done: AtomicBool,
}

/// Looks after a client until it goes.
pub fn serve(router: Arc<Router>, mut from: BufReader<TcpStream>, socket: TcpStream) {
    let Some(out) = sender(&socket) else { return };
    let _ = socket.set_read_timeout(Some(Duration::from_secs(10)));
    let first = read(&mut from, longest(false, false)).ok().flatten().map(|b| request(&b));
    let (id, hello) = match first {
        Some(Ok(Request { id, what: Some(What::Hello(h)), .. })) => (id, *h),
        Some(Ok(r)) => return end(&socket, &Answer { id: r.id, out }, no(Code::CODE_BAD_REQUEST, "say hello first")),
        Some(Err(e)) => return end(&socket, &Answer { id: 0, out }, no(Code::CODE_BAD_REQUEST, e)),
        None => return,
    };
    let answer = Answer { id, out: out.clone() };
    let lines = (0..router.size()).map(|_| Default::default()).collect();
    let Ok(own) = socket.try_clone() else { return };
    let c = Arc::new(Relay { router, out, socket: own, hello, lines, follows: Default::default(), done: AtomicBool::new(false) });
    // Any engine can say what this client may do.
    let start = Instant::now();
    let welcome = loop {
        let any = c.router.choose(false, |_| true);
        let r = if let Place::At(i) = any { c.open(i) } else { no(Code::CODE_AWAY, "no engine answers") };
        match r {
            Err(Refused { code: Code::CODE_AWAY, .. }) if start.elapsed() < Duration::from_secs(3) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return end(&socket, &answer, Err(e)),
            Ok(w) => break w.unwrap_or_default(),
        }
    };
    let host = welcome.host;
    answer.say(Ok(Some(Welcome { engine: String::new(), version: welcome.version.min(VERSION), ..welcome }.into())));
    let _ = socket.set_read_timeout(None);
    c.router.client(1);
    while let Ok(Some(b)) = read(&mut from, longest(true, host)) {
        let r = match request(&b) {
            Ok(r) => r,
            Err(e) => {
                Answer { id: 0, out: c.out.clone() }.say(no(Code::CODE_BAD_REQUEST, e));
                break;
            }
        };
        let answer = Answer { id: r.id, out: c.out.clone() };
        match c.handle(r, &b, host) {
            // The engine says the rest.
            Ok(None) => {}
            Ok(Some(what)) => answer.say(Ok(what)),
            Err(e) => answer.say(Err(e)),
        }
    }
    c.router.client(-1);
    c.done.store(true, Ordering::SeqCst);
    for l in &c.lines {
        if let Some(s) = l.lock().unwrap().take() {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
    std::thread::sleep(Duration::from_millis(200));
    let _ = socket.shutdown(Shutdown::Both);
}
fn end(socket: &TcpStream, answer: &Answer, r: Result<Option<reply::What>, Refused>) {
    answer.say(r);
    std::thread::sleep(Duration::from_millis(200));
    let _ = socket.shutdown(Shutdown::Both);
}
fn away<E: std::fmt::Display>(e: E) -> Refused {
    (Code::CODE_AWAY, format!("the engine cannot be reached: {e}")).into()
}

impl Relay {
    fn handle(&self, r: Request, raw: &[u8], host: bool) -> Result<Option<Option<reply::What>>, Refused> {
        let of = |id: &str| match self.router.find(id) {
            Place::At(i) => Ok(i),
            Place::Unknown => no(Code::CODE_AWAY, "the engine this game is on has not been heard of yet"),
            Place::Nowhere(why) => no(Code::CODE_NO_GAME, why),
        };
        let known = |n: u32| self.follows.lock().unwrap().get(&n).copied().ok_or_else(|| (Code::CODE_NO_GAME, format!("you follow no game as {n}")));
        let i = match &r.what {
            Some(What::Status(_)) if host => return Ok(Some(Some(self.router.about().into()))),
            Some(What::Follow(f)) => {
                let i = of(&f.game)?;
                let was = self.follows.lock().unwrap().insert(f.r#as, i).filter(|was| *was != i);
                if let Some(was) = was {
                    // Following by a number in use ends the first.
                    let b = Request { what: Some(Unfollow { game: f.r#as, ..Default::default() }.into()), ..Default::default() };
                    let _ = self.forward(was, &b.encode_to_vec());
                }
                i
            }
            Some(What::Unfollow(u)) => match self.follows.lock().unwrap().remove(&u.game) {
                Some(i) => i,
                None => return Ok(Some(None)),
            },
            Some(What::Answer(a)) => known(a.game)?,
            Some(What::Concede(a)) => known(a.game)?,
            Some(What::Settings(a)) => known(a.game)?,
            Some(What::Attend(a)) => known(a.game)?,
            Some(What::Stop(s)) => of(&s.game)?,
            what => {
                // Anything else is the same everywhere.
                let new = matches!(what, Some(What::Start(_)));
                match self.router.choose(new, |_| true) {
                    Place::At(i) => {
                        if new && host {
                            self.router.gave(i);
                        }
                        i
                    }
                    Place::Unknown => return no(Code::CODE_AWAY, "no engine answers"),
                    Place::Nowhere(why) => return no(Code::CODE_FULL, why),
                }
            }
        };
        self.forward(i, raw).map(|()| None)
    }
    fn forward(&self, i: usize, body: &[u8]) -> Result<(), Refused> {
        self.open(i)?;
        let l = self.lines[i].lock().unwrap();
        let mut to = l.as_ref().ok_or_else(|| away("it has just gone"))?;
        to.write_all(&framed(body)).map_err(|e| {
            let _ = to.shutdown(Shutdown::Both);
            away(e)
        })
    }
    /// Has a connection to this engine, and says what it said to a new one.
    fn open(self: &Relay, i: usize) -> Result<Option<Welcome>, Refused> {
        let mut l = self.lines[i].lock().unwrap();
        if l.is_some() {
            return Ok(None);
        }
        let mut s = dial(self.router.address(i)).map_err(away)?;
        let _ = (s.set_write_timeout(Some(Duration::from_secs(SILENT))), s.set_read_timeout(Some(Duration::from_secs(SILENT))));
        let hello = Request { what: Some(self.hello.clone().into()), ..Default::default() };
        s.write_all(MAGIC).and_then(|()| s.write_all(&framed(&hello.encode_to_vec()))).map_err(away)?;
        let mut from = BufReader::with_capacity(1 << 16, s.try_clone().map_err(away)?);
        let b = read(&mut from, 1 << 20).map_err(away)?.ok_or_else(|| away("it hung up"))?;
        let w = match Packet::decode_from_slice(&b).map_err(away)?.what {
            Some(packet::What::Reply(r)) if r.error.is_set() => return Err((r.error.code.as_known().unwrap_or_default(), r.error.text.clone()).into()),
            Some(packet::What::Reply(r)) => match r.what {
                Some(reply::What::Welcome(w)) => *w,
                _ => return Err(away("it does not say welcome")),
            },
            _ => return Err(away("it does not reply")),
        };
        let (Ok(own), Ok(to), out, router) = (s.try_clone(), self.socket.try_clone(), self.out.clone(), self.router.clone()) else { return Err(away("too many connections")) };
        *l = Some(s);
        std::thread::spawn(move || {
            pass(&router, i, from, &own, &out);
            // Whatever has come is still sent on, and then the client has to dial again. If it is
            // the client that is gone, this does nothing.
            std::thread::sleep(Duration::from_millis(50));
            let _ = own.shutdown(Shutdown::Both);
            let _ = to.shutdown(Shutdown::Both);
        });
        Ok(Some(w))
    }
}
/// Hands on what this engine sends until it hangs up or falls silent.
fn pass(router: &Router, i: usize, mut from: BufReader<TcpStream>, socket: &TcpStream, out: &Out) {
    let began = Instant::now();
    loop {
        if from.buffer().is_empty() {
            let _ = socket.set_read_timeout(Some(Duration::from_millis(500)));
            match from.fill_buf() {
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {
                    if router.is_silent(i, began) {
                        return;
                    }
                    continue;
                }
                Ok(b) if !b.is_empty() => {}
                _ => return,
            }
            let _ = socket.set_read_timeout(Some(Duration::from_secs(SILENT)));
        }
        match read(&mut from, 1 << 28) {
            Ok(Some(b)) if b == DONE => {}
            Ok(Some(b)) => out(framed(&b)),
            _ => return,
        }
    }
}

impl Router {
    /// All engines together, as one.
    fn about(&self) -> Status {
        let s = self.status();
        let up: Vec<_> = s["engines"].as_array().into_iter().flatten().filter(|e| e["up"] == true).collect();
        Status {
            games: s["games"].as_u64().unwrap_or(0) as u32,
            seconds_up: s["uptime"].as_u64().unwrap_or(0) as u32,
            memory_mb: up.iter().map(|e| e["memory"].as_u64().unwrap_or(0) >> 20).sum::<u64>() as u32,
            draining: !up.is_empty() && up.iter().all(|e| e["closing"] == true),
            ..Default::default()
        }
    }
}
