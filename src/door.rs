//! Where clients of the new protocol come in: each connection, what it may do, and what it asks
//! for. See proto/convoke.proto.
use crate::desk::{framed, lock, Follower, Out};
use crate::diary::Keys;
use crate::game::{self, Rules, Seat};
use crate::ids::random;
use crate::live::Live;
use crate::post::{same, sender};
use crate::proto::{self, packet, reply, request::What, Code, Deck, Packet, Reply, Request};
use crate::server::{Server, Table};
use buffa::Message;
use std::collections::HashMap;
use std::io::{BufReader, Read};
use std::net::{Shutdown, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What a connection begins with.
pub const MAGIC: &[u8; 4] = b"CVK2";
pub const VERSION: u32 = 1;
/// The longest request before it has said who it is, from a player, and from a host with its decks.
const LONGEST: [usize; 3] = [4 << 10, 256 << 10, 8 << 20];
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
    follows: Arc<Mutex<Follows>>,
}
#[derive(Default)]
struct Follows {
    /// The games it follows by its numbers for them.
    by: HashMap<u32, Follow>,
    asked: u64,
}
#[derive(Clone)]
struct Follow {
    table: Arc<Table>,
    /// From which eye.
    eye: usize,
    /// Which of its requests this is. The same number may stand for another by the time this one is
    /// seen to.
    which: u64,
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
pub fn request(b: &[u8]) -> Result<Request, String> {
    buffa::DecodeOptions::new().with_recursion_limit(16).decode_from_slice::<Request>(b).map_err(|e| format!("not a request: {e}"))
}
/// The longest request there is from somebody of whom this is known.
pub fn longest(known: bool, host: bool) -> usize {
    if known { LONGEST[1 + host as usize] } else { LONGEST[0] }
}

/// Looks after a connection that has said it speaks this protocol, until it ends.
pub fn serve(server: Arc<Server>, mut from: BufReader<TcpStream>, socket: TcpStream) {
    let Some(out) = sender(&socket, b"") else { return };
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
    // One that is still to be seen to finds itself gone from here.
    let all = std::mem::take(&mut lock(&c.follows).by);
    all.into_iter().for_each(|(game, f)| f.table.unfollow(c.peer, game));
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
        if !h.client.is_empty() {
            eprintln!("[engine] {} has connected", said(&h.client));
        }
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
                let mut all = lock(&self.follows);
                if !self.host && all.by.len() >= FOLLOWS {
                    return no(Code::CODE_FULL, format!("you follow {FOLLOWS} games already"));
                }
                all.asked += 1;
                let which = all.asked;
                all.by.insert(f.r#as, Follow { table: t.clone(), eye, which });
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
                let follows = self.follows.clone();
                s.at(&t, move |live| {
                    // By now it may not want that any more, or not be there. Held until it is done, so
                    // that whoever ends it finds something to end.
                    let all = lock(&follows);
                    if all.by.get(&f.r#as).is_none_or(|x| x.which != which) {
                        return a.say(no(Code::CODE_NO_GAME, "you do not follow it any more"));
                    }
                    match live {
                        Some(l) => {
                            a.say(Ok(None));
                            l.follow(eye, by, f.stream, f.n);
                        }
                        None => a.say(no(Code::CODE_NO_GAME, "this game is gone")),
                    }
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
                self.tell(x.game, a, move |l, seat, heard| l.concede(seat, heard))
            }
            Some(What::Settings(x)) => {
                self.tell(x.game, a, move |l, seat, heard| l.set(seat, &x, heard))
            }
            Some(What::Attend(x)) => self.tell(x.game, a, |l, seat, heard| {
                l.attend(seat);
                heard();
            }),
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
    /// Has this done for whoever plays that game here. It is given what to call once it is sure to happen,
    /// also if the engine goes down over it.
    fn tell(&self, game: u32, a: &Answer, f: impl FnOnce(&mut Live, usize, &dyn Fn()) + Send + 'static) -> Result<Option<Option<reply::What>>, Refused> {
        let ((t, seat), a) = (self.seat(game)?, a.clone());
        self.server.at(&t, move |live| match live {
            Some(l) => f(l, seat, &|| a.say(Ok(None))),
            None => a.say(no(Code::CODE_NO_GAME, "this game is gone")),
        });
        Ok(None)
    }
    fn unfollow(&self, game: u32) {
        let was = lock(&self.follows).by.remove(&game);
        if let Some(f) = was {
            f.table.unfollow(self.peer, game);
        }
    }
    /// Which seat it plays in the game it knows by this number.
    fn seat(&self, game: u32) -> Result<(Arc<Table>, usize), Refused> {
        let Some(f) = lock(&self.follows).by.get(&game).cloned() else { return no(Code::CODE_NO_GAME, format!("you follow no game as {game}")) };
        if f.eye >= f.table.keys.as_ref().unwrap().seats.len() {
            return no(Code::CODE_NOT_ALLOWED, "you only watch this game");
        }
        Ok((f.table, f.eye))
    }
}
/// What somebody calls something, as one line of the log.
fn said(name: &str) -> String {
    format!("{:?}", name.chars().take(100).collect::<String>())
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
            match game::printing(s.program(), &line) {
                Some(_) => out.push(line),
                None => unknown.push(l.clone()),
            }
        }
        Ok(out)
    };
    if d.cards.iter().chain(&d.commanders).map(|l| l.count as u64).sum::<u64>() > 2000 || d.cards.len() + d.commanders.len() + d.stickers.len() > 2000 {
        return no(Code::CODE_BAD_REQUEST, "that is too many cards");
    }
    let deck = game::Deck { cards: read(&d.cards)?, commanders: read(&d.commanders)?, stickers: d.stickers.clone() };
    let faults = game::faults(s.program(), kind, &deck).map_err(|e| (Code::CODE_FAILED, e))?;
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
    let mut wrong: Vec<String> = vec![];
    for p in &x.seats {
        if p.name.trim().is_empty() || p.name.chars().count() > 60 || p.name.contains(['<', '>', '&']) || seats.iter().any(|s| s.name == p.name) {
            return no(Code::CODE_BAD_REQUEST, "every seat needs a name of its own, of up to 60 letters and without <, > or &");
        }
        let (deck, found) = look_at(s, &p.deck, &rules.deck)?;
        if !found.unknown.is_empty() || !found.faults.is_empty() {
            let mut why: Vec<String> = found.unknown.iter().map(|l| format!("there is no card {}", l.name)).collect();
            why.extend(found.faults);
            wrong.push(format!("{}: {}", p.name, why.join(". ")));
        }
        seats.push(Seat { name: p.name.clone(), deck, skill: (p.computer > 0).then_some(p.computer.min(10) as i32) });
    }
    if !wrong.is_empty() {
        return no(Code::CODE_BAD_DECK, wrong.join("\n"));
    }
    let key = || format!("{:016x}{:016x}", random(), random());
    let keys = Keys { open: x.open, seats: seats.iter().map(|_| key()).collect(), watch: key() };
    let t = s.table_for(rules, seats, keys.clone());
    let (s, it, a) = (s.clone(), t.clone(), a.clone());
    s.clone().at(&t, move |live| match s.start(&it, live) {
        Ok(()) => {
            let game = lock(&it.game).clone().unwrap_or_default();
            if !x.name.is_empty() {
                eprintln!("[engine] game {game} is {}", said(&x.name));
            }
            a.say(Ok(Some(proto::Started { game, keys: keys.seats, watch_key: keys.watch, ..Default::default() }.into())));
            let l = live.as_mut().unwrap();
            l.start();
            l.at(None);
            it.begun(l);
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
        // It is all there, and still too long.
        assert!(read(&mut &framed(b"abcd")[..], 3).unwrap_err().to_string().contains("a message of 4 bytes"));
        assert!(read(&mut from.to_vec().as_slice(), 3).unwrap_err().to_string().contains("a message of 9 bytes"));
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
        // Groups inside groups, which would go down one call for each. They are all closed again, so it
        // is only their number that is wrong.
        let nested = |n: usize| [vec![0x7B; n], vec![0x7C; n]].concat();
        assert!(request(&nested(8)).is_ok());
        assert!(request(&nested(40)).is_err());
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
