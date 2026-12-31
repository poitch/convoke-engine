//! What everyone at a game has been shown, and what each is sent to get from there to how it is now.
//!
//! There is an eye for every seat and one for all who only watch. Whoever follows the game looks
//! through one of them, and all who share it are sent the same bytes. An eye has its own numbers
//! for things and for cards, so that nothing can be learned from a number about what others see.
use crate::ask::{self, Open, Said};
use crate::auto::Cards;
use crate::game::Question;
use crate::flags;
use crate::ids::random;
use crate::proto::{event::Kind, Ask, Event, Object, Over, Player, State, Until, Update, Words, Zone};
use crate::see::{self, Eyes, Known, Moment, Reader, Rounds, Seen, WATCH};
use crate::squash::{self, num, squash, unsquash};
use crate::state;
use crate::vm::run::{id_parse, Vm, R};
use crate::vm::value::V;
use buffa::Message;
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// How much of the log somebody who comes later is sent.
const LOG: usize = 200;
/// How many updates back somebody who was cut off can go on from.
const RECENT: usize = 20;
/// How many words for one player alone wait for them, the last ones.
const WORDS: usize = 50;

/// Looks at the open question before anybody is shown it, and may have the answer.
pub type Say<'a> = &'a mut dyn FnMut(&mut Open, &Moment, Cards, bool) -> Option<Said>;

/// Somebody goes round a loop. The log says that once, and how often.
#[derive(Default)]
struct Going {
    who: String,
    /// The rounds that have not been told of.
    rounds: u32,
    /// What was said in this one, which is dropped if it was all said before.
    held: Vec<Event>,
    known: FxHashSet<String>,
}
/// Which loop a move was a part of, the first being 1, and in which round of it, as the diary says it.
#[derive(Clone, Debug, PartialEq)]
pub struct Lap {
    pub who: String,
    pub which: u32,
    pub round: u32,
}
impl Lap {
    pub fn write(&self) -> serde_json::Value {
        serde_json::json!([self.who, self.which, self.round])
    }
    pub fn read(v: &serde_json::Value) -> Option<Lap> {
        let n = |i: usize| v[i].as_u64().and_then(|n| u32::try_from(n).ok());
        Some(Lap { who: v[0].as_str()?.into(), which: n(1)?, round: n(2).filter(|n| *n <= crate::round::MOST)? })
    }
}
/// What a line says, but for the numbers in it.
fn gist(e: &Event) -> String {
    e.words.iter().flat_map(|w| w.text.chars()).filter(|c| !c.is_ascii_digit()).collect()
}

/// Where a follower's packets go.
pub type Out = Arc<dyn Fn(Arc<[u8]>) + Send + Sync>;
pub struct Follower {
    /// Its connection.
    pub peer: u64,
    /// What it calls this game.
    pub game: u32,
    pub out: Out,
}

#[derive(Default)]
struct Eye {
    followers: Vec<Follower>,
    /// 0 until something is sent, and again once nobody has kept up with it.
    stream: u32,
    n: u32,
    /// What things are called here, and the last number given out.
    numbers: FxHashMap<u32, u32>,
    last: u32,
    /// The same for the ways a card reads.
    cards: FxHashMap<u32, u32>,
    last_card: u32,
    /// In which order things came to be seen from here: when the desk says each came, and its number.
    /// The desk's own would tell how much happens that nobody sees from here.
    came: FxHashMap<u32, (u32, u32)>,
    last_came: u32,
    /// What they have, without the cards.
    now: State,
    /// The things in it of which they see only the back, by the game's ids.
    backs: FxHashSet<u32>,
    /// Not told yet: the last lines of the log, and among them what is for this seat alone, which says so.
    news: Vec<(Event, bool)>,
    /// The last number that each line of the log before those may give: the last there was when it was
    /// told. It is that of the last player if nobody had looked from here by then, or if the line came
    /// without the game, as that could not be read.
    given: VecDeque<u32>,
    asked: Option<Ask>,
    /// The same question in the game's terms. It can be read again.
    open: Option<Open>,
    over: bool,
    /// They were told what was said without being shown the game, which could not be read.
    stale: bool,
    /// Until when they pass, as they have been told.
    passing: Until,
    recent: VecDeque<(u32, Arc<[u8]>)>,
    /// What a client makes of all that. Only when checking.
    mirror: Option<State>,
}

/// Whether the past is being made again, from a game's diary.
#[derive(Default)]
pub struct Replay {
    /// It is, so nobody is shown anything. Only the log is written.
    pub quiet: bool,
    /// This is known to have come to its end back then.
    pub ended: bool,
    /// These seats are known to have been told what came of it for them alone.
    pub told: Eyes,
    /// When this happened, if that was not just now.
    pub clock: Option<u64>,
}
impl Replay {
    /// Whether what comes of this is in the server's log already. By the old protocol everyone was told
    /// as well.
    pub fn is_old(&self) -> bool {
        self.quiet && self.ended
    }
    /// When this happens or happened, in seconds since 1970.
    pub fn time(&self) -> u64 {
        self.clock.unwrap_or_else(crate::live::now)
    }
}

#[derive(Default)]
pub struct Desk {
    /// What the server calls this game.
    pub name: String,
    /// The players in the order they sit, and their names.
    seats: Vec<u32>,
    names: Vec<String>,
    /// Whoever watches sees every hand.
    open: bool,
    /// What the game's ids are hidden with.
    secret: u64,
    pub replay: Replay,
    /// Whether an error was told in this game.
    pub wrong: bool,
    known: Known,
    /// The turns before the move that is being made.
    before: Rounds,
    log: VecDeque<Event>,
    /// Where each thing is and when it came there, counted.
    came: FxHashMap<u32, (i32, u32)>,
    last: u32,
    eyes: Vec<Eye>,
    /// Until when each seat passes.
    pub passing: Vec<Until>,
    going: Option<Going>,
    /// How many loops there have been.
    loops: u32,
    over: Option<Over>,
    /// Most of this as bytes, while the game sleeps.
    small: Option<Box<[u8]>>,
    checking: bool,
}

/// Time spent on reading questions, on reading the game, and on what to send, and how often. For the
/// benchmark, in nanoseconds.
static SPENT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
/// The same in milliseconds.
pub fn spent() -> [u64; 4] {
    let n = |i: usize| SPENT[i].load(Ordering::Relaxed);
    [n(0) / 1_000_000, n(1) / 1_000_000, n(2) / 1_000_000, n(3)]
}
fn spend(on: usize, since: &mut std::time::Instant) {
    let now = std::time::Instant::now();
    SPENT[on].fetch_add((now - *since).as_nanos() as u64, Ordering::Relaxed);
    *since = now;
}

/// A panic while something was held does not spoil it for good. What one game did would otherwise
/// be the end of all the others.
pub fn lock<T: ?Sized>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A packet with its length in front.
pub fn framed(body: &[u8]) -> Arc<[u8]> {
    frame(&[], body)
}
/// The same for a packet in two pieces. They are copied once, as there is one for every follower.
fn frame(head: &[u8], rest: &[u8]) -> Arc<[u8]> {
    let n = head.len() + rest.len();
    let mut out: Arc<[u8]> = std::iter::repeat_n(0, 4 + n).collect();
    let (len, body) = Arc::get_mut(&mut out).unwrap().split_at_mut(4);
    len.copy_from_slice(&(n as u32).to_be_bytes());
    body[..head.len()].copy_from_slice(head);
    body[head.len()..].copy_from_slice(rest);
    out
}
/// The packet for an update that is written already, but for what the follower calls the game.
fn packet(game: u32, update: &[u8]) -> Arc<[u8]> {
    let mut about = vec![8];
    num(&mut about, game.into());
    let mut head = vec![18];
    num(&mut head, (about.len() + update.len()) as u64);
    head.extend(about);
    frame(&head, update)
}

/// Splits a line of XMage's log into its words and what they name. `id` reads the game's ids.
fn words(t: &str, id: impl Fn(&str) -> Option<u32>, player: impl Fn(&str) -> u32) -> Vec<Words> {
    let mut out: Vec<Words> = vec![];
    let mut add = |text: String, object: u32| match out.last_mut() {
        _ if text.is_empty() => {}
        Some(w) if w.object == 0 && object == 0 => w.text += &text,
        _ => out.push(Words { text, object, ..Default::default() }),
    };
    let mut rest = t;
    while let Some(i) = rest.find("<font") {
        add(see::unmarked(&rest[..i]), 0);
        let (Some(a), Some(b)) = (rest[i..].find('>'), rest[i..].find("</font>")) else { break };
        let (tag, name) = (&rest[i..i + a], see::unmarked(&rest[i + a + 1..(i + b).max(i + a + 1)]));
        let object = tag.split_once("object_id='").and_then(|x| id(x.1.get(..36)?));
        let object = object.unwrap_or_else(|| player(&name));
        rest = &rest[i + b + 7..];
        if see::short_id(rest) {
            rest = &rest[6..];
        }
        add(name, object);
    }
    add(see::unmarked(rest), 0);
    out
}

impl Desk {
    pub fn new(open: bool) -> Desk {
        Desk { open, checking: flags::trials().unwrap_or_default().check, ..Default::default() }
    }
    /// Begins the game, or begins it again. Whoever follows it goes on following.
    pub fn begin(&mut self, seats: &[u32], names: &[String], secret: u64) {
        let mut eyes: Vec<Eye> = std::mem::take(&mut self.eyes).into_iter().map(|e| Eye { followers: e.followers, ..Default::default() }).collect();
        eyes.resize_with(seats.len() + 1, Eye::default);
        *self = Desk { seats: seats.into(), names: names.into(), passing: vec![Until::default(); seats.len()], eyes, open: self.open, secret, checking: self.checking, wrong: self.wrong, ..Default::default() };
    }
    /// Whether there is anything to be followed here: a game, or why there is none.
    pub fn has_begun(&self) -> bool {
        !self.seats.is_empty() || self.over.is_some()
    }
    fn bit(&self, eye: usize) -> Eyes {
        if eye < self.seats.len() { 1 << eye } else { WATCH }
    }
    /// The eye for those who watch is the one after the last seat's. Whoever follows gets what there is to
    /// have from here. Says whether that is all, as nothing has to be read first.
    pub fn follow(&mut self, eye: usize, f: Follower, stream: u32, n: u32) -> bool {
        self.wake();
        if self.eyes.len() <= eye {
            self.eyes.resize_with(eye + 1, Eye::default);
        }
        let e = &mut self.eyes[eye];
        let current = e.stream != 0;
        if current && stream == e.stream && n <= e.n && (n == e.n || e.recent.front().is_some_and(|r| r.0 <= n + 1)) {
            e.recent.iter().filter(|r| r.0 > n).for_each(|r| (f.out)(packet(f.game, &r.1)));
        } else if current {
            // Cards that nothing has now will get a new number if they come back.
            let used: FxHashSet<u32> = e.now.objects.iter().filter_map(|o| o.card).collect();
            e.cards.retain(|_, n| used.contains(n));
            let state = State { whole: true, cards: e.all_cards(&self.known), ..e.now.clone() };
            // What nobody here has been told yet comes with the next update, to this one as well.
            let u = Update {
                stream: e.stream, n: e.n, state: state.into(), events: e.told(&self.log),
                ask: e.asked.clone().map_or(Default::default(), Into::into),
                over: self.over.as_ref().filter(|_| e.over).map_or(Default::default(), |o| over(o, &e.numbers).into()),
                passing: (e.passing != Until::UNTIL_UNSPECIFIED).then(|| e.passing.into()), ..Default::default()
            };
            (f.out)(packet(f.game, &u.encode_to_vec()));
        }
        e.followers.push(f);
        // Maybe it can be read by now.
        current && !e.stale && !e.owes()
    }
    pub fn unfollow(&mut self, peer: u64, game: u32) {
        self.eyes.iter_mut().for_each(|e| e.followers.retain(|f| (f.peer, f.game) != (peer, game)));
    }

    /// A move is about to be made.
    pub fn moves(&mut self) {
        self.before.clone_from(&self.known.rounds);
    }
    /// It came to nothing, and was taken back.
    pub fn takes_back(&mut self) {
        self.known.rounds.clone_from(&self.before);
    }
    /// Keeps count of the turns. Has to come at least once in each.
    pub fn tick(&mut self, vm: &mut Vm, game: &V) -> R<()> {
        let state = vm.call_str(game, "getState", &[])?;
        let extra = vm.call_str(&state, "isExtraTurn", &[])?.truthy();
        // Whose turn comes next may be asked something before it begins, and then it counts as theirs.
        let who = vm.call_str(&state, if extra { "getActivePlayerId" } else { "getPlayerByOrderId" }, &[])?;
        let n = vm.call_str(&state, "getTurnNum", &[])?;
        if let Some(seat) = self.seats.iter().position(|s| matches!(who, V::Id(id) if id == *s)) {
            self.known.rounds.turn(vm.int(&n)?.max(0) as u32, seat, self.seats.len(), extra);
        }
        Ok(())
    }
    /// What an id in a text is on the table: a half of a card is the card.
    fn id(&self, s: &str) -> Option<u32> {
        id_parse(s, self.secret).map(|id| self.known.mains.get(&id).copied().unwrap_or(id))
    }
    /// The player of this name, or 0.
    fn player(&self, name: &str) -> u32 {
        self.names.iter().position(|x| x == name).and_then(|i| self.seats.get(i)).copied().unwrap_or(0)
    }
    /// The seats for which there is something that is for them alone and has not been told there yet.
    pub fn owes(&self) -> Eyes {
        self.eyes.iter().enumerate().filter(|(_, e)| e.owes()).fold(0, |all, (i, _)| all | self.bit(i))
    }
    /// Something to be told with the next update: to everyone, or to one seat.
    pub fn tell(&mut self, kind: Kind, text: &str, to: Option<u32>) {
        self.wake();
        self.wrong |= kind == Kind::KIND_ERROR;
        let e = Event { kind: kind.into(), words: words(text, |s| self.id(s), |n| self.player(n)), at: self.replay.time() as u32, turn: self.known.rounds.now().number, ..Default::default() };
        if e.words.is_empty() {
            return;
        }
        match &mut self.going {
            Some(g) if kind == Kind::KIND_LOG && to.is_none() => g.held.push(e),
            _ => self.put(e, to),
        }
    }
    /// A round of a loop begins, which `who` goes round.
    pub fn round(&mut self, who: &str) {
        self.wake();
        let g = self.going.get_or_insert_with(|| {
            self.loops += 1;
            Going { who: who.into(), known: self.log.iter().map(gist).collect(), ..Default::default() }
        });
        g.rounds += 1;
        let new: Vec<Event> = std::mem::take(&mut g.held).into_iter().filter(|e| g.known.insert(gist(e))).collect();
        new.into_iter().for_each(|e| self.put(e, None));
    }
    pub fn is_going(&self) -> bool {
        self.going.is_some()
    }
    /// The loop that is on, for the diary.
    pub fn lap(&self) -> Option<Lap> {
        self.going.as_ref().map(|g| Lap { who: g.who.clone(), which: self.loops, round: g.rounds })
    }
    /// A move of the diary is made again, and this is the loop it was in. So the log comes out as short
    /// as it was.
    pub fn at_lap(&mut self, l: Option<&Lap>) {
        if self.going.is_some() && l.is_none_or(|l| l.which != self.loops) {
            self.wake();
            self.told();
        }
        let Some(l) = l else { return };
        if self.going.is_none() {
            self.loops = l.which.saturating_sub(1);
        }
        while self.going.as_ref().map_or(0, |g| g.rounds) < l.round {
            self.round(&l.who);
        }
    }
    /// Tells what there is to tell of a loop before anything else is shown.
    fn told(&mut self) {
        let Some(mut g) = self.going.take() else { return };
        let at = g.held.last().or(self.log.back()).map_or(0, |e| e.at);
        // The round that is on is told in full.
        let n = g.rounds - 1;
        if n > 0 {
            let who = self.player(&g.who);
            let word = |text: String, object| Words { text, object, ..Default::default() };
            let words = vec![word(g.who.clone(), who), word(format!(" does that {n} more time{}", if n == 1 { "" } else { "s" }), 0)];
            self.put(Event { kind: Kind::KIND_LOG.into(), words, at, turn: self.known.rounds.now().number, ..Default::default() }, None);
        }
        std::mem::take(&mut g.held).into_iter().for_each(|e| self.put(e, None));
    }
    fn put(&mut self, e: Event, to: Option<u32>) {
        for (i, eye) in self.eyes.iter_mut().enumerate() {
            if to.is_some_and(|p| self.seats.get(i) != Some(&p)) {
                continue;
            }
            // Whoever has not been shown anything gets the log with the first they are, and what is for them
            // alone is not in there. While the past is made again they may be known to have been told that.
            let away = eye.stream == 0;
            if away && (to.is_none() || self.replay.quiet && self.replay.told & 1 << i != 0) {
                continue;
            }
            eye.news.push((e.clone(), to.is_some()));
            if away {
                eye.keep_words(&self.seats);
            }
        }
        if to.is_none() {
            self.log.push_back(e);
            if self.log.len() > LOG {
                self.log.pop_front();
            }
        }
    }
    /// These things were shuffled, so nobody can tell any more which of them is which. Each gets a new
    /// number once it is seen again, as something that has only just come, and nothing that was said
    /// before is about it.
    pub fn shuffled(&mut self, all: &FxHashSet<u32>) {
        self.wake();
        let held = self.going.iter_mut().flat_map(|g| &mut g.held);
        let said = self.log.iter_mut().chain(held).chain(self.eyes.iter_mut().flat_map(|e| &mut e.news).map(|n| &mut n.0));
        said.flat_map(|e| &mut e.words).filter(|w| all.contains(&w.object)).for_each(|w| w.object = 0);
        self.eyes.iter_mut().for_each(|e| e.numbers.retain(|id, _| !all.contains(id)));
        self.came.retain(|id, _| !all.contains(id));
    }
    /// The game has ended.
    pub fn end(&mut self, winners: Vec<u32>, text: &str) {
        self.over = Some(Over { winners, text: text.into(), ..Default::default() });
    }
    /// The game is gone, without there being anything more to see of it.
    pub fn gone(&mut self, why: &str) {
        if self.over.is_none() {
            self.end(vec![], why);
        }
        self.speak(None);
    }
    /// Tells what was said, and how the game has ended if it has, without showing it. Another question
    /// than the one with this number is not open any more.
    fn speak(&mut self, open: Option<u32>) {
        self.wake();
        self.told();
        for i in 0..self.eyes.len() {
            let e = &mut self.eyes[i];
            let fresh = e.stream == 0;
            // Whoever has seen something, and is away, finds this when they come back.
            if fresh && e.followers.is_empty() {
                continue;
            }
            if fresh {
                e.begin(&self.seats, self.log.len(), self.checking);
            }
            e.stale = true;
            // What a thing was before may not be known of it now, so the lines name nobody but the players.
            let mut u = Update { events: e.lines(fresh, &self.log, self.seats.len() as u32, &self.seats), ..Default::default() };
            if fresh {
                // Those that it speaks of. There is no more to be seen of them.
                let players = (1..).zip(&self.names).map(|(id, name)| Player { id, name: Some(name.clone()), ..Default::default() });
                e.now = State { whole: true, players: players.collect(), ..Default::default() };
                u.state = e.now.clone().into();
            }
            if e.asked.as_ref().is_some_and(|a| open != Some(a.q)) {
                (e.asked, e.open, u.no_ask) = (None, None, true);
            }
            e.give(u, self.over.as_ref(), self.passing.get(i).copied().unwrap_or_default());
        }
    }
    /// What somebody has who looks from here, with all the cards, and what things are called there.
    pub fn seen(&self, eye: usize) -> (State, FxHashMap<u32, u32>) {
        let e = &self.eyes[eye];
        (State { cards: e.all_cards(&self.known), ..e.now.clone() }, e.numbers.clone())
    }
    /// The open question as this seat has it, and in the game's terms.
    pub fn asked(&self, seat: usize) -> Option<(Ask, Open)> {
        let e = self.eyes.get(seat)?;
        Some((e.asked.clone()?, e.open.clone()?))
    }

    /// The run of updates that this seat is sent, which everything it was told by number is from.
    pub fn stream(&self, seat: usize) -> u32 {
        self.eyes.get(seat).map_or(0, |e| e.stream)
    }

    /// What was asked last is answered, and nobody is shown yet what is open now.
    pub fn close(&mut self) {
        self.wake();
        for (i, e) in self.eyes.iter_mut().enumerate().filter(|x| x.1.stream != 0 && x.1.asked.is_some()) {
            (e.asked, e.open) = (None, None);
            e.give(Update { no_ask: true, ..Default::default() }, self.over.as_ref(), self.passing.get(i).copied().unwrap_or_default());
        }
    }
    /// Has the open question sent again, although it is the same.
    pub fn ask_again(&mut self, seat: usize) {
        if let Some(e) = self.eyes.get_mut(seat) {
            e.asked = None;
        }
    }

    /// Shows everyone who follows it how the game is now. `q` is the open question, with whoever has
    /// to answer it and its number. One that cannot be read is put as yes or no, if it is `odd`. If `say`
    /// has an answer to it, that is all that comes of this: nobody is shown anything. If the game cannot
    /// be read, they are told what there is to tell without it.
    pub fn show(&mut self, vm: &mut Vm, game: &V, q: Option<(&Question, u32, u32)>, odd: bool, say: Option<Say>) -> R<Option<Said>> {
        let out = self.read(vm, game, q, odd, say);
        // A question that cannot be read is tried again as an odd one.
        if out.is_err() && !self.replay.quiet && (odd || q.is_none()) {
            self.speak(q.map(|q| q.2));
        }
        out
    }
    fn read(&mut self, vm: &mut Vm, game: &V, q: Option<(&Question, u32, u32)>, odd: bool, say: Option<Say>) -> R<Option<Said>> {
        self.wake();
        self.tick(vm, game)?;
        let to = q.and_then(|q| self.seats.iter().position(|p| *p == q.1));
        if self.replay.quiet {
            return Ok(None);
        }
        // Whoever is asked may have answered already, or comes back to do so.
        let need = (0..self.eyes.len()).filter(|i| !self.eyes[*i].followers.is_empty() || to == Some(*i) && self.eyes[*i].stream != 0).fold(0, |n, i| n | self.bit(i));
        if need == 0 {
            self.forget(need);
            return Ok(None);
        }
        let mut at = std::time::Instant::now();
        let asked = to.map_or(0, |i| 1 << i);
        let (moment, mut open, shown) = {
            let mut r = Reader::new(vm, game, &mut self.known, &self.seats, self.open, need)?;
            let (mut open, mut extra) = (None, vec![]);
            // The game can go on without a question that cannot be read, but its player cannot.
            if let Some((q, at, _)) = q.filter(|_| say.is_some() || asked & need != 0 || self.open && need & WATCH != 0) {
                let (mut o, x) = if odd { (ask::odd(q), vec![]) } else { ask::read(&mut r, q)? };
                // It may be somebody else's to decide than whoever is asked.
                let whose = if o.ask.player != 0 { o.ask.player } else { q.player };
                o.ask.player = if whose == at { 0 } else { whose };
                (open, extra) = (Some(o), x);
            }
            spend(0, &mut at);
            let moment = r.read(&extra, asked, q.map_or(0, |q| q.1))?;
            if let Some(o) = &mut open {
                ask::name_unseen(&mut r, o, |id| moment.sees(asked, id))?;
            }
            (moment, open, !extra.is_empty())
        };
        if let (Some(o), Some(say), false) = (&mut open, say, odd) {
            if let Some(said) = say(o, &moment, &|n| self.known.look(n), shown) {
                return Ok(Some(said));
            }
        }
        spend(1, &mut at);
        self.show_these(need, moment, open.as_ref().zip(q.map(|q| q.2)), to);
        spend(2, &mut at);
        SPENT[3].fetch_add(1, Ordering::Relaxed);
        Ok(None)
    }
    /// Sends these eyes what is new to them now that the game has been read. Not before that is there
    /// anything newer for whoever is away. The question is for the seat `to`.
    fn show_these(&mut self, need: Eyes, mut m: Moment, open: Option<(&Open, u32)>, to: Option<usize>) {
        self.forget(need);
        self.told();
        self.order(&mut m);
        for i in 0..self.eyes.len() {
            let bit = self.bit(i);
            if need & bit != 0 {
                self.look(i, bit, &m, open.filter(|_| Some(i) == to));
            }
        }
    }
    /// What was shown to anybody but these is not kept, as they are not shown what comes after it. What
    /// was for one of them alone still waits for them.
    fn forget(&mut self, but: Eyes) {
        for i in 0..self.eyes.len() {
            if but & self.bit(i) == 0 && self.eyes[i].stream != 0 {
                let news = std::mem::take(&mut self.eyes[i].news);
                self.eyes[i] = Eye { news, ..Default::default() };
                self.eyes[i].keep_words(&self.seats);
            }
        }
    }
    /// Notes what is new where it is. What went away and came back since the last look is behind
    /// the others, although it is where it was.
    fn order(&mut self, m: &mut Moment) {
        let was = std::mem::take(&mut self.came);
        let mut before: FxHashMap<(i32, u32), u32> = Default::default();
        for s in &mut m.objects {
            let zone = s.object.zone.map_or(0, |z| z.to_i32());
            let pile = if s.object.zone == Some(Zone::ZONE_GRAVEYARD.into()) { s.object.owner } else { None };
            let ahead = before.entry((zone, pile.unwrap_or(0))).or_default();
            let ordered = pile.is_some() || s.object.zone == Some(Zone::ZONE_STACK.into());
            let at = match was.get(&s.object.id) {
                Some(at) if at.0 == zone && !(ordered && at.1 < *ahead) => *at,
                _ => {
                    self.last += 1;
                    (zone, self.last)
                }
            };
            *ahead = at.1;
            self.came.insert(s.object.id, at);
            s.object.order = Some(at.1);
        }
    }
    /// Sends one eye what is new to it.
    fn look(&mut self, i: usize, bit: Eyes, m: &Moment, open: Option<(&Open, u32)>) {
        let e = &mut self.eyes[i];
        let fresh = e.stream == 0;
        if fresh {
            e.begin(&self.seats, self.log.len(), self.checking);
        }
        e.stale = false;
        let mut cards = vec![];
        let mut there: FxHashSet<u32> = self.seats.iter().copied().collect();
        let mut objects = vec![];
        e.backs.clear();
        let mut all: Vec<&Seen> = m.objects.iter().filter(|s| s.to & bit != 0).collect();
        let shown = if bit == WATCH && self.open { Default::default() } else { hands(&self.known, &all, self.seats.get(i).copied()) };
        all.sort_by_key(|s| shown.get(&s.object.id));
        for s in all {
            let mut o: Object = s.object.clone();
            if s.known & bit != 0 && s.card != 0 {
                o.card = Some(s.card);
            } else if o.face_down == Some(true) {
                // The mark would tell it from others that it was shuffled with.
                o.commander = None;
                e.backs.insert(o.id);
            }
            if let Some(look) = o.card.filter(|c| *c != 0) {
                o.card = Some(*e.cards.entry(look).or_insert_with(|| {
                    e.last_card += 1;
                    cards.extend(self.known.look(look).map(|c| crate::proto::Card { id: e.last_card, ..c }));
                    e.last_card
                }));
            }
            e.numbers.entry(o.id).or_insert_with(|| {
                e.last += 1;
                e.last
            });
            there.insert(o.id);
            objects.push(o);
        }
        e.order(&mut objects, &shown);
        e.numbers.retain(|id, _| there.contains(id));
        let mut piles: Vec<_> = m.piles.iter().filter(|p| p.0 & bit != 0).map(|p| p.1.clone()).collect();
        piles.iter_mut().for_each(|p| p.objects.sort_by_key(|id| shown.get(id)));
        let mut new = State { whole: true, players: m.players.clone(), objects, turn: m.turn.clone().into(), ..Default::default() };
        if !piles.is_empty() {
            new.piles = crate::proto::Piles { all: piles, ..Default::default() }.into();
        }
        let numbers = &e.numbers;
        let mut number = |id: u32| numbers.get(&id).copied().unwrap_or(0);
        state::renumber(&mut new, &mut number);
        state::trim(&mut new);
        let ask = open.map(|(o, q)| {
            let mut a = Ask { q, ..o.ask.clone() };
            state::renumber_ask(&mut a, &mut number);
            a
        });
        let mut u = Update { events: e.lines(fresh, &self.log, e.last, &self.seats), ..Default::default() };
        if fresh {
            u.state = State { cards, ..new.clone() }.into();
        } else {
            let mut d = state::since(&e.now, &new);
            if !cards.is_empty() {
                d.get_or_insert_default().cards = cards;
            }
            u.state = d.map_or(Default::default(), Into::into);
        }
        if ask != e.asked {
            match &ask {
                Some(a) => u.ask = a.clone().into(),
                None => u.no_ask = true,
            }
        }
        (e.asked, e.open, e.now) = (ask, open.map(|o| o.0.clone()), new);
        e.give(u, self.over.as_ref(), self.passing.get(i).copied().unwrap_or_default());
    }

    /// Writes itself down small, until something is wanted of it again.
    pub fn sleep(&mut self) {
        if self.small.is_some() || self.seats.is_empty() {
            return;
        }
        let mut all = vec![];
        let mut put = |b: &[u8]| squash::put(&mut all, b);
        let list = |x: &mut dyn Iterator<Item = u32>| x.flat_map(u32::to_le_bytes).collect::<Vec<u8>>();
        put(&Update { events: std::mem::take(&mut self.log).into(), ..Default::default() }.encode_to_vec());
        put(&list(&mut std::mem::take(&mut self.came).into_iter().flat_map(|(a, b)| [a, b.0 as u32, b.1])));
        for e in self.eyes.iter_mut().filter(|e| e.stream != 0) {
            put(&list(&mut std::mem::take(&mut e.numbers).into_iter().chain(std::iter::once((0, 0))).chain(std::mem::take(&mut e.cards)).flat_map(|(a, b)| [a, b])));
            put(&list(&mut std::mem::take(&mut e.came).into_iter().flat_map(|(a, b)| [a, b.0, b.1])));
            put(&list(&mut std::mem::take(&mut e.given).into_iter()));
            put(&std::mem::take(&mut e.now).encode_to_vec());
            (e.open, e.recent) = Default::default();
        }
        self.known.sleep().iter().for_each(|l| put(l));
        self.small = Some(squash(&all));
    }
    fn wake(&mut self) {
        let Some(z) = self.small.take() else { return };
        let all = unsquash(&z);
        let mut kept = squash::parts(&all);
        let mut next = || kept.next().unwrap();
        let list = |x: &[u8]| x.chunks_exact(4).map(|n| u32::from_le_bytes(n.try_into().unwrap())).collect::<Vec<_>>();
        self.log = Update::decode_from_slice(next()).unwrap_or_default().events.into();
        self.came = list(next()).chunks_exact(3).map(|x| (x[0], (x[1] as i32, x[2]))).collect();
        for e in self.eyes.iter_mut().filter(|e| e.stream != 0) {
            let pairs: Vec<(u32, u32)> = list(next()).chunks_exact(2).map(|x| (x[0], x[1])).collect();
            let mut parts = pairs.split(|p| p.0 == 0);
            let mut part = || parts.next().unwrap_or(&[]).iter().copied().collect();
            (e.numbers, e.cards) = (part(), part());
            e.came = list(next()).chunks_exact(3).map(|x| (x[0], (x[1], x[2]))).collect();
            e.given = list(next()).into();
            e.now = State::decode_from_slice(next()).unwrap_or_default();
        }
        self.known.wake(kept);
    }
}

/// The cards of other players' hands among these, by name. In the order they are in, they would tell
/// which was drawn last, to somebody who is only shown what is there.
fn hands(known: &Known, all: &[&Seen], own: Option<u32>) -> FxHashMap<u32, usize> {
    let mut by: Vec<_> = all.iter().filter(|s| s.object.zone == Some(Zone::ZONE_HAND.into()) && s.object.owner != own).map(|s| {
        let c = known.look(s.object.card.unwrap_or(0)).unwrap_or_default();
        ((c.name, c.set, c.number), s.object.id)
    }).collect();
    by.sort_by(|a, b| a.0.cmp(&b.0));
    by.into_iter().enumerate().map(|(i, x)| (x.1, i)).collect()
}

impl Eye {
    /// For those who follow from here and have not been told anything, with so many lines in the log.
    fn begin(&mut self, seats: &[u32], lines: usize, checking: bool) {
        let last = seats.len() as u32;
        *self = Eye {
            followers: std::mem::take(&mut self.followers), news: std::mem::take(&mut self.news), stream: random() as u32 | 1,
            numbers: seats.iter().copied().zip(1..).collect(), last, given: vec![last; lines].into(),
            mirror: checking.then(State::default), ..Default::default()
        };
    }
    /// Whether there is something for whoever sits here alone that they have not been told yet.
    fn owes(&self) -> bool {
        self.news.iter().any(|n| n.1)
    }
    /// Nobody is here to be told anything, so of what there is only the last that was for them alone is
    /// kept. By the time they are told, what it names may be where nobody can tell that it is the same.
    fn keep_words(&mut self, seats: &[u32]) {
        self.news.retain(|n| n.1);
        self.news.drain(..self.news.len().saturating_sub(WORDS));
        self.news.iter_mut().flat_map(|n| &mut n.0.words).filter(|w| !seats.contains(&w.object)).for_each(|w| w.object = 0);
    }
    /// How many of the last lines of the log have not been told here.
    fn behind(&self) -> usize {
        self.news.iter().filter(|n| !n.1).count()
    }
    /// What there is to be told here now, and if this is the first, what was said before.
    fn lines(&mut self, first: bool, log: &VecDeque<Event>, last: u32, seats: &[u32]) -> Vec<Event> {
        let mut all = if first { self.told(log) } else { vec![] };
        all.extend(self.new_lines(last, seats));
        all
    }
    /// Sends this, with how the game ended and until when they pass, if they do not know that yet. If it
    /// comes to nothing, it is not sent.
    fn give(&mut self, mut u: Update, ended: Option<&Over>, passing: Until) {
        if let Some(o) = ended.filter(|_| !self.over) {
            u.over = over(o, &self.numbers).into();
            self.over = true;
        }
        if passing != self.passing {
            u.passing = Some(passing.into());
            self.passing = passing;
        }
        if u.state.is_set() || !u.events.is_empty() || u.ask.is_set() || u.no_ask || u.over.is_set() || u.passing.is_some() {
            self.send(u);
        }
    }
    /// The lines of the log that have been told here, or were before anybody looked.
    fn told(&self, log: &VecDeque<Event>) -> Vec<Event> {
        let n = log.len().saturating_sub(self.behind());
        log.iter().take(n).zip(self.given.iter().skip(self.given.len().saturating_sub(n))).map(|(x, last)| self.line(x, *last)).collect()
    }
    /// What has been said since anybody here was last told anything, which they are now. The lines give
    /// numbers up to `last`. While whoever is asked something is away, this is for when they come back, and
    /// may be gone by then. So what is for them alone is not in it, and waits.
    fn new_lines(&mut self, last: u32, seats: &[u32]) -> Vec<Event> {
        self.given.extend(std::iter::repeat_n(last, self.behind()));
        self.given.drain(..self.given.len().saturating_sub(LOG));
        let away = self.followers.is_empty();
        let (wait, now): (Vec<_>, Vec<_>) = std::mem::take(&mut self.news).into_iter().partition(|n| away && n.1);
        self.news = wait;
        self.keep_words(seats);
        now.iter().map(|x| self.line(&x.0, last)).collect()
    }
    /// A line as it is told here. What it names has its number, if that is not a later one than `last`:
    /// what got one since may have come out of a hand or a library, and nobody can tell that it was in there.
    /// Nor does a line say of something that lies face down that it is what was named.
    fn line(&self, e: &Event, last: u32) -> Event {
        let mut e = e.clone();
        for w in &mut e.words {
            let n = self.numbers.get(&w.object).filter(|n| **n <= last && !self.backs.contains(&w.object));
            w.object = n.copied().unwrap_or(0);
        }
        e
    }
    /// Every card that has a number here.
    fn all_cards(&self, known: &Known) -> Vec<crate::proto::Card> {
        let mut all: Vec<_> = self.cards.iter().filter_map(|(look, n)| known.look(*look).map(|c| crate::proto::Card { id: *n, ..c })).collect();
        all.sort_by_key(|c| c.id);
        all
    }
    /// Gives everything seen from here its number in the order it came, in place of the desk's. What is
    /// `shown` of a hand comes last, in that order.
    fn order(&mut self, all: &mut [Object], shown: &FxHashMap<u32, usize>) {
        let was = std::mem::take(&mut self.came);
        let mut by: Vec<&mut Object> = all.iter_mut().collect();
        by.sort_by_key(|o| (shown.get(&o.id), o.order));
        for o in by {
            let at = o.order.unwrap_or(0);
            let n = was.get(&o.id).filter(|w| w.0 == at).map_or_else(|| { self.last_came += 1; self.last_came }, |w| w.1);
            self.came.insert(o.id, (at, n));
            o.order = Some(n);
        }
    }
    fn send(&mut self, mut u: Update) {
        self.n += 1;
        (u.stream, u.n) = (self.stream, self.n);
        let b: Arc<[u8]> = u.encode_to_vec().into();
        self.followers.iter().for_each(|f| (f.out)(packet(f.game, &b)));
        if let Some(own) = &mut self.mirror {
            let read = Update::decode_from_slice(&b).expect("an update that reads back");
            assert!(read == u, "an update reads back as another");
            if u.state.is_set() {
                state::apply(own, &read.state);
            }
            let has: FxHashSet<u32> = own.cards.iter().map(|c| c.id).chain([0]).collect();
            assert!(own.objects.iter().all(|o| has.contains(&o.card.unwrap_or(0))), "an object has a card that was not sent");
            let own = State { cards: vec![], ..own.clone() };
            if own != self.now {
                let (a, b) = (format!("{own:#?}"), format!("{:#?}", self.now));
                let differ: Vec<String> = a.lines().zip(b.lines()).filter(|x| x.0 != x.1).take(12).map(|x| format!("{} | {}", x.0.trim(), x.1.trim())).collect();
                panic!("a client has another state: {differ:#?} after {:?}", read.state);
            }
        }
        if self.recent.len() == RECENT {
            self.recent.pop_front();
        }
        self.recent.push_back((self.n, b));
    }
}

fn over(o: &Over, numbers: &FxHashMap<u32, u32>) -> Over {
    Over { winners: o.winners.iter().filter_map(|w| numbers.get(w).copied()).collect(), ..o.clone() }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::client::said;
    use crate::proto::{packet::What, Packet};
    use crate::vm::run::id_text;

    #[test]
    fn what_nobody_sees_leaves_no_gap_in_the_order() {
        let mut e = Eye::default();
        let mut order = |all: &[(u32, u32)]| {
            let mut all: Vec<Object> = all.iter().map(|(id, order)| Object { id: *id, order: Some(*order), ..Default::default() }).collect();
            e.order(&mut all, &Default::default());
            all.iter().map(|o| o.order.unwrap()).collect::<Vec<_>>()
        };
        assert_eq!(order(&[(1, 10), (2, 30), (3, 20)]), [1, 3, 2]);
        // Nine cards were drawn that are not seen from here. Then one thing went and came back.
        assert_eq!(order(&[(1, 40), (2, 30), (4, 41)]), [4, 3, 5]);
        assert_eq!(order(&[(1, 40), (2, 30), (4, 41)]), [4, 3, 5]);
    }

    #[test]
    fn a_hand_that_is_shown_does_not_tell_when_its_cards_were_drawn() {
        let mut d = Desk::new(false);
        d.begin(&[1, 2], &["ann".into(), "bob".into()], 0);
        // Bob drew them in this order.
        let hand: Vec<Object> = ["Zuran Orb", "Mox Ruby", "Ankh of Mishra"].iter().enumerate().map(|(i, name)| {
            let card = d.known.number(&crate::proto::Card { name: name.to_string(), ..Default::default() });
            Object { id: 10 + i as u32, zone: Some(Zone::ZONE_HAND.into()), owner: Some(2), card: Some(card), order: Some(5 + i as u32), ..Default::default() }
        }).collect();
        let mut m = Moment::of(Default::default(), hand);
        m.piles = vec![(crate::see::ALL, crate::proto::Pile { objects: vec![10, 11, 12], ..Default::default() })];
        // By number, by when they came, by number of the card, and as they lie in the pile.
        let mut seen = |eye: usize| {
            d.look(eye, 1 << eye, &m, None);
            let (s, numbers) = d.seen(eye);
            let name = |o: &Object| s.cards.iter().find(|c| Some(c.id) == o.card).unwrap().name.clone();
            let by = |key: &dyn Fn(&Object) -> u32| {
                let mut all: Vec<&Object> = s.objects.iter().collect();
                all.sort_by_key(|o| key(o));
                all.into_iter().map(name).collect::<Vec<_>>()
            };
            assert_eq!(numbers.len(), 5);
            let pile = by(&|o| s.piles.all[0].objects.iter().position(|id| *id == o.id).unwrap() as u32);
            [by(&|o| o.id), by(&|o| o.order.unwrap()), by(&|o| o.card.unwrap()), pile]
        };
        assert_eq!(seen(1), [["Zuran Orb", "Mox Ruby", "Ankh of Mishra"]; 4]);
        assert_eq!(seen(0), [["Ankh of Mishra", "Mox Ruby", "Zuran Orb"]; 4]);
    }

    /// Somebody at this eye, and the updates they are sent.
    pub fn join(d: &mut Desk, eye: usize) -> Arc<Mutex<Vec<Update>>> {
        let heard: Arc<Mutex<Vec<Update>>> = Default::default();
        let to = heard.clone();
        let out: Out = Arc::new(move |p| match Packet::decode_from_slice(&p[4..]).unwrap().what {
            Some(What::Update(u)) => lock(&to).push(*u),
            _ => panic!("not an update"),
        });
        d.follow(eye, Follower { peer: Arc::as_ptr(&heard) as u64, game: 1, out }, 0, 0);
        heard
    }
    /// Shows whoever sits here nothing but a question with this number.
    pub fn ask(d: &mut Desk, eye: usize, n: u32) {
        let q = Question { kind: crate::java::sym::intern("ask"), text: "Yes?".into(), player: 1, args: vec![], by: None };
        d.look(eye, 1 << eye, &Moment::of(Default::default(), vec![]), Some((&ask::odd(&q), n)));
    }
    /// What things a line of the log names here, by the text.
    fn named(u: &Update) -> Vec<(&str, u32)> {
        u.events.iter().flat_map(|e| &e.words).filter(|w| w.object != 0).map(|w| (w.text.as_str(), w.object)).collect()
    }

    #[test]
    fn nobody_can_follow_a_card_through_a_shuffle() {
        let mut d = Desk::new(false);
        d.begin(&[1, 2], &["ann".into(), "bob".into()], 0);
        let card = d.known.number(&crate::proto::Card { name: "Forest".into(), ..Default::default() });
        let of = |zone: Zone| Moment::of(Default::default(), [10, 11].map(|id| Object { id, zone: Some(zone.into()), card: Some(card), ..Default::default() }).into());
        let say = |d: &mut Desk, id: u32| d.tell(Kind::KIND_LOG, &format!("<font object_id='{}'>Forest</font> is seen", id_text(id, 0)), None);
        let show = |d: &mut Desk| {
            let mut m = of(Zone::ZONE_BATTLEFIELD);
            d.order(&mut m);
            d.look(0, 1, &m, None);
            d.seen(0).0.objects.iter().map(|o| (o.id, o.order.unwrap())).collect::<Vec<_>>()
        };
        let ann = join(&mut d, 0);
        let was = show(&mut d);
        assert_eq!(was.iter().map(|o| o.1).collect::<Vec<_>>(), [1, 2]);
        // One is shuffled into the library and comes out before anybody is shown anything. The other is not.
        say(&mut d, 10);
        say(&mut d, 11);
        d.shuffled(&[10, 99].into_iter().collect());
        let now = show(&mut d);
        // They are listed by their numbers.
        assert_eq!((now[0], now[1].1), (was[1], 3));
        assert!(was.iter().all(|w| w.0 != now[1].0), "{was:?} {now:?}");
        assert_eq!(lock(&ann)[1].state.gone, [was[0].0]);
        assert_eq!(named(&lock(&ann)[1]), [("Forest", was[1].0)]);
        // Nor does the log say it to whoever comes later.
        assert_eq!(named(&lock(&join(&mut d, 0))[0]), [("Forest", was[1].0)]);
    }

    #[test]
    fn a_line_does_not_say_what_lies_face_down() {
        let mut d = Desk::new(false);
        d.begin(&[1, 2], &["ann".into(), "bob".into()], 0);
        let card = |name: &str, power: &str| crate::proto::Card { name: name.into(), rules: vec![power.into()], ..Default::default() };
        let back = card("", "2/2");
        let mut m = Moment::of(Default::default(), vec![Object { id: 10, zone: Some(Zone::ZONE_BATTLEFIELD.into()), face_down: Some(true), commander: Some(true), card: Some(d.known.number(&back)), ..Default::default() }]);
        let real = d.known.number(&crate::proto::Card { other: card("Exalted Angel", "4/5").into(), ..back });
        (m.objects[0].card, m.objects[0].known) = (real, 1);
        let heard = [0, 1].map(|eye| join(&mut d, eye));
        (0..2).for_each(|eye| d.look(eye, 1 << eye, &Moment::of(Default::default(), vec![]), None));
        // Ann shows it from her hand and then plays it with its face down, which she may look at.
        d.tell(Kind::KIND_LOG, &format!("<font color='#20B2AA'>ann</font> reveals <font object_id='{}'>Exalted Angel</font>", id_text(10, 0)), None);
        for (eye, sees) in [(0, true), (1, false)] {
            d.look(eye, 1 << eye, &m, None);
            let later = join(&mut d, eye);
            for u in [&lock(&heard[eye])[1], &lock(&later)[0]] {
                let it = &u.state.objects[0];
                assert_eq!(it.commander, sees.then_some(true));
                assert_eq!(named(u), if sees { vec![("ann", 1), ("Exalted Angel", it.id)] } else { vec![("ann", 1)] }, "{eye}");
            }
        }
    }

    #[test]
    fn a_line_from_before_does_not_say_where_a_card_is_again() {
        let mut d = Desk::new(false);
        d.begin(&[1, 2], &["ann".into(), "bob".into()], 0);
        let of = |ids: &[u32]| Moment::of(Default::default(), ids.iter().map(|id| Object { id: *id, zone: Some(Zone::ZONE_BATTLEFIELD.into()), ..Default::default() }).collect());
        let plays = |d: &mut Desk, id: u32, name: &str| d.tell(Kind::KIND_LOG, &format!("<font color='#20B2AA'>ann</font> plays <font object_id='{}'>{name}</font>", id_text(id, 0)), None);
        let ann = join(&mut d, 0);
        d.look(0, 1, &of(&[]), None);
        // The first goes back to her hand and is played again, and nobody can tell that it is the same.
        for (there, id, name) in [(&[10][..], 10, "one"), (&[10, 11], 11, "two"), (&[11], 0, "none"), (&[11, 10], 10, "one again")] {
            plays(&mut d, id, name);
            d.look(0, 1, &of(there), None);
        }
        let names = |u: &Update| named(u).into_iter().filter(|w| w.0 != "ann").map(|w| (w.0.to_string(), w.1)).collect::<Vec<_>>();
        let told: Vec<_> = lock(&ann).iter().flat_map(names).collect();
        assert_eq!(told, [("one".into(), 3), ("two".into(), 4), ("one again".into(), 5)]);
        // One more line is not told yet. It comes with the next update.
        plays(&mut d, 11, "two once more");
        d.sleep();
        assert_eq!(names(&lock(&join(&mut d, 0))[0]), told[1..]);
        // To those who saw nothing of it, no line says it. It still says who did it.
        let first = join(&mut d, 1);
        d.look(1, 2, &of(&[11, 10]), None);
        for heard in [first, join(&mut d, 1)] {
            let u = &lock(&heard)[0];
            assert_eq!((names(u), named(u).len(), u.state.objects.len()), (vec![], 5, 2));
        }
    }

    #[test]
    fn old_lines_are_told_as_they_were_however_long_the_log() {
        let mut d = Desk::new(false);
        d.begin(&[1, 2], &["ann".into(), "bob".into()], 0);
        let of = |ids: &[u32]| Moment::of(Default::default(), ids.iter().map(|id| Object { id: *id, zone: Some(Zone::ZONE_BATTLEFIELD.into()), ..Default::default() }).collect());
        let say = |d: &mut Desk, i: usize| d.tell(Kind::KIND_LOG, &format!("<font object_id='{}'>{i}</font>", id_text(10, 0)), None);
        join(&mut d, 0);
        // It comes and goes, and has another number each time.
        for i in 0..LOG + 9 {
            d.look(0, 1, &of(&[]), None);
            say(&mut d, i);
            d.look(0, 1, &of(&[10]), None);
        }
        for more in 0..3 {
            let later = join(&mut d, 0);
            let u = &lock(&later)[0];
            assert_eq!((u.events.len(), named(u)), (LOG - more, vec![((LOG + 8).to_string().as_str(), u.state.objects[0].id)]));
            say(&mut d, 0);
        }
    }

    #[test]
    fn whoever_follows_a_game_that_is_gone_is_told_what_was_said() {
        let mut d = Desk::new(false);
        d.begin(&[7, 8], &["ann".into(), "bob".into()], 0);
        d.tell(Kind::KIND_LOG, "<font color='#20B2AA'>ann</font> is there", None);
        let first = join(&mut d, 0);
        d.end(vec![8], "bob won");
        d.gone("nobody plays");
        for heard in [first, join(&mut d, 0)] {
            let u = &lock(&heard)[0];
            let players: Vec<_> = u.state.players.iter().map(|p| (p.id, p.name.as_deref().unwrap())).collect();
            assert_eq!((players, named(u)), (vec![(1, "ann"), (2, "bob")], vec![("ann", 1)]));
            assert_eq!((&u.over.winners[..], u.over.text.as_str()), (&[2][..], "bob won"));
        }
        // One that did not even get as far as that has nothing to be followed until it is given up.
        let mut d = Desk::new(false);
        let first = join(&mut d, 0);
        assert!(!d.has_begun());
        d.gone("it did not come back");
        assert!(d.has_begun());
        // Whoever comes now is told by the door that it is gone, and hears why.
        let second = join(&mut d, 1);
        d.gone("gone");
        for heard in [first, second] {
            assert_eq!(lock(&heard).iter().map(|u| (u.state.whole, u.over.text.as_str())).collect::<Vec<_>>(), [(true, "it did not come back")]);
        }
    }

    #[test]
    fn what_is_said_is_told_even_if_the_game_cannot_be_read() {
        // It has nothing of XMage.
        let mut vm = Vm::new(crate::vm::program::Program::new(&[]));
        let mut d = Desk::new(false);
        d.begin(&[7, 8], &["ann".into(), "bob".into()], 0);
        let ann = join(&mut d, 0);
        d.look(0, 1, &Moment::of(Default::default(), vec![]), None);
        lock(&ann).clear();
        let bob = join(&mut d, 1);
        d.tell(Kind::KIND_LOG, "a line", None);
        d.tell(Kind::KIND_ERROR, "a word", Some(7));
        // The lines, whether there is a state, and how it ended, of each update that they were sent.
        let mut shows = |d: &mut Desk, q: Option<&Question>, odd: bool| {
            assert!(d.show(&mut vm, &V::Null, q.map(|q| (q, 7, 1)), odd, None).is_err());
            [&ann, &bob].map(|heard| {
                std::mem::take(&mut *lock(heard)).iter().map(|u| (u.events.iter().map(said).collect::<Vec<_>>().join(", "), u.state.is_set(), u.over.text.clone())).collect::<Vec<_>>()
            })
        };
        let once = |lines: &str, state: bool, over: &str| vec![(lines.to_string(), state, over.to_string())];
        // Nobody is told of the past while it is made again, nor before the question has been tried as an odd one.
        d.replay.quiet = true;
        assert_eq!(shows(&mut d, None, false), [vec![], vec![]]);
        d.replay.quiet = false;
        let q = Question { kind: crate::java::sym::intern("ask"), text: "Yes?".into(), player: 7, args: vec![], by: None };
        assert_eq!(shows(&mut d, Some(&q), false), [vec![], vec![]]);
        // Bob has not been shown anything yet, and gets all there is to be told.
        assert_eq!(shows(&mut d, Some(&q), true), [once("a line, a word", false, ""), once("a line", true, "")]);
        assert_eq!(shows(&mut d, None, false), [vec![], vec![]]);
        d.end(vec![8], "bob won");
        assert_eq!(shows(&mut d, None, false), [once("", false, "bob won"), once("", false, "bob won")]);
        // And that only once.
        assert_eq!(shows(&mut d, None, false), [vec![], vec![]]);
        d.gone("broken");
        assert_eq!(shows(&mut d, None, false), [vec![], vec![]]);
    }

    /// Which round it is, and whose place in it.
    pub fn round(d: &Desk) -> (u32, u32) {
        (d.known.rounds.now().round, d.known.rounds.now().place)
    }
    /// Comes back to this eye with what the last update they had says. Gives whether that is all there is
    /// to have, and what they are sent.
    fn back(d: &mut Desk, eye: usize, had: &Update) -> (bool, Vec<Update>) {
        let (all, heard) = back_to(d, eye, had);
        let heard = std::mem::take(&mut *lock(&heard));
        (all, heard)
    }
    fn back_to(d: &mut Desk, eye: usize, had: &Update) -> (bool, Arc<Mutex<Vec<Update>>>) {
        let heard: Arc<Mutex<Vec<Update>>> = Default::default();
        let to = heard.clone();
        let out: Out = Arc::new(move |p| if let Some(What::Update(u)) = Packet::decode_from_slice(&p[4..]).unwrap().what { lock(&to).push(*u) });
        (d.follow(eye, Follower { peer: 5, game: 1, out }, had.stream, had.n), heard)
    }

    #[test]
    fn a_question_is_closed_even_if_the_game_cannot_be_read() {
        let mut vm = Vm::new(crate::vm::program::Program::new(&[]));
        let q = Question { kind: crate::java::sym::intern("ask"), text: "Yes?".into(), player: 7, args: vec![], by: None };
        // Which question is open now, if there is one: the same, another, none, and none as there is no game.
        for (now, closed) in [(Some(1), false), (Some(2), true), (None, true), (Some(0), true)] {
            let mut d = Desk::new(false);
            d.begin(&[7, 8], &["ann".into(), "bob".into()], 0);
            let ann = join(&mut d, 0);
            d.look(0, 1, &Moment::of(Default::default(), vec![]), Some((&ask::odd(&q), 1)));
            assert!(d.asked(0).is_some_and(|a| a.0.q == 1) && lock(&ann)[0].ask.is_set());
            lock(&ann).clear();
            d.tell(Kind::KIND_LOG, "a line", None);
            match now {
                Some(0) => d.gone("broken"),
                n => assert!(d.show(&mut vm, &V::Null, n.map(|n| (&q, 7, n)), n.is_some(), None).is_err()),
            }
            let heard = lock(&ann);
            assert_eq!((heard.len(), heard[0].no_ask, d.asked(0).is_none()), (1, closed, closed), "{now:?}");
        }
    }

    #[test]
    fn who_is_away_loses_nothing_until_there_is_something_newer_to_see() {
        let little = crate::live::tests::Little::new("away");
        let mut g = little.game();
        let mut d = Desk::new(false);
        d.begin(&[1, 2], &["ann".into(), "bob".into()], 0);
        let ann = join(&mut d, 0);
        d.look(0, 1, &Moment::of(Default::default(), vec![]), None);
        let had = lock(&ann)[0].clone();
        d.unfollow(Arc::as_ptr(&ann) as u64, 1);
        // Bob is there, but the game cannot be read for him.
        let bob = join(&mut d, 1);
        d.tell(Kind::KIND_LOG, "a line", None);
        let it = g.game.clone();
        assert!(d.show(&mut g.vm, &it, None, false, None).is_err() && lock(&bob).len() == 1);
        let (all, heard) = back(&mut d, 0, &had);
        assert_eq!((heard.len(), heard[0].n, heard[0].state.is_set(), heard[0].events.len()), (1, had.n + 1, false, 1));
        assert!(!all, "it should be tried again for whoever comes back");
        // Then it is read for Bob, and Ann, who is away again, does not see how it goes on.
        d.unfollow(5, 1);
        d.show_these(2, Moment::of(Default::default(), vec![]), None, None);
        assert_eq!((d.stream(0), d.stream(1) != 0), (0, true));
        // The same if there is nobody to read it for.
        let had = lock(&bob)[0].clone();
        d.unfollow(Arc::as_ptr(&bob) as u64, 1);
        assert!(d.show(&mut g.vm, &it, None, false, None).is_ok());
        assert!(d.stream(1) == 0 && back(&mut d, 1, &had).1.is_empty());
    }

    #[test]
    fn a_word_for_one_player_waits_until_they_are_shown_something_and_names_no_card() {
        // While the past is made again and now, whether or not they are there. By then she had been told,
        // or only Bob.
        for (quiet, had, there, told) in [(true, 0, false, true), (true, 0, true, true), (true, 2, false, true), (true, 1, false, false), (true, 1, true, false), (false, 0, true, true), (false, 0, false, true)] {
            let mut d = Desk::new(false);
            d.begin(&[7, 8], &["ann".into(), "bob".into()], 0);
            let heard = [0, 1].map(|eye| there.then(|| join(&mut d, eye)));
            d.replay = Replay { quiet, ended: had != 0, told: had, clock: None };
            d.tell(Kind::KIND_NOTICE, &format!("<font color='#20B2AA'>ann</font> sees <font object_id='{}'>Forest</font>", id_text(10, 0)), Some(7));
            d.replay.quiet = false;
            let heard = [0, 1].map(|eye| heard[eye].clone().unwrap_or_else(|| join(&mut d, eye)));
            // It lies on the table by now, and could be any other that looks like it.
            let m = Moment::of(Default::default(), vec![Object { id: 10, zone: Some(Zone::ZONE_BATTLEFIELD.into()), ..Default::default() }]);
            (0..2).for_each(|eye| d.look(eye, 1 << eye, &m, None));
            let [ann, bob] = heard.map(|h| lock(&h)[0].clone());
            assert_eq!((named(&ann), ann.events.len()), if told { (vec![("ann", 1)], 1) } else { (vec![], 0) }, "{quiet} {had} {there}");
            assert!(ann.state.objects.len() == 1 && bob.events.is_empty());
        }
    }

    #[test]
    fn a_word_for_somebody_who_is_away_waits_though_others_are_shown_how_it_goes_on() {
        let mut d = Desk::new(false);
        d.begin(&[7, 8], &["ann".into(), "bob".into()], 0);
        let table = || Moment::of(Default::default(), vec![Object { id: 10, zone: Some(Zone::ZONE_BATTLEFIELD.into()), ..Default::default() }]);
        let word = |d: &mut Desk, n: usize| d.tell(Kind::KIND_NOTICE, &format!("<font color='#20B2AA'>ann</font> sees <font object_id='{}'>{n}</font>", id_text(10, 0)), Some(7));
        let ann = join(&mut d, 0);
        d.look(0, 1, &table(), None);
        d.unfollow(Arc::as_ptr(&ann) as u64, 1);
        let bob = join(&mut d, 1);
        // The first is said while there is nothing newer to see than what she had, and the second after that.
        word(&mut d, 1);
        d.tell(Kind::KIND_LOG, "a line", None);
        for n in [2, 3] {
            d.show_these(2, table(), None, None);
            assert_eq!((d.stream(0), d.owes()), (0, 1));
            word(&mut d, n);
        }
        let ann = join(&mut d, 0);
        d.show_these(3, table(), None, None);
        let texts = |u: &Update| u.events.iter().map(said).collect::<Vec<_>>();
        // The card may have been anywhere in between.
        let first = lock(&ann)[0].clone();
        assert_eq!((texts(&first), named(&first)), (vec!["a line".to_string(), "ann sees 1".into(), "ann sees 2".into(), "ann sees 3".into()], vec![("ann", 1); 3]));
        assert_eq!((d.owes(), lock(&bob).iter().flat_map(texts).collect::<Vec<_>>()), (0, vec!["a line".to_string()]));
        // They do not wait without end.
        d.unfollow(Arc::as_ptr(&ann) as u64, 1);
        (0..=WORDS).for_each(|n| word(&mut d, n));
        d.show_these(2, table(), None, None);
        let ann = join(&mut d, 0);
        d.show_these(3, table(), None, None);
        let words = texts(&lock(&ann)[0]);
        assert_eq!((words.len(), words[1].as_str()), (1 + WORDS, "ann sees 1"));
    }

    #[test]
    fn a_word_for_somebody_who_is_away_waits_though_they_are_asked_something() {
        let table = || Moment::of(Default::default(), vec![Object { id: 10, zone: Some(Zone::ZONE_BATTLEFIELD.into()), ..Default::default() }]);
        let none = Update::default();
        let texts = |heard: &Mutex<Vec<Update>>| lock(heard).iter().flat_map(|u| &u.events).map(said).collect::<Vec<_>>();
        // They come back to where they were, or have forgotten that. The desk may have been packed away
        // in the meantime, and the game may not be there to be read.
        for (knows, slept, read) in [(true, false, true), (true, true, true), (false, false, true), (false, true, true), (true, false, false)] {
            let mut d = Desk::new(false);
            d.begin(&[7, 8], &["ann".into(), "bob".into()], 0);
            let ann = join(&mut d, 0);
            let show = |d: &mut Desk| if read { d.look(0, 1, &table(), None) } else { d.speak(None) };
            show(&mut d);
            let had = lock(&ann)[0].clone();
            d.unfollow(Arc::as_ptr(&ann) as u64, 1);
            d.tell(Kind::KIND_LOG, "a line", None);
            d.tell(Kind::KIND_NOTICE, &format!("a <font object_id='{}'>word</font>", id_text(10, 0)), Some(7));
            show(&mut d);
            assert_eq!(d.owes(), 1);
            if slept {
                d.sleep();
            }
            let (all, heard) = back_to(&mut d, 0, if knows { &had } else { &none });
            // That is not all there is for them, so they are shown the game.
            assert!(!all && texts(&heard) == ["a line"]);
            show(&mut d);
            assert_eq!((texts(&heard), d.owes()), (vec!["a line".to_string(), "a word".into()], 0));
            // Nor can they tell where that has been in between.
            assert_eq!(named(lock(&heard).last().unwrap()), []);
        }
    }

    #[test]
    fn whoever_comes_while_the_game_cannot_be_read_is_shown_it_once_it_can() {
        let mut d = Desk::new(false);
        d.begin(&[7, 8], &["ann".into(), "bob".into()], 0);
        d.tell(Kind::KIND_LOG, "a line", None);
        let ann = join(&mut d, 0);
        d.speak(None);
        // Somebody else comes to the same seat, and has the same from the first.
        let more = join(&mut d, 0);
        for heard in [&ann, &more] {
            let u = std::mem::take(&mut *lock(heard)).remove(0);
            assert_eq!((u.state.whole, u.state.players.len(), u.state.turn.is_set(), u.events.len()), (true, 2, false, 1));
        }
        let had = Update { stream: d.stream(0), n: 1, ..Default::default() };
        assert_eq!(back(&mut d, 0, &had), (false, vec![]));
        let mut m = Moment::of(crate::proto::Turn { number: 3, ..Default::default() }, vec![Object { id: 10, zone: Some(Zone::ZONE_BATTLEFIELD.into()), ..Default::default() }]);
        m.players = [(7, "ann"), (8, "bob")].map(|(id, name)| Player { id, name: Some(name.into()), ..Default::default() }).into();
        d.look(0, 1, &m, None);
        for heard in [&ann, &more] {
            let u = std::mem::take(&mut *lock(heard)).remove(0);
            assert_eq!((u.state.whole, u.state.objects.len(), u.state.turn.is_set(), u.events.len()), (false, 1, true, 0));
        }
        assert!(back(&mut d, 0, &had).0);
    }

    #[test]
    fn what_is_said_of_a_game_that_cannot_be_read_waits_for_who_is_away_and_names_only_players() {
        let mut d = Desk::new(false);
        d.begin(&[7, 8], &["ann".into(), "bob".into()], 0);
        let first = join(&mut d, 0);
        d.look(0, 1, &Moment::of(Default::default(), vec![Object { id: 10, zone: Some(Zone::ZONE_BATTLEFIELD.into()), ..Default::default() }]), None);
        let was = lock(&first)[0].clone();
        d.unfollow(Arc::as_ptr(&first) as u64, 1);
        // It may lie face down by now, which nobody could tell.
        d.tell(Kind::KIND_LOG, &format!("<font color='#20B2AA'>ann</font> turns <font object_id='{}'>it</font> over", id_text(10, 0)), None);
        d.speak(None);
        d.end(vec![8], "bob won");
        d.speak(None);
        assert_eq!(back(&mut d, 0, &was).1.iter().map(|u| (named(u), u.over.text.as_str())).collect::<Vec<_>>(), [(vec![("ann", 1)], ""), (vec![], "bob won")]);
        // The same for somebody who has seen nothing yet.
        let later = join(&mut d, 0);
        let u = &lock(&later)[0];
        assert_eq!((u.state.objects.len(), named(u), u.over.text.as_str()), (1, vec![("ann", 1)], "bob won"));
    }

    #[test]
    fn whoever_follows_a_game_as_it_breaks_is_told_the_last_that_was_said() {
        let mut d = Desk::new(false);
        d.begin(&[7, 8], &["ann".into(), "bob".into()], 0);
        let first = join(&mut d, 0);
        d.look(0, 1, &Moment::of(Default::default(), vec![]), None);
        lock(&first).clear();
        d.tell(Kind::KIND_LOG, "<font color='#20B2AA'>ann</font> does something", None);
        d.tell(Kind::KIND_ERROR, "a word", Some(7));
        // What is said in a loop is held back for a while.
        d.round("ann");
        d.tell(Kind::KIND_LOG, "and again", None);
        d.gone("broken");
        let texts = |u: &Update| u.events.iter().map(said).collect::<Vec<_>>();
        let heard = std::mem::take(&mut *lock(&first));
        assert_eq!((heard.len(), texts(&heard[0]), named(&heard[0])), (1, vec!["ann does something".to_string(), "a word".into(), "and again".into()], vec![("ann", 1)]));
        // Somebody who only comes now has it from the log, without what was for one of them alone.
        let later = join(&mut d, 0);
        let later = &lock(&later)[0];
        assert_eq!(texts(later), ["ann does something", "and again"]);
        assert_eq!([&heard[0], later].map(|u| u.over.text.as_str()), ["broken"; 2]);
    }

    #[test]
    fn whoever_joins_hears_each_line_once() {
        let mut d = Desk::new(false);
        d.begin(&[1, 2], &["ann".into(), "bob".into()], 0);
        let m = Moment::of(Default::default(), vec![]);
        let heard: [Arc<Mutex<Vec<String>>>; 3] = Default::default();
        let join = |d: &mut Desk, i: usize| {
            let to = heard[i].clone();
            let out: Out = Arc::new(move |p| {
                let Some(What::Update(u)) = Packet::decode_from_slice(&p[4..]).unwrap().what else { panic!("not an update") };
                lock(&to).extend(u.events.iter().flat_map(|e| &e.words).map(|w| w.text.clone()));
            });
            d.follow(0, Follower { peer: i as u64, game: 1, out }, 0, 0);
        };
        d.tell(Kind::KIND_LOG, "one", None);
        join(&mut d, 0);
        d.look(0, 1, &m, None);
        // Said since they were last shown anything, one of them to this seat alone.
        for (text, to) in [("two", None), ("a word", Some(1)), ("three", None)] {
            d.tell(Kind::KIND_LOG, text, to);
        }
        join(&mut d, 1);
        d.look(0, 1, &m, None);
        d.tell(Kind::KIND_LOG, "four", None);
        d.look(0, 1, &m, None);
        join(&mut d, 2);
        for h in &heard[..2] {
            assert_eq!(*lock(h), ["one", "two", "a word", "three", "four"]);
        }
        assert_eq!(*lock(&heard[2]), ["one", "two", "three", "four"]);
    }

    #[test]
    fn a_line_says_what_its_words_name() {
        // Games that are played with others hide their ids, and those that are checked do not.
        for secret in [0, 1 << 60 | 1] {
            let (id, read) = (id_text(77, secret), |s: &str| id_parse(s, secret));
            let t = format!("<font color='#20B2AA'>ann</font> casts <font color='Red' object_id='{id}'>Sol &amp; Ring</font> [a1b] from hand");
            let w = words(&t, read, |n| if n == "ann" { 5 } else { 0 });
            let w: Vec<(&str, u32)> = w.iter().map(|w| (w.text.as_str(), w.object)).collect();
            assert_eq!(w, [("ann", 5), (" casts ", 0), ("Sol & Ring", 77), (" from hand", 0)]);
            assert_eq!(words("TURN 1 for <b>ann</b>", read, |_| 0).len(), 1);
            assert!(words("", read, |_| 0).is_empty());
        }
    }

    #[test]
    fn a_packet_is_what_the_schema_says() {
        let u = Update { stream: 3, n: 300, no_ask: true, ..Default::default() };
        let p = packet(70_000, &u.encode_to_vec());
        assert_eq!(u32::from_be_bytes(p[..4].try_into().unwrap()) as usize, p.len() - 4);
        let Some(What::Update(read)) = Packet::decode_from_slice(&p[4..]).unwrap().what else { panic!("not an update") };
        assert_eq!(*read, Update { game: 70_000, ..u });
    }
}
