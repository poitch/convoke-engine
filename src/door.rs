//! Where clients of the new protocol come in: each connection, what it may do, and what it asks
//! for. See proto/convoke.proto.
use crate::desk::{framed, lock, Follower, Out};
use crate::diary::Keys;
use crate::game::{self, Rules, Seat};
use crate::ids::random;
use crate::proto::{self, packet, reply, request::What, Code, Deck, Packet, Reply, Request};
use crate::server::{same, Server, Table};
use buffa::Message;
use std::collections::HashMap;
use std::io::{BufReader, BufWriter, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What a connection begins with.
pub const MAGIC: &[u8; 4] = b"CVK2";
pub const VERSION: u32 = 1;
/// The longest request before it has said who it is, from a player, and from a host with its decks.
const LONGEST: [usize; 3] = [4 << 10, 256 << 10, 8 << 20];
/// A client that lets this many bytes gather is not reading any more.
const BEHIND: usize = 64 << 20;
/// How many games a client that is not a host can follow at once.
const FOLLOWS: usize = 32;

/// Why a request came to nothing.
#[derive(Debug)]
pub struct Refused {
    pub code: Code,
    pub text: String,
    /// Some of the words that would have done, if one was wanted.
    pub words: Vec<String>,
}
impl From<(Code, String)> for Refused {
    fn from((code, text): (Code, String)) -> Refused {
        Refused { code, text, words: vec![] }
    }
}
pub fn no<T>(code: Code, why: impl Into<String>) -> Result<T, Refused> {
    Err((code, why.into()).into())
}

/// Reads a message with its length in front. `None` if there is no more.
pub fn read(from: &mut impl Read, most: usize) -> std::io::Result<Option<Vec<u8>>> {
    let mut n = [0; 4];
    match from.read_exact(&mut n) {
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        r => r?,
    }
    let n = u32::from_be_bytes(n) as usize;
    if n > most {
        return Err(std::io::Error::other(format!("a message of {n} bytes")));
    }
    let mut b = vec![0; n];
    from.read_exact(&mut b)?;
    Ok(Some(b))
}

/// One client.
struct Client {
    server: Arc<Server>,
    peer: u64,
    host: bool,
    out: Out,
    /// The games it follows by its numbers for them, and from which eye.
    follows: Mutex<HashMap<u32, (Arc<Table>, usize)>>,
}
/// Answers one request.
#[derive(Clone)]
pub struct Answer {
    pub id: u32,
    pub out: Out,
}
impl Answer {
    pub fn say(&self, r: Result<Option<reply::What>, Refused>) {
        let r = match r {
            Ok(what) => Reply { id: self.id, what, ..Default::default() },
            Err(e) => Reply { id: self.id, error: proto::Error { code: e.code.into(), text: e.text, words: e.words, ..Default::default() }.into(), ..Default::default() },
        };
        (self.out)(framed(&Packet { what: Some(packet::What::from(r)), ..Default::default() }.encode_to_vec()));
    }
}

/// Whether whoever has connected speaks this protocol, going by the first thing they say. Somebody
/// who says nothing may only want to listen, by the old one.
pub fn speaks(from: &mut BufReader<TcpStream>, socket: &TcpStream) -> Option<bool> {
    let _ = socket.set_read_timeout(Some(Duration::from_millis(500)));
    let new = std::io::BufRead::fill_buf(from).is_ok_and(|b| b.first() == Some(&MAGIC[0]));
    let mut magic = [0; 4];
    if new {
        let _ = socket.set_read_timeout(Some(Duration::from_secs(10)));
        from.read_exact(&mut magic).ok().filter(|_| &magic == MAGIC)?;
    }
    let _ = socket.set_read_timeout(None);
    Some(new)
}
/// Sends what it is given to this socket, from a thread of its own, and hangs up on whoever does not
/// read it.
pub fn sender(socket: &TcpStream) -> Option<Out> {
    let (tx, rx) = channel::<Arc<[u8]>>();
    let held = Arc::new(AtomicUsize::new(0));
    let (to, own, sent) = (socket.try_clone().ok()?, socket.try_clone().ok()?, held.clone());
    std::thread::spawn(move || {
        let mut w = BufWriter::with_capacity(1 << 16, to);
        while let Ok(b) = rx.recv() {
            let mut next = Some(b);
            // Whatever has gathered goes out together.
            while let Some(b) = next {
                if w.write_all(&b).is_err() {
                    return;
                }
                sent.fetch_sub(b.len(), Ordering::Relaxed);
                next = rx.try_recv().ok();
            }
            if w.flush().is_err() {
                return;
            }
        }
    });
    Some(Arc::new(move |b| {
        if held.fetch_add(b.len(), Ordering::Relaxed) > BEHIND {
            let _ = own.shutdown(Shutdown::Both);
            return;
        }
        let _ = tx.send(b);
    }))
}
pub fn request(b: &[u8]) -> Result<Request, String> {
    buffa::DecodeOptions::new().with_recursion_limit(16).decode_from_slice::<Request>(b).map_err(|e| format!("not a request: {e}"))
}
/// The longest request there is from somebody of whom this is known.
pub fn longest(known: bool, host: bool) -> usize {
    if known { LONGEST[1 + host as usize] } else { LONGEST[0] }
}

/// Looks after a connection that has said it speaks this protocol, until it ends.
pub fn serve(server: Arc<Server>, mut from: BufReader<TcpStream>, socket: TcpStream) {
    let Some(out) = sender(&socket) else { return };
    let mut c = Client { peer: server.peer(), server, host: false, out, follows: Default::default() };
    let _ = socket.set_read_timeout(Some(Duration::from_secs(10)));
    let mut known = false;
    // Until it has said what it may do it gets nothing, and not much is read of what it says.
    while let Ok(Some(b)) = read(&mut from, longest(known, c.host)) {
        let (id, what) = match request(&b) {
            Ok(r) => (r.id, r.what),
            Err(e) => {
                Answer { id: 0, out: c.out.clone() }.say(no(Code::CODE_BAD_REQUEST, e));
                break;
            }
        };
        let answer = Answer { id, out: c.out.clone() };
        if known {
            c.handle(what, answer);
            continue;
        }
        match c.hello(what) {
            Ok(w) => {
                known = true;
                let _ = socket.set_read_timeout(None);
                answer.say(Ok(Some(w.into())));
            }
            Err(e) => {
                answer.say(Err(e));
                break;
            }
        }
    }
    for (game, (t, _)) in c.follows.lock().unwrap().drain() {
        t.unfollow(c.peer, game);
    }
    // What was said last is still to be sent, and then this end is closed as well.
    drop(c);
    std::thread::sleep(Duration::from_millis(200));
    let _ = socket.shutdown(Shutdown::Both);
}

impl Client {
    fn hello(&mut self, what: Option<What>) -> Result<proto::Welcome, Refused> {
        let Some(What::Hello(h)) = what else { return no(Code::CODE_BAD_REQUEST, "say hello first") };
        if h.version == 0 {
            return no(Code::CODE_BAD_REQUEST, "which version?");
        }
        let c = self.server.config();
        self.host = match &c.key {
            None => true,
            Some(k) if same(&h.key, k) => true,
            Some(_) if h.key.is_empty() && c.players => false,
            Some(_) => return no(Code::CODE_NOT_ALLOWED, "this engine wants its key"),
        };
        Ok(proto::Welcome { version: VERSION.min(h.version), engine: c.name.clone(), cards: include_str!("../xmage.version").trim().into(), host: self.host, ..Default::default() })
    }

    fn handle(&self, what: Option<What>, a: Answer) {
        match self.go(what, &a) {
            Ok(Some(r)) => a.say(Ok(r)),
            // It is said elsewhere.
            Ok(None) => {}
            Err(e) => a.say(Err(e)),
        }
    }
    fn go(&self, what: Option<What>, a: &Answer) -> Result<Option<Option<reply::What>>, Refused> {
        let hosts = || if self.host { Ok(()) } else { no(Code::CODE_NOT_ALLOWED, "only a host can do that") };
        let s = &self.server;
        match what {
            None => no(Code::CODE_BAD_REQUEST, "nothing in it that this version knows"),
            Some(What::Hello(_)) => no(Code::CODE_BAD_REQUEST, "you have said hello"),
            Some(What::Status(_)) => {
                hosts()?;
                Ok(Some(Some(s.about().into())))
            }
            Some(What::Check(c)) => {
                hosts()?;
                let (s, a) = (s.clone(), a.clone());
                // Work for a thread with the stack for it.
                self.server.later(Box::new(move || {
                    a.say(rules(2, "", &c.deck_type).and_then(|r| look_at(&s, &c.deck, &r.deck)).map(|r| Some(r.1.into())));
                }));
                Ok(None)
            }
            Some(What::Start(x)) => {
                hosts()?;
                let (s, a) = (s.clone(), a.clone());
                self.server.later(Box::new(move || {
                    if let Err(e) = start(&s, *x, &a) {
                        a.say(Err(e));
                    }
                }));
                Ok(None)
            }
            Some(What::Follow(f)) => {
                if f.r#as == 0 {
                    return no(Code::CODE_BAD_REQUEST, "`as` has to be a number that is not 0");
                }
                let t = s.played(&f.game).ok_or_else(|| (Code::CODE_NO_GAME, s.none("game", &f.game)))?;
                let keys = t.keys.as_ref().unwrap();
                let seats = keys.seats.len();
                let eye = match f.seat {
                    Some(0) if self.host => seats,
                    Some(n) if self.host && n as usize <= seats => n as usize - 1,
                    Some(_) if self.host => return no(Code::CODE_BAD_REQUEST, format!("there are {seats} seats")),
                    // Every key is looked at, so that the time it takes says nothing.
                    _ => match keys.seats.iter().chain([&keys.watch]).enumerate().filter(|k| same(k.1, &f.key)).map(|k| k.0).last() {
                        Some(i) => i,
                        None => return no(Code::CODE_NOT_ALLOWED, "that is not one of this game's keys"),
                    },
                };
                self.unfollow(f.r#as);
                let mut all = self.follows.lock().unwrap();
                if !self.host && all.len() >= FOLLOWS {
                    return no(Code::CODE_FULL, format!("you follow {FOLLOWS} games already"));
                }
                all.insert(f.r#as, (t.clone(), eye));
                drop(all);
                let (a, by) = (a.clone(), Follower { peer: self.peer, game: f.r#as, out: self.out.clone() });
                s.wanted(&t);
                // The computers may be long at it. Meanwhile the desk has what was shown last, or shows
                // it with the next thing that happens.
                if s.at_work(&t) {
                    let mut desk = lock(&t.desk);
                    if desk.has_begun() {
                        a.say(Ok(None));
                        let shown = desk.follow(eye, by, f.stream, f.n);
                        drop(desk);
                        s.at(&t, move |live| if let Some(l) = live.as_mut().filter(|_| !shown) { l.joined() });
                        return Ok(None);
                    }
                }
                s.at(&t, move |live| match live {
                    Some(l) => {
                        a.say(Ok(None));
                        l.follow(eye, by, f.stream, f.n);
                    }
                    None => a.say(no(Code::CODE_NO_GAME, "this game is gone")),
                });
                Ok(None)
            }
            Some(What::Unfollow(u)) => {
                self.unfollow(u.game);
                Ok(Some(None))
            }
            Some(What::Answer(x)) => {
                let (t, seat) = self.seat(x.game)?;
                let a = a.clone();
                s.at(&t, move |live| {
                    let r = match live {
                        Some(l) => l.pick(seat, &x, || a.say(Ok(None))),
                        None => no(Code::CODE_NO_GAME, "this game is gone"),
                    };
                    if let Err(e) = r {
                        a.say(Err(e));
                    }
                });
                Ok(None)
            }
            Some(What::Concede(x)) => {
                let (t, seat) = self.seat(x.game)?;
                s.at(&t, move |live| live.iter_mut().for_each(|l| l.concede(seat)));
                Ok(Some(None))
            }
            Some(What::Settings(x)) => {
                let (t, seat) = self.seat(x.game)?;
                s.at(&t, move |live| live.iter_mut().for_each(|l| l.set(seat, &x)));
                Ok(Some(None))
            }
            Some(What::Attend(x)) => {
                let (t, seat) = self.seat(x.game)?;
                s.at(&t, move |live| live.iter_mut().for_each(|l| l.attend(seat)));
                Ok(Some(None))
            }
            Some(What::Stop(x)) => {
                hosts()?;
                let t = s.played(&x.game).ok_or_else(|| (Code::CODE_NO_GAME, s.none("game", &x.game)))?;
                s.drop_table(&t);
                s.at(&t, move |live| {
                    if let Some(l) = live {
                        l.stop("The game was stopped");
                    }
                    *live = None;
                });
                Ok(Some(None))
            }
        }
    }
    fn unfollow(&self, game: u32) {
        if let Some((t, _)) = self.follows.lock().unwrap().remove(&game) {
            t.unfollow(self.peer, game);
        }
    }
    /// Which seat it plays in the game it knows by this number.
    fn seat(&self, game: u32) -> Result<(Arc<Table>, usize), Refused> {
        let all = self.follows.lock().unwrap();
        let Some((t, eye)) = all.get(&game) else { return no(Code::CODE_NO_GAME, format!("you follow no game as {game}")) };
        if *eye >= t.keys.as_ref().unwrap().seats.len() {
            return no(Code::CODE_NOT_ALLOWED, "you only watch this game");
        }
        Ok((t.clone(), *eye))
    }
}

fn rules(seats: usize, game: &str, deck: &str) -> Result<Rules, Refused> {
    let mut r = Rules::commander(seats);
    if !game.is_empty() {
        r.game = game.into();
    }
    if !deck.is_empty() {
        r.deck = deck.into();
    }
    if !game::DECKS.iter().any(|d| d.0 == r.deck) {
        return no(Code::CODE_BAD_REQUEST, format!("no deck type {}", r.deck));
    }
    let Some(g) = game::GAMES.iter().find(|g| g.0 == r.game) else { return no(Code::CODE_BAD_REQUEST, format!("no game type {}", r.game)) };
    if !(g.2..=g.3).contains(&seats) {
        return no(Code::CODE_BAD_REQUEST, format!("{} is for {} to {} players", g.0, g.2, g.3));
    }
    Ok(r)
}
/// The deck as the game takes it, and what is wrong with it.
fn look_at(s: &Server, d: &Deck, kind: &str) -> Result<(game::Deck, proto::Checked), Refused> {
    let mut unknown = vec![];
    let mut read = |all: &[proto::Line]| -> Result<Vec<game::Line>, Refused> {
        let some = |t: &str| (!t.is_empty()).then(|| t.to_string());
        let mut out = vec![];
        for l in all {
            let line = game::Line { count: l.count, name: l.name.clone(), set: some(&l.set.to_uppercase()), number: some(&l.number) };
            if game::printing(s.program(), &line).is_none() {
                unknown.push(l.clone());
            }
            out.push(line);
        }
        Ok(out)
    };
    if d.cards.iter().chain(&d.commanders).map(|l| l.count as u64).sum::<u64>() > 2000 || d.cards.len() + d.commanders.len() + d.stickers.len() > 2000 {
        return no(Code::CODE_BAD_REQUEST, "that is too many cards");
    }
    let deck = game::Deck { cards: read(&d.cards)?, commanders: read(&d.commanders)?, stickers: d.stickers.clone() };
    let faults = if unknown.is_empty() { game::faults(s.program(), kind, &deck).map_err(|e| (Code::CODE_FAILED, e))? } else { vec![] };
    Ok((deck, proto::Checked { unknown, faults, ..Default::default() }))
}

/// Deals a game. It says so itself, before the game goes on.
fn start(s: &Arc<Server>, x: proto::Start, a: &Answer) -> Result<(), Refused> {
    if s.is_closing() {
        return no(Code::CODE_FULL, "this engine takes no new games");
    }
    let mut rules = rules(x.seats.len(), &x.game_type, &x.deck_type)?;
    if let Some(n) = x.free_mulligans {
        rules.free_mulligans = n.min(100) as i32;
    }
    rules.plain = true;
    rules.name = if x.name.is_empty() { "game".into() } else { x.name.chars().take(100).collect() };
    if x.seats.iter().all(|s| s.computer > 0) {
        return no(Code::CODE_BAD_REQUEST, "a game needs at least one person");
    }
    let mut seats: Vec<Seat> = vec![];
    for p in &x.seats {
        if p.name.trim().is_empty() || p.name.chars().count() > 60 || p.name.contains(['<', '>', '&']) || seats.iter().any(|s| s.name == p.name) {
            return no(Code::CODE_BAD_REQUEST, "every seat needs a name of its own, of up to 60 letters and without <, > or &");
        }
        let (deck, found) = look_at(s, &p.deck, &rules.deck)?;
        if !found.unknown.is_empty() || !found.faults.is_empty() {
            let mut why: Vec<String> = found.unknown.iter().map(|l| format!("there is no card {}", l.name)).collect();
            why.extend(found.faults);
            return no(Code::CODE_BAD_DECK, format!("{}: {}", p.name, why.join(". ")));
        }
        seats.push(Seat { name: p.name.clone(), deck, skill: (p.computer > 0).then_some(p.computer.min(10) as i32) });
    }
    let key = || format!("{:016x}{:016x}", random(), random());
    let keys = Keys { open: x.open, seats: seats.iter().map(|_| key()).collect(), watch: key() };
    let t = s.table_for(rules, seats, keys.clone());
    let (s, it, a) = (s.clone(), t.clone(), a.clone());
    s.clone().at(&t, move |live| match s.start(&it, live) {
        Ok(()) => {
            let game = it.game.lock().unwrap().clone().unwrap_or_default();
            a.say(Ok(Some(proto::Started { game, keys: keys.seats, watch_key: keys.watch, ..Default::default() }.into())));
            let l = live.as_mut().unwrap();
            l.start();
            l.at(None);
            it.stands(l, 0);
        }
        Err(e) => {
            s.drop_table(&it);
            a.say(no(Code::CODE_FAILED, e));
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_only_read_if_it_may_be_that_long() {
        let b = [&framed(b"abc")[..], &framed(b"")[..], &9u32.to_be_bytes()[..], b"cut"].concat();
        let mut from = &b[..];
        assert_eq!(read(&mut from, 3).unwrap().unwrap(), b"abc");
        assert_eq!(read(&mut from, 3).unwrap().unwrap(), b"");
        assert!(read(&mut from.to_vec().as_slice(), 3).is_err());
        assert!(read(&mut from, 9).is_err());
        assert!(read(&mut &b""[..], 9).unwrap().is_none());
        assert!(longest(false, true) < longest(true, false) && longest(true, false) < longest(true, true));
    }

    #[test]
    fn what_is_no_request_is_refused() {
        assert!(request(&[0xFF; 20]).is_err());
        assert_eq!(request(b"").unwrap().what, None);
        let r = Request { id: 7, what: Some(proto::Unfollow { game: 3, ..Default::default() }.into()), ..Default::default() };
        assert_eq!(request(&r.encode_to_vec()).unwrap(), r);
        // Groups inside groups, which would go down one call for each.
        assert!(request(&[0x7B; 5000]).is_err());
    }

    #[test]
    fn the_kind_and_size_of_a_game_are_checked() {
        assert!(rules(4, "", "").is_ok());
        for (n, game, deck) in [(0, "", ""), (1, "", ""), (99, "", ""), (4, "Chess", ""), (4, "", "Tarot")] {
            assert!(matches!(rules(n, game, deck), Err(Refused { code: Code::CODE_BAD_REQUEST, .. })), "{n} {game} {deck}");
        }
    }
}
