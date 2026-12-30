//! The router's side of the engine's own protocol. A client has one connection to the router, and the router
//! has one for it to each engine that the client has asked something of. Of an update it reads which
//! game it is of, and no more.
//!
//! When an engine goes down, so does the connection of each client that follows a game there. It
//! dials again as it would for any other reason and says what it still has of each game. That way
//! there is one way back and not two, and nothing to be kept here. The others only hear that what
//! they have asked that engine for will not be answered.
use crate::desk::{framed, lock, Out};
use crate::door::{longest, no, read, request, say, Refused, FOLLOWS, HOSTS, MAGIC, VERSION};
use crate::post::{same, sender};
use crate::proto::{packet, reply, request::What, Code, Hello, Packet, Request, Status, Unfollow, Welcome};
use crate::router::{Place, Router, SILENT};
use crate::wire::dial;
use buffa::Message;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// So much is kept of what a client says to an engine while the connection is made.
const WAITING: usize = 16 << 20;

struct Relay {
    router: Arc<Router>,
    out: Out,
    socket: TcpStream,
    /// What the client said first. Every engine is told the same, and decides what it may do.
    hello: Hello,
    lines: Vec<Mutex<Line>>,
    /// Never waited for by whoever holds one of the lines.
    follows: Mutex<Follows>,
}
/// The connection to one engine for this client.
#[derive(Default)]
struct Line {
    is: Is,
    /// The requests that it has not answered yet, by their numbers, in the order in which they went.
    asked: Vec<(u32, By)>,
    /// The number of the router's last own request.
    own: u32,
}
impl Line {
    /// A number for a request of the router's own: none that anybody waits for an answer to.
    fn free(&mut self) -> u32 {
        loop {
            self.own = if self.own > 1 { self.own - 1 } else { u32::MAX };
            if self.asked.iter().all(|a| a.0 != self.own) {
                return self.own;
            }
        }
    }
}
/// Who has made a request.
#[derive(Clone, Debug, PartialEq)]
enum By {
    Router,
    Client,
    /// A host, to start a game: what they call it, and all of it, for another engine.
    Host(String, Vec<u8>),
}
impl By {
    /// What a host calls their request to start a game.
    fn token(&self) -> &str {
        if let By::Host(token, _) = self { token } else { "" }
    }
}
#[derive(Default)]
enum Is {
    #[default]
    Closed,
    /// It is being made, and this is to be sent then.
    Opening(Vec<Vec<u8>>),
    Open(TcpStream),
    /// The client is gone.
    Over,
}
#[derive(Default)]
struct Follows {
    /// Which engine has the game it knows by a number, and with which request it asked for that.
    by: HashMap<u32, (u64, usize)>,
    /// The games it has asked to follow, and which engine has yet to say whether it may.
    asked: Vec<Asked>,
    last: u64,
}
struct Asked {
    /// Counts these requests. Engines answer in any order, and the client means the last it was allowed.
    n: u64,
    id: u32,
    game: u32,
    of: usize,
}
impl Follows {
    /// Whether it follows as many games as it may, and this number stands for none of them.
    fn is_full(&self, game: u32) -> bool {
        let all: HashSet<u32> = self.by.keys().copied().chain(self.asked.iter().map(|a| a.game)).collect();
        all.len() >= FOLLOWS && !all.contains(&game)
    }
    fn ask(&mut self, id: u32, game: u32, of: usize) {
        self.last += 1;
        self.asked.push(Asked { n: self.last, id, game, of });
    }
    /// Where the game is that it means by this number now, which is the one it asked for last.
    fn at(&self, game: u32) -> Option<usize> {
        let asked = self.asked.iter().filter(|a| a.game == game).map(|a| (a.n, a.of));
        asked.chain(self.by.get(&game).copied()).max().map(|x| x.1)
    }
    /// An engine has answered this request. If the client is not to have what an engine sends by that
    /// number any more, this is the one that has to be told.
    fn answered(&mut self, of: usize, id: u32, yes: bool) -> Option<(u32, usize)> {
        let a = self.asked.remove(self.asked.iter().position(|a| (a.id, a.of) == (id, of))?);
        let was = self.by.get(&a.game).copied();
        let is = was.max(yes.then_some((a.n, of)))?;
        self.by.insert(a.game, is);
        // One that it has asked for the next already ends the first by itself, and would end that one now.
        let next = |i: usize| self.asked.iter().any(|x| (x.game, x.of) == (a.game, i));
        was.map(|w| w.1).into_iter().chain([of]).find(|i| *i != is.1 && !next(*i)).map(|i| (a.game, i))
    }
    /// Ends this one. Every engine that has something of it, or will, has to be told.
    fn end(&mut self, game: u32) -> Vec<usize> {
        let mut out: Vec<usize> = self.by.remove(&game).map(|x| x.1).into_iter().collect();
        self.asked.retain(|a| {
            if a.game == game && !out.contains(&a.of) {
                out.push(a.of);
            }
            a.game != game
        });
        out
    }
}
/// Which game an update is of, by the client's number. Nothing more of it is read.
fn game_of(packet: &[u8]) -> Option<u32> {
    let varint = |b: &mut &[u8]| buffa::encoding::decode_varint(b).ok().and_then(|v| u32::try_from(v).ok());
    // The update is the packet's second field, and the game the first of the update's.
    let mut b = packet.strip_prefix(&[18])?;
    varint(&mut b)?;
    varint(&mut b.strip_prefix(&[8])?)
}

/// Looks after a client until it goes.
pub fn serve(router: Arc<Router>, mut from: BufReader<TcpStream>, socket: TcpStream) {
    let Some(out) = sender(&socket, b"") else { return };
    let _ = socket.set_read_timeout(Some(Duration::from_secs(10)));
    let first = read(&mut from, longest(false, false)).ok().flatten().map(|b| request(&b));
    let (id, hello) = match first {
        Some(Ok(Request { id, what: Some(What::Hello(h)), .. })) => (id, *h),
        Some(Ok(r)) => return end(&socket, &out, r.id, no(Code::CODE_BAD_REQUEST, "say hello first")),
        Some(Err(e)) => return end(&socket, &out, 0, no(Code::CODE_BAD_REQUEST, e)),
        None => return,
    };
    // The engines have the router's word for some things, so it looks at its own key first.
    if router.key().is_some_and(|k| !hello.key.is_empty() && !same(&hello.key, k)) {
        return end(&socket, &out, id, no(Code::CODE_NOT_ALLOWED, "this router wants its key"));
    }
    let lines = (0..router.size()).map(|_| Default::default()).collect();
    let Ok(own) = socket.try_clone() else { return };
    let c = Arc::new(Relay { router, out, socket: own, hello, lines, follows: Default::default() });
    // Any engine can say what this client may do. Each is asked once before one is asked again.
    let (start, mut tried) = (Instant::now(), vec![]);
    let welcome = loop {
        match c.router.choose(false, |i| !tried.contains(&i)) {
            Place::At(i) => {
                tried.push(i);
                match c.open(i) {
                    Err(Refused { code: Code::CODE_AWAY, .. }) => {}
                    Err(e) => return end(&socket, &c.out, id, Err(e)),
                    Ok(w) => break w,
                }
            }
            _ if start.elapsed() > Duration::from_secs(3) => return end(&socket, &c.out, id, no(Code::CODE_AWAY, "no engine answers")),
            _ => {
                tried.clear();
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    };
    let host = welcome.host;
    say(&c.out, id, Ok(Some(Welcome { engine: String::new(), version: welcome.version.min(VERSION), ..welcome }.into())));
    let _ = socket.set_read_timeout(None);
    c.router.client(1);
    while let Ok(Some(b)) = read(&mut from, longest(true, host)) {
        let r = match request(&b) {
            Ok(r) => r,
            Err(e) => {
                say(&c.out, 0, no(Code::CODE_BAD_REQUEST, e));
                break;
            }
        };
        let id = r.id;
        match c.handle(r, &b, host) {
            // The engine says the rest.
            Ok(None) => {}
            Ok(Some(what)) => say(&c.out, id, Ok(what)),
            Err(e) => say(&c.out, id, Err(e)),
        }
    }
    c.router.client(-1);
    for l in &c.lines {
        if let Is::Open(s) = std::mem::replace(&mut lock(l).is, Is::Over) {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
    std::thread::sleep(Duration::from_millis(200));
    let _ = socket.shutdown(Shutdown::Both);
}
fn end(socket: &TcpStream, out: &Out, id: u32, r: Result<Option<reply::What>, Refused>) {
    say(out, id, r);
    std::thread::sleep(Duration::from_millis(200));
    let _ = socket.shutdown(Shutdown::Both);
}
fn away<E: std::fmt::Display>(e: E) -> Refused {
    (Code::CODE_AWAY, format!("the engine cannot be reached: {e}")).into()
}

impl Relay {
    fn handle(self: &Arc<Relay>, r: Request, raw: &[u8], host: bool) -> Result<Option<Option<reply::What>>, Refused> {
        let of = |id: &str| match self.router.find(id) {
            Place::At(i) => Ok(i),
            Place::Unknown => no(Code::CODE_AWAY, "the engine this game is on is not up"),
            Place::Nowhere(why) => no(Code::CODE_NO_GAME, why),
        };
        let known = |n: u32| lock(&self.follows).at(n).ok_or_else(|| (Code::CODE_NO_GAME, format!("you follow no game as {n}")));
        let i = match &r.what {
            Some(What::Status(_)) if host => return Ok(Some(Some(self.router.about().into()))),
            Some(What::Follow(f)) => {
                let i = of(&f.game)?;
                let id = r.id;
                {
                    // Every engine counts for itself, and all of them together are to be no more.
                    let mut all = lock(&self.follows);
                    if !host && all.is_full(f.r#as) {
                        return no(Code::CODE_FULL, format!("you follow {FOLLOWS} games already"));
                    }
                    // Following by a number in use ends the first, but only once it may follow this one.
                    all.ask(id, f.r#as, i);
                }
                return self.forward(i, id, By::Client, raw).map(|()| None).inspect_err(|_| {
                    lock(&self.follows).answered(i, id, false);
                });
            }
            Some(What::Unfollow(u)) => {
                let all = lock(&self.follows).end(u.game);
                all.into_iter().for_each(|i| self.unfollow(i, u.game));
                return Ok(Some(None));
            }
            Some(What::Answer(a)) => known(a.game)?,
            Some(What::Concede(a)) => known(a.game)?,
            Some(What::Settings(a)) => known(a.game)?,
            Some(What::Attend(a)) => known(a.game)?,
            Some(What::Stop(s)) => of(&s.game)?,
            Some(What::Start(s)) if host => return self.start(r.id, &s.token, raw).map(|()| None),
            // The router keeps what a host calls its request, and nothing of anybody else's.
            Some(What::Start(_)) => return no(Code::CODE_NOT_ALLOWED, HOSTS),
            // Anything else is the same everywhere.
            _ => match self.router.choose(false, |_| true) {
                Place::At(i) => i,
                _ => return no(Code::CODE_AWAY, "no engine answers"),
            },
        };
        self.forward(i, r.id, By::Client, raw).map(|()| None)
    }
    /// Has a game begun where it may have begun already, or else where there is the most to spare.
    fn start(self: &Arc<Relay>, id: u32, token: &str, body: &[u8]) -> Result<(), Refused> {
        match self.router.start(token) {
            Place::At(i) => self.forward(i, id, By::Host(token.into(), body.into()), body),
            Place::Unknown => no(Code::CODE_AWAY, "the engine it may have begun on is not up, or none is that takes new games"),
            Place::Nowhere(why) => no(Code::CODE_FULL, why),
        }
    }
    /// The same for a request that one engine is not to have after all.
    fn start_again(self: &Arc<Relay>, id: u32, token: &str, body: &[u8]) {
        if let Err(e) = self.start(id, token, body) {
            say(&self.out, id, Err(e));
        }
    }
    /// Has an engine send no more of a game. That it has done so is not passed on. One that there is no
    /// connection to sends nothing.
    fn unfollow(&self, i: usize, game: u32) {
        let mut l = lock(&self.lines[i]);
        let b = Request { id: l.free(), what: Some(Unfollow { game, ..Default::default() }.into()), ..Default::default() };
        if l.send(&b.encode_to_vec()).is_ok() {
            l.asked.push((b.id, By::Router));
        }
    }
    /// Hands on what that engine sent, if the client is to have it. What it follows stays as it is
    /// meanwhile: nothing of a game comes after the client has turned to another, and no engine is told
    /// to end what the client has only just asked it for.
    fn hand_on(self: &Arc<Relay>, i: usize, b: &[u8]) {
        let mut all = lock(&self.follows);
        if let Some(game) = game_of(b) {
            if all.by.get(&game).is_none_or(|b| b.1 != i) {
                return;
            }
        } else if let Ok(Packet { what: Some(packet::What::Reply(r)), .. }) = Packet::decode_from_slice(b) {
            let mut l = lock(&self.lines[i]);
            // A number that is there twice was the router's before the client took it as well, and an engine
            // answers what the router asks at once.
            let asked = l.asked.iter().position(|a| a.0 == r.id).map(|n| l.asked.remove(n).1);
            drop(l);
            let Some(by) = asked.filter(|by| *by != By::Router) else { return };
            if r.error.is_set() {
                // Nothing has begun there, so that the next time it may be another.
                self.router.forget(by.token(), Some(i));
            }
            if let (By::Host(token, body), Some(Code::CODE_FULL)) = (&by, r.error.as_option().and_then(|e| e.code.as_known())) {
                // It was told so in the last second. There may be others.
                self.router.closes(i);
                drop(all);
                return self.start_again(r.id, token, body);
            }
            if let Some((game, was)) = all.answered(i, r.id, !r.error.is_set()) {
                self.unfollow(was, game);
            }
        }
        (self.out)(framed(b));
    }
    /// Sends an engine this request, once there is a connection to it. Nobody waits for that here: what
    /// is asked of the other engines goes on.
    fn forward(self: &Arc<Relay>, i: usize, id: u32, by: By, body: &[u8]) -> Result<(), Refused> {
        let token = by.token().to_string();
        if self.give(i, id, by, body).inspect_err(|_| self.router.forget(&token, None))? {
            let me = self.clone();
            let open = move || drop(me.open(i));
            if let Err(e) = std::thread::Builder::new().spawn(open) {
                self.lost(i, &away(e));
            }
        }
        Ok(())
    }
    /// The same without making the connection. Gives whether that has to be done.
    fn give(&self, i: usize, id: u32, by: By, body: &[u8]) -> Result<bool, Refused> {
        let mut l = lock(&self.lines[i]);
        let new = matches!(l.is, Is::Closed);
        if new {
            if !self.router.is_up(i) {
                return Err(away("it is down"));
            }
            l.is = Is::Opening(vec![]);
        }
        if matches!(l.is, Is::Open(_)) && !self.router.sends(by.token(), i) {
            return no(Code::CODE_AWAY, "another engine was asked for the same meanwhile");
        }
        l.send(body)?;
        l.asked.push((id, by));
        Ok(new)
    }
    /// There is no connection to this engine any more, so nothing it was asked for will be answered.
    fn lost(&self, i: usize, why: &Refused) {
        let asked = {
            let mut l = lock(&self.lines[i]);
            if !matches!(l.is, Is::Over) {
                l.is = Is::Closed;
            }
            std::mem::take(&mut l.asked)
        };
        for (id, by) in asked.into_iter().filter(|a| a.1 != By::Router) {
            lock(&self.follows).answered(i, id, false);
            self.router.forget(by.token(), None);
            say(&self.out, id, Err(why.clone()));
        }
    }
    /// Makes a connection to this engine, and sends what has come for it meanwhile.
    fn open(self: &Arc<Relay>, i: usize) -> Result<Welcome, Refused> {
        self.dial(i).and_then(|(w, from, s)| self.opened(i, from, s).map(|()| w)).inspect_err(|e| self.lost(i, e))
    }
    fn opened(self: &Arc<Relay>, i: usize, from: BufReader<TcpStream>, s: TcpStream) -> Result<(), Refused> {
        let (Ok(own), Ok(client), me) = (s.try_clone(), self.socket.try_clone(), self.clone()) else { return Err(away("too many connections")) };
        let mut l = lock(&self.lines[i]);
        let first = match std::mem::replace(&mut l.is, Is::Open(s)) {
            Is::Over => {
                l.is = Is::Over;
                let _ = own.shutdown(Shutdown::Both);
                return Ok(());
            }
            Is::Opening(first) => first,
            _ => vec![],
        };
        let (here, elsewhere): (Vec<_>, Vec<_>) = std::mem::take(&mut l.asked).into_iter().partition(|a| self.router.sends(a.1.token(), i));
        l.asked = here;
        let elsewhere: Vec<_> = elsewhere.into_iter().filter_map(|(id, by)| if let By::Host(token, body) = by { Some((id, token, body)) } else { None }).collect();
        let sent = first.iter().filter(|b| elsewhere.iter().all(|x| x.2 != **b)).try_for_each(|b| l.send(b));
        drop(l);
        elsewhere.iter().for_each(|(id, token, body)| self.start_again(*id, token, body));
        sent?;
        let pass = move || {
            me.pass(i, from, &own);
            let _ = own.shutdown(Shutdown::Both);
            let follows = lock(&me.follows).by.values().any(|b| b.1 == i);
            if follows {
                // Whatever has come is still sent on, and then the client has to dial again. If it is
                // the client that is gone, this does nothing.
                std::thread::sleep(Duration::from_millis(50));
                let _ = client.shutdown(Shutdown::Both);
            } else {
                me.lost(i, &away("it has just gone"));
            }
        };
        std::thread::Builder::new().spawn(pass).map(drop).map_err(away)
    }
    /// Dials this engine and says what the client said.
    fn dial(&self, i: usize) -> Result<(Welcome, BufReader<TcpStream>, TcpStream), Refused> {
        let mut s = dial(self.router.address(i)).map_err(away)?;
        let _ = (s.set_write_timeout(Some(Duration::from_secs(SILENT))), s.set_read_timeout(Some(Duration::from_secs(SILENT))));
        let hello = Request { id: 1, what: Some(self.hello.clone().into()), ..Default::default() };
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
        // An engine without a key takes everyone for a host. The router's key is there to say who is.
        if w.host && self.hello.key.is_empty() && self.router.key().is_some() {
            return no(Code::CODE_NOT_ALLOWED, "this router wants its key");
        }
        Ok((w, from, s))
    }
    /// Hands on what this engine sends until it hangs up, or may have done so unheard.
    fn pass(self: &Arc<Relay>, i: usize, mut from: BufReader<TcpStream>, socket: &TcpStream) {
        let began = Instant::now();
        loop {
            if from.buffer().is_empty() {
                let _ = socket.set_read_timeout(Some(Duration::from_millis(500)));
                match from.fill_buf() {
                    Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {
                        if self.router.is_stale(i, began) {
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
                Ok(Some(b)) => self.hand_on(i, &b),
                _ => return,
            }
        }
    }
}

impl Line {
    fn send(&mut self, body: &[u8]) -> Result<(), Refused> {
        match &mut self.is {
            Is::Opening(first) if first.iter().map(Vec::len).sum::<usize>() + body.len() > WAITING => return Err(away("too much waits for it")),
            Is::Opening(first) => first.push(body.to_vec()),
            Is::Open(to) => to.write_all(&framed(body)).map_err(|e| {
                let _ = to.shutdown(Shutdown::Both);
                away(e)
            })?,
            _ => return Err(away("it has just gone")),
        }
        Ok(())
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
            for_next: s["forNext"].as_u64().unwrap_or(0) as u32,
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::{Error, Reply, Update};

    #[test]
    fn an_update_says_what_game_it_is_of() {
        for game in [1, 127, 128, 70_000, u32::MAX] {
            let u = Update { game, stream: 5, n: 7, ..Default::default() };
            assert_eq!(game_of(&Packet { what: Some(packet::What::Update(Box::new(u))), ..Default::default() }.encode_to_vec()), Some(game));
        }
        let done = Reply { id: 1, ..Default::default() };
        assert_eq!(game_of(&Packet { what: Some(packet::What::from(done)), ..Default::default() }.encode_to_vec()), None);
        assert_eq!(game_of(&[18]), None);
        assert_eq!(game_of(&[18, 3, 8, 200]), None);
    }

    /// A client of a router with one engine, which is not there. Gives what it is sent.
    fn client() -> (Arc<Relay>, Arc<Mutex<Vec<Reply>>>) {
        let heard: Arc<Mutex<Vec<Reply>>> = Default::default();
        let to = heard.clone();
        let c = client_that(move |what| match what {
            packet::What::Reply(r) => lock(&to).push(*r),
            _ => panic!("no reply"),
        });
        (c, heard)
    }
    fn client_that(hears: impl Fn(packet::What) + Send + Sync + 'static) -> Arc<Relay> {
        client_of(1, hears)
    }
    fn client_of(engines: usize, hears: impl Fn(packet::What) + Send + Sync + 'static) -> Arc<Relay> {
        let out: Out = Arc::new(move |b| hears(Packet::decode_from_slice(&b[4..]).unwrap().what.unwrap()));
        let router = Arc::new(Router::of(vec!["127.0.0.1:1".into(); engines], None, Duration::from_secs(60)));
        Arc::new(Relay { router, out, socket: pair().0, hello: Default::default(), lines: (0..engines).map(|_| Default::default()).collect(), follows: Default::default() })
    }
    /// A connection, and its other end.
    fn pair() -> (TcpStream, TcpStream) {
        let on = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let one = TcpStream::connect(on.local_addr().unwrap()).unwrap();
        (one, on.accept().unwrap().0)
    }

    #[test]
    fn an_update_is_for_whoever_follows_that_game_there() {
        let heard: Arc<Mutex<Vec<(u32, u32)>>> = Default::default();
        let to = heard.clone();
        let c = client_that(move |what| match what {
            packet::What::Update(u) => lock(&to).push((u.game, u.n)),
            _ => panic!("no update"),
        });
        let sends = |i: usize, game: u32, n: u32| c.hand_on(i, &Packet { what: Some(packet::What::from(Update { game, n, ..Default::default() })), ..Default::default() }.encode_to_vec());
        lock(&c.follows).ask(1, 7, 0);
        sends(0, 7, 1);
        assert_eq!(lock(&c.follows).answered(0, 1, true), None);
        // The game it is of, one that it does not follow, and what another engine calls the same.
        for (n, (i, game)) in [(0, 7), (0, 8), (1, 7), (0, 7)].into_iter().enumerate() {
            sends(i, game, n as u32 + 2);
        }
        assert_eq!(*lock(&heard), [(7, 2), (7, 5)]);
    }

    #[test]
    fn the_client_only_hears_what_it_has_asked_for() {
        let (c, heard) = client();
        let sent = |c: &Relay| match &lock(&c.lines[0]).is {
            Is::Opening(all) => all.iter().map(|b| request(b).unwrap().id).collect::<Vec<_>>(),
            _ => panic!("not waiting"),
        };
        let engine = |id: u32, error: bool| {
            let mut r = Reply { id, ..Default::default() };
            if error {
                r.error = Error { text: "no".into(), ..Default::default() }.into();
            }
            c.hand_on(0, &Packet { what: Some(packet::What::from(r)), ..Default::default() }.encode_to_vec());
        };
        // The client has asked for two things, one of them by the number that the router would take.
        *lock(&c.lines[0]) = Line { is: Is::Opening(vec![]), asked: vec![(u32::MAX, By::Client), (1, By::Client)], own: 0 };
        c.unfollow(0, 7);
        assert_eq!(sent(&c), [u32::MAX - 1]);
        for (id, error) in [(u32::MAX - 1, false), (1, true), (u32::MAX, false)] {
            engine(id, error);
        }
        // Whatever the engine says to it is nothing to the client, which may take the same number next.
        c.unfollow(0, 8);
        let own = sent(&c)[1];
        lock(&c.lines[0]).asked.push((own, By::Client));
        engine(own, true);
        assert_eq!(lock(&heard).iter().map(|r| (r.id, r.error.is_set())).collect::<Vec<_>>(), [(1, true), (u32::MAX, false)]);
        engine(own, false);
        assert_eq!(lock(&heard).last().map(|r| (r.id, r.error.is_set())), Some((own, false)));
    }

    #[test]
    fn whoever_asked_an_engine_that_cannot_be_reached_is_told() {
        let (c, heard) = client();
        let asked = vec![(1, By::Client), (2, By::Router), (3, By::Host("one".into(), vec![])), (4, By::Client)];
        *lock(&c.lines[0]) = Line { is: Is::Opening(vec![]), asked, own: 0 };
        lock(&c.follows).ask(4, 7, 0);
        c.lost(0, &away("it is off"));
        assert_eq!(lock(&heard).iter().map(|r| (r.id, r.error.code.as_known())).collect::<Vec<_>>(), [1, 3, 4].map(|id| (id, Some(Code::CODE_AWAY))));
        assert_eq!(lock(&c.follows).at(7), None);
        let l = lock(&c.lines[0]);
        assert!(l.asked.is_empty() && matches!(l.is, Is::Closed));
    }

    #[test]
    fn an_engine_that_takes_no_new_games_is_not_asked_again() {
        let (c, heard) = client();
        c.router.heard(0, serde_json::json!({"name": "a", "closing": false})).unwrap();
        for (id, code) in [(1, Code::CODE_BAD_DECK), (2, Code::CODE_FULL)] {
            *lock(&c.lines[0]) = Line { is: Is::Opening(vec![]), asked: vec![(id, By::Host("one".into(), vec![1]))], own: 0 };
            let r = Reply { id, error: Error { code: code.into(), text: "it says no".into(), ..Default::default() }.into(), ..Default::default() };
            c.hand_on(0, &Packet { what: Some(packet::What::from(r)), ..Default::default() }.encode_to_vec());
        }
        assert!(lock(&c.lines[0]).asked.is_empty());
        assert_eq!(lock(&heard).iter().map(|r| r.error.text.clone()).collect::<Vec<_>>(), ["it says no", "no engine takes new tables now"]);
    }

    #[test]
    fn a_game_that_another_engine_was_asked_for_meanwhile_does_not_begin_here_too() {
        for again in [true, false] {
            let answers: Arc<Mutex<Vec<packet::What>>> = Default::default();
            let to = answers.clone();
            let c = client_of(2, move |what| lock(&to).push(what));
            for (i, name) in ["a", "b"].iter().enumerate() {
                c.router.heard(i, serde_json::json!({"name": name, "closing": false, "threads": 1})).unwrap();
            }
            // One engine takes long to answer, and three requests wait for it.
            let body = |id: u32| Request { id, ..Default::default() }.encode_to_vec();
            assert_eq!(c.router.start("one"), Place::At(0));
            let asked = vec![(1, By::Client), (2, By::Host("one".into(), body(2))), (3, By::Host("two".into(), body(3)))];
            *lock(&c.lines[0]) = Line { is: Is::Opening([1, 2, 3].map(body).into()), asked, own: 0 };
            lock(&c.lines[1]).is = Is::Opening(vec![]);
            // The host asks for a game once more, by another connection that cannot be made. Then the next time
            // it may be the other engine's, and somebody else has asked that one.
            c.router.forget("one", None);
            if again {
                c.router.closes(0);
                assert_eq!(c.router.start("one"), Place::At(1));
            }
            let (to, mut engine) = pair();
            c.opened(0, BufReader::new(to.try_clone().unwrap()), to).unwrap();
            let waits = |i: usize| lock(&c.lines[i]).asked.iter().map(|a| a.0).collect::<Vec<_>>();
            let (here, there) = if again { (vec![1, 3], vec![2]) } else { (vec![1, 2, 3], vec![]) };
            assert_eq!((waits(0), waits(1)), (here.clone(), there.clone()));
            let Is::Opening(first) = &lock(&c.lines[1]).is else { panic!("it was not to be made") };
            assert_eq!(*first, there.into_iter().map(body).collect::<Vec<_>>());
            // Nor is it sent there now that there is a connection.
            let late = c.give(0, 4, By::Host("one".into(), body(4)), &body(4));
            assert_eq!(late.map_err(|e| e.code), if again { Err(Code::CODE_AWAY) } else { Ok(false) });
            engine.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let got = here.iter().copied().chain((!again).then_some(4)).map(|_| request(&read(&mut engine, 1 << 20).unwrap().unwrap()).unwrap().id);
            assert_eq!(got.collect::<Vec<_>>(), if again { here } else { vec![1, 2, 3, 4] });
            assert!(lock(&answers).is_empty());
        }
    }

    #[test]
    fn only_a_host_has_the_router_keep_a_token() {
        let (c, _) = client();
        let start = Request { id: 1, what: Some(crate::proto::Start { token: "one".into(), ..Default::default() }.into()), ..Default::default() };
        let raw = start.encode_to_vec();
        let said = |host| c.handle(start.clone(), &raw, host).unwrap_err().code;
        // No engine was asked: there is none.
        assert_eq!((said(false), said(true)), (Code::CODE_NOT_ALLOWED, Code::CODE_AWAY));
    }

    #[test]
    fn a_client_follows_so_many_games_and_no_more() {
        let mut f = Follows::default();
        for n in 1..=FOLLOWS as u32 {
            assert!(!f.is_full(n) && !f.is_full(100));
            f.ask(n, n, n as usize % 3);
            f.answered(n as usize % 3, n, n % 2 == 0);
            if n % 2 == 1 {
                // It was refused, and is asked for again.
                f.ask(n, n, 0);
            }
        }
        // By a number in use it may follow another.
        assert!(f.is_full(100) && !f.is_full(1) && !f.is_full(2));
        f.end(2);
        assert!(!f.is_full(100));
    }

    #[test]
    fn only_so_much_waits_for_an_engine_that_does_not_answer() {
        let mut l = Line { is: Is::Opening(vec![]), ..Default::default() };
        let b = vec![0; WAITING / 2];
        assert!(l.send(&b).is_ok() && l.send(&b).is_ok());
        assert_eq!(l.send(b"x").unwrap_err().code, Code::CODE_AWAY);
        l.is = Is::Closed;
        assert!(l.send(b"x").is_err());
    }

    #[test]
    fn a_game_ends_when_another_may_be_followed_by_its_number() {
        let mut f = Follows::default();
        f.ask(1, 7, 0);
        assert_eq!((f.at(7), f.at(8)), (Some(0), None));
        assert_eq!(f.answered(0, 1, true), None);
        // The next one is refused, and the first goes on.
        f.ask(2, 7, 1);
        assert_eq!((f.at(7), f.by[&7].1), (Some(1), 0));
        f.answered(1, 2, false);
        assert_eq!(f.at(7), Some(0));
        // The one after that is not.
        f.ask(3, 7, 1);
        assert_eq!(f.answered(0, 3, true), None);
        assert_eq!(f.answered(1, 3, true), Some((7, 0)));
        assert_eq!(f.by[&7].1, 1);
        // On the same engine it is the engine's to end the first.
        f.ask(4, 7, 1);
        assert_eq!(f.answered(1, 4, true), None);
        f.ask(5, 7, 2);
        assert_eq!(f.end(7), [1, 2]);
        assert_eq!((f.at(7), f.answered(2, 5, false)), (None, None));
    }

    #[test]
    fn the_game_asked_for_last_is_followed_whoever_answers_first() {
        // From one engine to another and back, before either has answered.
        let there_and_back = || {
            let mut f = Follows::default();
            f.ask(1, 7, 0);
            f.answered(0, 1, true);
            f.ask(2, 7, 1);
            f.ask(3, 7, 0);
            f
        };
        let mut f = there_and_back();
        assert_eq!(f.answered(1, 2, true), None);
        assert_eq!((f.by[&7].1, f.at(7)), (1, Some(0)));
        assert_eq!(f.answered(0, 3, true), Some((7, 1)));
        assert_eq!(f.by[&7].1, 0);
        // The other way round, and if the last is refused.
        let mut f = there_and_back();
        assert_eq!(f.answered(0, 3, true), None);
        assert_eq!(f.answered(1, 2, true), Some((7, 1)));
        assert_eq!((f.by[&7].1, f.at(7)), (0, Some(0)));
        let mut f = there_and_back();
        f.answered(1, 2, true);
        assert_eq!(f.answered(0, 3, false), Some((7, 0)));
        assert_eq!((f.by[&7].1, f.at(7)), (1, Some(1)));
        // Two others, and the last answers first.
        let mut f = there_and_back();
        f.ask(4, 7, 2);
        assert_eq!(f.answered(2, 4, true), None);
        assert_eq!(f.answered(1, 2, true), Some((7, 1)));
        assert_eq!(f.answered(0, 3, true), Some((7, 0)));
        assert_eq!((f.by[&7].1, f.at(7)), (2, Some(2)));
    }
}
