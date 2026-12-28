//! The other end of the new protocol: a connection, bots that play whole games on it knowing only
//! what they are sent, and somebody who looks on. The bots do not think. What they check is that
//! every game can be played like this, and that what they have been sent adds up.
use crate::crash::{is_played, Plays};
use crate::desk::framed;
use crate::door::{read, MAGIC, VERSION};
use crate::game::{self, Seat};
use crate::proto::{self, ask::Kind, choice::Act, packet, reply, request::What, Ask, Code, Object, Packet, Pick, Request, State, Update};
use crate::state;
use crate::vm::value::Heap;
use crate::wire::{dial, setting};
use buffa::Message;
use rustc_hash::FxHashMap;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{BufReader, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

type Res<T> = Result<T, String>;

pub struct Caller {
    out: TcpStream,
    from: BufReader<TcpStream>,
    sent: u32,
    /// Updates not looked at yet.
    pub updates: VecDeque<Update>,
    pub bytes: u64,
    pub welcome: proto::Welcome,
}
impl Caller {
    /// The key, where the engine wants one, is taken from the environment.
    pub fn open(addr: &str) -> Res<Caller> {
        Caller::with(addr, &setting("ENGINE_KEY").unwrap_or_default())
    }
    pub fn with(addr: &str, key: &str) -> Res<Caller> {
        let e = |e: std::io::Error| e.to_string();
        let mut out = dial(addr).map_err(|e| format!("cannot connect to {addr}: {e}"))?;
        let from = BufReader::with_capacity(1 << 20, out.try_clone().map_err(e)?);
        out.write_all(MAGIC).map_err(e)?;
        let mut c = Caller { out, from, sent: 0, updates: VecDeque::new(), bytes: 0, welcome: Default::default() };
        let hello = proto::Hello { version: VERSION, key: key.into(), client: "convoke-engine".into(), ..Default::default() };
        match c.ask(hello)? {
            Some(reply::What::Welcome(w)) => c.welcome = *w,
            r => return Err(format!("no welcome but {r:?}")),
        }
        Ok(c)
    }
    /// Sends a request and does not wait for its reply, which has this number.
    pub fn tell(&mut self, what: impl Into<What>) -> Res<u32> {
        self.sent += 1;
        let b = Request { id: self.sent, what: Some(what.into()), ..Default::default() }.encode_to_vec();
        self.out.write_all(&framed(&b)).map_err(|e| e.to_string())?;
        Ok(self.sent)
    }
    /// The next packet, whatever it is. `None` if none begins to come in that time.
    pub fn packet(&mut self, until: Instant) -> Res<Option<packet::What>> {
        if self.from.buffer().is_empty() {
            let left = until.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            self.out.set_read_timeout(Some(left)).map_err(|e| e.to_string())?;
            match std::io::BufRead::fill_buf(&mut self.from) {
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return Ok(None),
                r => drop(r.map_err(|e| e.to_string())?),
            }
            self.out.set_read_timeout(Some(Duration::from_secs(20))).map_err(|e| e.to_string())?;
        }
        let b = read(&mut self.from, 1 << 30).map_err(|e| e.to_string())?.ok_or("the server closed the connection")?;
        self.bytes += b.len() as u64 + 4;
        let p = Packet::decode_from_slice(&b).map_err(|e| format!("not a packet: {e}"))?;
        Ok(Some(p.what.ok_or("an empty packet")?))
    }
    pub fn ask(&mut self, what: impl Into<What>) -> Res<Option<reply::What>> {
        let r = self.reply(what, Duration::from_secs(60))?;
        if r.error.is_set() { Err(r.error.text.clone()) } else { Ok(r.what) }
    }
    /// Asks for something and waits this long for the reply. The updates that come before it are kept.
    pub fn reply(&mut self, what: impl Into<What>, long: Duration) -> Res<proto::Reply> {
        let id = self.tell(what)?;
        let until = Instant::now() + long;
        while let Some(p) = self.packet(until)? {
            match p {
                packet::What::Reply(r) if r.id == id => return Ok(*r),
                packet::What::Reply(_) => {}
                packet::What::Update(u) => self.updates.push_back(*u),
            }
        }
        Err("no reply".into())
    }
}

pub fn deck(d: &game::Deck) -> proto::Deck {
    let lines = |l: &[game::Line]| -> Vec<proto::Line> {
        l.iter().map(|l| proto::Line { count: l.count, name: l.name.clone(), set: l.set.clone().unwrap_or_default(), number: l.number.clone().unwrap_or_default(), ..Default::default() }).collect()
    };
    proto::Deck { commanders: lines(&d.commanders), cards: lines(&d.cards), stickers: d.stickers.clone(), ..Default::default() }
}
pub fn table(seats: &[Seat], name: &str, open: bool) -> proto::Start {
    let seats = seats.iter().enumerate().map(|(i, s)| proto::Seat { name: format!("{} {}", s.name, i + 1), deck: deck(&s.deck).into(), computer: s.skill.unwrap_or(0) as u32, ..Default::default() });
    proto::Start { name: name.into(), seats: seats.collect(), deck_type: "Variant Magic - Freeform Unlimited Commander".into(), open, ..Default::default() }
}

/// What somebody who follows a game has of it.
#[derive(Default, Clone)]
pub struct View {
    pub state: State,
    pub stream: u32,
    pub n: u32,
    pub ask: Option<Ask>,
    pub over: Option<proto::Over>,
    /// The end of the log, as far as it was sent.
    pub log: Vec<String>,
}
impl View {
    /// Whether this came before. It can, right after following again.
    pub fn had(&self, u: &Update) -> bool {
        u.stream == self.stream && self.stream != 0 && !u.state.whole && u.n <= self.n
    }
    /// Takes over an update, and says what is odd about it.
    pub fn take(&mut self, u: &Update) -> Vec<String> {
        let mut odd = vec![];
        let whole = u.state.whole;
        if u.stream != self.stream && !whole && !u.over.is_set() {
            odd.push("another stream that does not begin with everything".into());
        }
        if u.stream == self.stream && !whole && u.n != self.n + 1 {
            odd.push(format!("update {} after {}", u.n, self.n));
        }
        (self.stream, self.n) = (u.stream, u.n);
        if u.state.is_set() {
            state::apply(&mut self.state, &u.state);
        }
        if whole {
            self.ask = None;
            self.log.clear();
        }
        self.log.extend(u.events.iter().filter(|e| e.kind == proto::event::Kind::KIND_LOG).map(|e| format!("{} {} {}", e.at, e.turn, said(e))));
        if u.no_ask {
            self.ask = None;
        }
        if u.ask.is_set() {
            self.ask = Some((*u.ask).clone());
        }
        if u.over.is_set() {
            self.over = Some((*u.over).clone());
            self.ask = None;
        }
        odd.extend(self.faults());
        odd
    }
    /// Whether everything that is named is there.
    fn faults(&self) -> Vec<String> {
        let s = &self.state;
        let mut out = vec![];
        let there: std::collections::HashSet<u32> = s.objects.iter().map(|o| o.id).chain(s.players.iter().map(|p| p.id)).chain([0]).collect();
        let cards: std::collections::HashSet<u32> = s.cards.iter().map(|c| c.id).chain([0]).collect();
        for o in &s.objects {
            if !cards.contains(&o.card.unwrap_or(0)) {
                out.push("an object whose card was not sent".into());
            }
            for (what, id) in [("owner", o.owner), ("controller", o.controller), ("attached_to", o.attached_to), ("attacking", o.attacking), ("source", o.source)] {
                if !there.contains(&id.unwrap_or(0)) {
                    out.push(format!("an object whose {what} is not there"));
                }
            }
            if o.targets.all.iter().chain(&o.blocking.all).any(|t| !there.contains(t)) {
                out.push("an object that names what is not there".into());
            }
        }
        if let Some(a) = &self.ask {
            for c in &a.choices {
                if !there.contains(&c.object) || c.to.iter().chain(&c.pile).any(|t| !there.contains(t)) {
                    out.push(format!("a choice of what is not there: {}", a.text));
                }
                // Some cards of XMage's put a question with one answer, and leave the other blank.
                if c.object == 0 && c.text.is_empty() && c.pile.is_empty() && c.act != Act::ACT_NO {
                    out.push(format!("a choice that says nothing: {:?} {}", a.kind, a.text));
                }
            }
        }
        out
    }
    pub fn name(&self, id: u32) -> String {
        if let Some(p) = self.state.players.iter().find(|p| p.id == id) {
            return p.name.clone().unwrap_or_default();
        }
        let o = self.state.objects.iter().find(|o| o.id == id);
        let c = o.and_then(|o| state::card(&self.state, o.card.unwrap_or(0)));
        c.map_or_else(|| format!("#{id}"), |c| c.name.clone())
    }
    /// The game in words, with nothing in it that depends on what things are called. After an engine was
    /// down it calls them something else.
    pub fn told(&self) -> Vec<String> {
        let s = &self.state;
        let label = |id: u32| if id == 0 { "nothing".to_string() } else { self.name(id) };
        let labels = |ids: &[u32]| ids.iter().map(|i| label(*i)).collect::<Vec<_>>().join("+");
        let mut objects: Vec<&Object> = s.objects.iter().collect();
        objects.sort_by_key(|o| o.order);
        let mut out: Vec<String> = vec![];
        for (i, o) in objects.iter().enumerate() {
            let zone = o.zone.unwrap_or_default();
            let place = matches!(zone, z if z == proto::Zone::ZONE_STACK || z == proto::Zone::ZONE_GRAVEYARD);
            let before = objects[..i].iter().filter(|x| x.zone == o.zone && x.owner == o.owner).count();
            let card = state::card(s, o.card.unwrap_or(0)).map(|c| proto::Card { id: 0, ..c.clone() });
            let rest = Object { id: 0, card: None, owner: None, controller: None, order: None, attached_to: None, attacking: None, source: None, blocking: Default::default(), targets: Default::default(), ..(*o).clone() };
            out.push(format!(
                "{zone:?} {} of {} by {}; on {}, attacks {}, from {}, blocks {}, aims at {}; {rest:?} {card:?}",
                if place { before.to_string() } else { String::new() }, label(o.owner.unwrap_or(0)), label(o.controller.unwrap_or(0)), label(o.attached_to.unwrap_or(0)), label(o.attacking.unwrap_or(0)),
                label(o.source.unwrap_or(0)), labels(&o.blocking.all), labels(&o.targets.all)
            ));
        }
        out.sort();
        for p in &s.players {
            let wounds: Vec<String> = p.wounds.all.iter().map(|w| format!("{w:?}").split("from").next().unwrap_or("").to_string()).collect();
            out.push(format!("{:?} {}", proto::Player { id: 0, wounds: Default::default(), ..p.clone() }, wounds.len()));
        }
        let t = &s.turn;
        out.push(format!("turn {} {}.{} {} {} {:?} {} {}", t.number, t.round, t.place, label(t.active), label(t.priority), t.step, label(t.waiting), t.storm));
        out.extend(s.piles.all.iter().map(|p| format!("{} {}", p.title, labels(&p.objects))));
        if let Some(a) = &self.ask {
            let choices: Vec<String> = a.choices.iter().map(|c| format!("{:?} {} {} {} to {} of {} {} {} {}", c.act, label(c.object), c.text, c.cost, labels(&c.to), labels(&c.pile), c.chosen, c.min, c.max)).collect();
            out.push(format!("asked {} {:?} {} {} {} {}..{} {choices:?}", a.q, a.kind, a.text, label(a.object), a.cost, a.min, a.max));
        }
        out
    }
    /// The same for everyone who sees the same, whatever they call things.
    pub fn print(&self) -> (Vec<Object>, String) {
        let mut objects = self.state.objects.clone();
        let mut cards = vec![];
        for o in &mut objects {
            let c = state::card(&self.state, o.card.unwrap_or(0)).cloned().unwrap_or_default();
            cards.push(proto::Card { id: 0, ..c });
            o.card = None;
        }
        let rest = State { cards, objects: vec![], ..self.state.clone() };
        (objects, format!("{rest:?} {:?}", self.ask))
    }
}

/// Somebody at a table who answers at random.
#[derive(Default)]
struct Bot {
    turn: u32,
    /// How often each thing was tried this turn.
    tried: FxHashMap<String, u32>,
    last: String,
    same: u32,
    /// What can be said, after something that could not.
    words: Vec<String>,
}
const WORDS: &[&str] = &["Goblin", "Human", "Lightning Bolt", "Sol Ring", "Island", "Elf", "Flying"];
impl Bot {
    fn picks(&mut self, v: &View, a: &Ask, rng: &mut Heap) -> Vec<Pick> {
        let mut below = |n: usize| (rng.random() >> 8) as usize % n.max(1);
        if v.state.turn.number != self.turn {
            self.turn = v.state.turn.number;
            self.tried.clear();
        }
        let sig = format!("{:?} {}", a.kind, a.text);
        self.same = if sig == self.last { self.same + 1 } else { 0 };
        self.last = sig.clone();
        let pick = |c: &proto::Choice| Pick { choice: c.id, ..Default::default() };
        let mut mix = |n: usize| {
            let mut all: Vec<usize> = (0..n).collect();
            (1..n).rev().for_each(|i| all.swap(i, below(i + 1)));
            all
        };
        let kind = a.kind.as_known().unwrap_or_default();
        match kind {
            Kind::KIND_PRIORITY => {
                for i in mix(a.choices.len()) {
                    let c = &a.choices[i];
                    if c.act == Act::ACT_MANA && mix(12)[0] != 0 {
                        continue;
                    }
                    let n = self.tried.entry(format!("{} {}", v.name(c.object), c.text)).or_default();
                    if *n < 2 && self.same < 60 {
                        *n += 1;
                        return vec![pick(c)];
                    }
                }
                vec![]
            }
            Kind::KIND_ATTACK | Kind::KIND_BLOCK => {
                let n = self.tried.entry(sig).or_default();
                *n += 1;
                let odds = if kind == Kind::KIND_ATTACK { 2 } else { 3 };
                // Now and then again: some creatures have to attack, and until they do it is asked again.
                if *n > 3 && *n % 7 != 0 {
                    return vec![];
                }
                let all = kind == Kind::KIND_ATTACK && *n > 3 && *n % 14 == 0;
                mix(a.choices.len()).into_iter().enumerate().filter(|(i, _)| all || i % odds == 0).map(|(i, at)| {
                    let c = &a.choices[at];
                    Pick { to: c.to[i % c.to.len()], ..pick(c) }
                }).collect()
            }
            Kind::KIND_CHOOSE if a.choices.iter().any(|c| c.act == Act::ACT_NO) => {
                let no = a.text.contains("ulligan") || self.same > 60 || mix(4)[0] == 0;
                a.choices.iter().filter(|c| (c.act == Act::ACT_NO) == no).map(pick).collect()
            }
            Kind::KIND_CHOOSE | Kind::KIND_ORDER => {
                if a.may_pass && (a.choices.is_empty() || self.same > 60 || mix(8)[0] == 0) {
                    return vec![];
                }
                let (min, max) = (a.min.max(1) as usize, a.max.max(1) as usize);
                // Not always as many as can be, and rarely a great many.
                let n = (min + mix((max - min + 1).min(4))[0]).min(max);
                mix(a.choices.len()).into_iter().take(n).map(|i| pick(&a.choices[i])).collect()
            }
            Kind::KIND_PAY => {
                if self.same > a.choices.len() as u32 + 6 { vec![] } else { mix(a.choices.len()).into_iter().flat_map(|i| std::iter::repeat_n(pick(&a.choices[i]), a.choices[i].max.max(1) as usize)).collect() }
            }
            Kind::KIND_NUMBER => {
                let many = (a.max - a.min).clamp(0, 5) as usize;
                vec![Pick { number: a.min + mix(many + 1)[0] as i32, ..Default::default() }]
            }
            Kind::KIND_SPLIT => {
                let mut left = a.min - a.choices.iter().map(|c| c.min).sum::<i32>();
                let mut out = vec![];
                for i in mix(a.choices.len()) {
                    let c = &a.choices[i];
                    let more = left.clamp(0, c.max - c.min);
                    left -= more;
                    out.push(Pick { number: c.min + more, ..pick(c) });
                }
                out
            }
            Kind::KIND_WORD => {
                let can = std::mem::take(&mut self.words);
                let word = if can.is_empty() { WORDS[mix(WORDS.len())[0]].to_string() } else { can[mix(can.len())[0]].clone() };
                vec![Pick { text: word, ..Default::default() }]
            }
            Kind::KIND_UNSPECIFIED => vec![],
        }
    }
}

#[derive(Default, Debug)]
pub struct Report {
    pub games: usize,
    pub finished: usize,
    pub turns: u32,
    pub latest: u32,
    pub answers: u64,
    /// How often somebody went round a loop.
    pub loops: u64,
    /// How often the log said which card on the table it was about.
    pub named: u64,
    pub updates: u64,
    pub bytes: u64,
    /// Cards sent, and what that was in bytes.
    pub cards: u64,
    pub card_bytes: u64,
    pub wholes: u64,
    /// Second looks at the same game, and ones that went on where they had been.
    pub compared: u64,
    pub resumed: u64,
    /// How often the connection was gone.
    pub redialled: u32,
    pub errors: BTreeMap<String, u32>,
    /// Answers that led back to the same question, by what it was.
    pub nowhere: BTreeMap<String, u32>,
    pub kinds: BTreeMap<String, u32>,
    pub ends: Vec<String>,
    /// From an answer to the next question at the same table, whoever it is for, in microseconds, sorted.
    pub waits: Vec<u64>,
}

/// The number a bot has for a game it looks at a second time.
const AGAIN: u32 = 1 << 20;

/// A table as those who sit at it know it.
#[derive(Default)]
pub struct Place {
    pub id: String,
    /// For every seat, and one to watch.
    pub keys: Vec<String>,
    pub over: Option<String>,
    /// That is because no engine knows the game any more.
    pub gone: bool,
    /// Those that were taken.
    pub answers: usize,
    /// How often the rules engine could not do something.
    pub errors: usize,
    answered: Option<Instant>,
}
/// Bots at several tables, over one connection.
pub struct Crowd {
    at: String,
    key: String,
    pub wire: Caller,
    pub tables: Vec<Place>,
    pub views: FxHashMap<u32, View>,
    pub rng: Heap,
    pub report: Report,
    bots: FxHashMap<u32, Bot>,
    /// Who has a question they have not answered, by the numbers of their games.
    open: BTreeSet<u32>,
    /// What was answered: the game's number, the question and the picks.
    said: FxHashMap<u32, Said>,
    last: FxHashMap<u32, (Ask, Vec<Pick>)>,
    /// Follows that have no reply yet, and those that have to be tried again.
    asked: FxHashMap<u32, u32>,
    away: Vec<(Instant, u32)>,
    /// Now and then looks a second time, or lets go and comes back.
    pub restless: bool,
    trace: bool,
}
impl Plays for Crowd {
    fn answers(&self, table: usize) -> usize {
        self.tables[table].answers
    }
    fn has_gone_on(&self, table: usize, before: usize) -> bool {
        let t = &self.tables[table];
        t.answers > before + 1 || !t.gone && t.over.as_deref().is_some_and(is_played)
    }
    fn play_for(&mut self, long: Duration) -> Res<()> {
        self.play_on(long)
    }
}
impl Crowd {
    /// Starts all these tables and sits down at them.
    pub fn sit(at: &str, key: &str, tables: &[Vec<Seat>], seed: u64) -> Res<Crowd> {
        let mut rng = Heap::default();
        rng.seed(seed);
        let mut c = Crowd {
            at: at.into(), key: key.into(), wire: Caller::with(at, key)?, tables: vec![], views: Default::default(), rng, report: Report { games: tables.len(), ..Default::default() },
            bots: Default::default(), open: Default::default(), said: Default::default(), last: Default::default(), asked: Default::default(), away: vec![], restless: false, trace: std::env::var_os("TRACE").is_some(),
        };
        let ids = tables.iter().enumerate().map(|(t, seats)| c.wire.tell(table(seats, &format!("table {t}"), t % 2 == 1))).collect::<Res<Vec<_>>>()?;
        let mut started: FxHashMap<u32, proto::Started> = Default::default();
        let until = Instant::now() + Duration::from_secs(60);
        while started.len() < ids.len() {
            match c.wire.packet(until)? {
                Some(packet::What::Reply(r)) => match r.what {
                    Some(reply::What::Started(s)) => drop(started.insert(r.id, *s)),
                    _ => return Err(format!("no game: {}", r.error.text)),
                },
                Some(packet::What::Update(_)) => {}
                None => return Err("the games do not start".into()),
            }
        }
        for id in ids {
            let s = started.remove(&id).unwrap();
            c.tables.push(Place { id: s.game.clone(), keys: s.keys.iter().chain([&s.watch_key]).cloned().collect(), ..Default::default() });
        }
        c.follow()?;
        Ok(c)
    }
    /// The number for a seat at a table.
    pub fn number(t: usize, i: usize) -> u32 {
        (t * 16 + i + 1) as u32
    }
    pub fn place(n: u32) -> (usize, usize) {
        let n = (n % AGAIN - 1) as usize;
        (n / 16, n % 16)
    }
    fn follow(&mut self) -> Res<()> {
        let all: Vec<u32> = self.tables.iter().enumerate().filter(|t| t.1.over.is_none()).flat_map(|(t, p)| (0..p.keys.len()).map(move |i| Crowd::number(t, i))).collect();
        all.into_iter().try_for_each(|n| self.follow_one(n))
    }
    /// Follows from this seat, going on from what it has.
    fn follow_one(&mut self, n: u32) -> Res<()> {
        let (t, i) = Crowd::place(n);
        let p = &self.tables[t];
        let (stream, at) = self.views.get(&n).map_or((0, 0), |v| (v.stream, v.n));
        let id = self.wire.tell(proto::Follow { r#as: n, game: p.id.clone(), key: p.keys[i].clone(), stream, n: at, ..Default::default() })?;
        self.asked.insert(id, n);
        Ok(())
    }
    /// Dials again and goes on with every game, as whoever was cut off does.
    pub fn again(&mut self) -> Res<()> {
        let until = Instant::now() + Duration::from_secs(30);
        let (at, key) = (self.at.clone(), self.key.clone());
        let bytes = self.wire.bytes;
        self.wire = loop {
            match Caller::with(&at, &key) {
                Ok(w) => break w,
                Err(e) if Instant::now() > until => return Err(e),
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        };
        self.wire.bytes = bytes;
        self.said.clear();
        self.last.clear();
        self.asked.clear();
        self.away.clear();
        self.open.clear();
        self.tables.iter_mut().for_each(|t| t.answered = None);
        self.report.redialled += 1;
        self.follow()
    }
    pub fn is_over(&self) -> bool {
        self.tables.iter().all(|t| t.over.is_some())
    }
    /// Whether every seat has been told that it follows its game.
    pub fn is_following(&self) -> bool {
        self.asked.is_empty() && self.away.is_empty()
    }

    fn wrong(&mut self, what: String) {
        *self.report.errors.entry(what).or_default() += 1;
    }
    /// Plays for this long, or only listens. Gives an error as soon as the connection is gone.
    pub fn play(&mut self, long: Duration, answer: bool) -> Res<()> {
        let until = Instant::now() + long;
        while Instant::now() < until && !self.is_over() {
            while let Some(n) = if answer { self.open.pop_first() } else { None } {
                self.answer(n)?;
            }
            let late: Vec<u32> = self.away.iter().filter(|a| a.0 < Instant::now()).map(|a| a.1).collect();
            self.away.retain(|a| !late.contains(&a.1));
            late.into_iter().try_for_each(|n| self.follow_one(n))?;
            match self.wire.packet(until.min(Instant::now() + Duration::from_millis(100)))? {
                Some(packet::What::Reply(r)) => self.reply(*r)?,
                Some(packet::What::Update(u)) => self.update(*u)?,
                None => {}
            }
        }
        Ok(())
    }
    /// The same, starting over whenever the connection is gone.
    pub fn play_on(&mut self, long: Duration) -> Res<()> {
        let until = Instant::now() + long;
        while Instant::now() < until && !self.is_over() {
            if self.play(until - Instant::now(), true).is_err() {
                self.again()?;
            }
        }
        Ok(())
    }
    /// Listens until nothing more comes, with every question left open.
    pub fn settle(&mut self) -> Res<()> {
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            // Those that are open are kept to be answered later.
            let open = std::mem::take(&mut self.open);
            match self.wire.packet(Instant::now() + Duration::from_millis(1200))? {
                Some(packet::What::Reply(r)) => self.reply(*r)?,
                Some(packet::What::Update(u)) => self.update(*u)?,
                // A move that takes long is waited for.
                None if Instant::now() < until && (!self.asked.is_empty() || self.tables.iter().any(|t| t.answered.is_some() && t.over.is_none())) => {}
                None if self.away.is_empty() => {
                    self.open.extend(open);
                    return Ok(());
                }
                None => {
                    let late = std::mem::take(&mut self.away);
                    late.into_iter().try_for_each(|a| self.follow_one(a.1))?;
                }
            }
            self.open.extend(open);
        }
    }
    fn answer(&mut self, n: u32) -> Res<()> {
        let Some((v, a)) = self.views.get(&n).and_then(|v| Some((v, v.ask.clone()?))) else { return Ok(()) };
        let picks = self.bots.entry(n).or_default().picks(v, &a, &mut self.rng);
        // TRACE=1 says what each is asked and what it answers.
        if self.trace {
            let what = |p: &Pick| {
                let c = a.choices.iter().find(|c| c.id == p.choice).cloned().unwrap_or_default();
                format!("{} {} {}{}{}", v.name(c.object), c.text, if p.to == 0 { String::new() } else { v.name(p.to) }, if p.number == 0 { String::new() } else { p.number.to_string() }, p.text)
            };
            println!("{n} q{} {:?} {} [{}] {}..{}{} of {} {}: {}", a.q, a.kind.as_known().unwrap_or_default(), a.text.replace('\n', " / "), v.name(a.object), a.min, a.max, if a.may_pass { " or none" } else { "" }, a.choices.len(), a.cost, picks.iter().map(what).collect::<Vec<_>>().join("; "));
        }
        let mut below = |n: u32| (self.rng.random() >> 8) as u32 % n;
        if self.restless && below(60) == 0 {
            // How much they want to be asked, or that they want to be asked again.
            let mut stops = || proto::Stops { steps: (1..14).filter(|_| below(2) == 0).map(|n: i32| n.into()).collect(), ..Default::default() };
            let (mine, theirs) = (stops(), stops());
            let what: What = match below(3) {
                0 => proto::Attend { game: n, ..Default::default() }.into(),
                1 => proto::Settings { game: n, mine: mine.into(), theirs: theirs.into(), ask_all: below(2) == 0, ..Default::default() }.into(),
                _ => proto::Settings { game: n, ..Default::default() }.into(),
            };
            self.wire.tell(what)?;
        }
        // Now and then they pass for a while.
        let (until, always) = (if below(6) == 0 { below(4) } else { 0 }, if below(12) == 0 { below(3) } else { 0 });
        // And they go round a loop, or let somebody else do that.
        let round = picks.first().filter(|_| picks.len() == 1).and_then(|p| a.choices.iter().find(|c| c.id == p.choice)).is_some_and(|c| c.round > 0);
        let times = if round && below(3) == 0 { 2 + below(6) } else if a.repeats > 0 && picks.is_empty() { below(a.repeats + 1) } else { 0 };
        self.report.loops += (round && times > 0) as u64;
        self.say(n, a, picks, until, always, times)
    }
    /// Answers the question this seat has with these picks.
    pub fn send(&mut self, n: u32, a: Ask, picks: Vec<Pick>) -> Res<()> {
        self.say(n, a, picks, 0, 0, 0)
    }
    /// Answers the question this seat has, and is gone at once.
    pub fn answer_and_go(&mut self, n: u32) -> Res<()> {
        self.answer(n)?;
        self.wire.tell(proto::Unfollow { game: n, ..Default::default() }).map(|_| ())
    }
    fn say(&mut self, n: u32, a: Ask, picks: Vec<Pick>, until: u32, always: u32, times: u32) -> Res<()> {
        self.tables[Crowd::place(n).0].answered = Some(Instant::now());
        self.open.remove(&n);
        let stream = self.stream(n);
        let id = self.wire.tell(proto::Answer { game: n, q: a.q, picks: picks.clone(), until: (until as i32).into(), always: (always as i32).into(), times, stream, ..Default::default() })?;
        self.last.insert(n, (a.clone(), picks.clone()));
        self.said.insert(id, Said { n, ask: a, picks, stream });
        Ok(())
    }
    fn stream(&self, n: u32) -> u32 {
        self.views.get(&n).map_or(0, |v| v.stream)
    }
    fn reply(&mut self, r: proto::Reply) -> Res<()> {
        let code = r.error.code.as_known().unwrap_or_default();
        if let Some(n) = self.asked.remove(&r.id) {
            let t = Crowd::place(n).0;
            match code {
                _ if !r.error.is_set() => {
                    // Its question may be the one from before, and nobody will put it again.
                    if n < AGAIN && self.views.get(&n).is_some_and(|v| v.ask.is_some()) {
                        self.open.insert(n);
                    }
                }
                Code::CODE_AWAY => self.away.push((Instant::now() + Duration::from_millis(200), n)),
                Code::CODE_NO_GAME => (self.tables[t].over, self.tables[t].gone) = (Some(r.error.text.clone()), true),
                _ => self.wrong(format!("cannot follow: {}", r.error.text)),
            }
            return Ok(());
        }
        let was = self.said.remove(&r.id);
        if !r.error.is_set() {
            if let Some(x) = was {
                self.tables[Crowd::place(x.n).0].answers += 1;
                self.report.answers += 1;
            }
            return Ok(());
        }
        match was {
            // Not every word can be chosen, so one of those that can is said next.
            Some(Said { n, ask, .. }) if ask.kind == Kind::KIND_WORD && code == Code::CODE_BAD_ANSWER => {
                if r.error.words.is_empty() {
                    self.wrong(format!("no word can be chosen: {}", ask.text));
                }
                self.bots.entry(n).or_default().words = r.error.words.clone();
                self.open.insert(n);
            }
            // It was answered before the connection was gone.
            Some(_) if code == Code::CODE_TOO_LATE && self.report.redialled + self.report.resumed as u32 > 0 => {}
            // The router could not hand it on to an engine that has just gone down. It cuts the connection
            // then, and the question comes again.
            Some(_) if code == Code::CODE_AWAY => {}
            // It was on its way when the game was made again.
            Some(x) if code == Code::CODE_TOO_LATE && x.stream != self.stream(x.n) => {}
            Some(Said { ask, picks, .. }) => self.wrong(format!("{code:?} for {:?} {} with {picks:?}: {}", ask.kind, ask.text, r.error.text)),
            None => self.wrong(format!("{code:?}: {}", r.error.text)),
        }
        Ok(())
    }
    fn update(&mut self, u: Update) -> Res<()> {
        let out = &mut self.report;
        out.updates += 1;
        out.cards += u.state.cards.len() as u64;
        out.card_bytes += u.state.cards.iter().map(|c| c.encoded_len() as u64).sum::<u64>();
        out.wholes += u.state.whole as u64;
        let (t, i) = Crowd::place(u.game);
        if u.game >= AGAIN {
            // The same as what has come bit by bit? If it is not whole, it came before the server heard
            // that one look was enough.
            // A seat that is only now being followed again is behind.
            let behind = self.asked.values().any(|n| *n == u.game - AGAIN);
            if u.state.whole && !behind {
                let mut v = View::default();
                v.take(&u);
                let own = &self.views[&(u.game - AGAIN)];
                out.compared += 1;
                if v.n != own.n || v.stream != own.stream {
                    self.wrong("a second look at another moment".into());
                } else if v.print() != own.print() {
                    self.wrong("a second look shows something else".into());
                }
            }
            if u.state.whole {
                self.wire.tell(proto::Unfollow { game: u.game, ..Default::default() })?;
            }
            return Ok(());
        }
        for e in u.events.iter().filter(|e| e.kind == proto::event::Kind::KIND_ERROR && !u.state.whole) {
            let mut what = said(e);
            if let Some((a, _)) = self.last.get(&u.game).filter(|_| what.contains("could not be done")) {
                what += &format!(" After {:?} {}", a.kind, a.text);
            }
            *out.errors.entry(what).or_default() += 1;
            self.tables[t].errors += (i == 0) as usize;
        }
        let v = self.views.entry(u.game).or_default();
        if v.had(&u) {
            return Ok(());
        }
        let odd = v.take(&u);
        self.report.named += u.events.iter().flat_map(|e| &e.words).filter(|w| w.object != 0 && v.state.objects.iter().any(|o| o.id == w.object)).count() as u64;
        self.report.latest = self.report.latest.max(v.state.turn.number);
        let (over, ask, turns) = (v.over.clone(), v.ask.clone(), v.state.turn.number);
        let who = over.iter().flat_map(|o| &o.winners).map(|w| v.name(*w)).collect::<Vec<_>>().join(", ");
        odd.into_iter().for_each(|o| self.wrong(o));
        if let Some(o) = over {
            self.open.remove(&u.game);
            if self.tables[t].over.is_none() {
                self.report.finished += 1;
                self.report.turns += turns;
                self.report.ends.push(format!("{} (won by {who})", o.text));
                self.tables[t].over = Some(o.text);
            }
            return Ok(());
        }
        let roll = self.rng.random() >> 8;
        if self.restless && roll % 150 == 0 {
            if roll % 4 != 0 {
                let p = &self.tables[t];
                self.wire.tell(proto::Follow { r#as: u.game + AGAIN, game: p.id.clone(), key: p.keys[i].clone(), ..Default::default() })?;
            } else {
                // Cut off, and there again.
                self.wire.tell(proto::Unfollow { game: u.game, ..Default::default() })?;
                self.report.resumed += 1;
                self.follow_one(u.game)?;
            }
        }
        let Some(a) = ask else {
            self.open.remove(&u.game);
            return Ok(());
        };
        if !u.ask.is_set() {
            return Ok(());
        }
        if let Some((was, picks)) = self.last.get(&u.game) {
            if was.q == a.q && !u.state.whole && !u.events.iter().any(|e| e.kind == proto::event::Kind::KIND_ERROR) {
                // Only shown again.
                return Ok(());
            }
            if was.q != a.q && !picks.is_empty() && was.choices == a.choices && (was.kind, &was.text) == (a.kind, &a.text) {
                let c = was.choices.iter().find(|c| c.id == picks[0].choice).cloned().unwrap_or_default();
                let what = format!("{:?} {}: {:?} {} {}", a.kind.as_known().unwrap_or_default(), a.text, c.act.as_known().unwrap_or_default(), self.views[&u.game].name(c.object), c.text);
                *self.report.nowhere.entry(what).or_default() += 1;
            }
        }
        if let Some(at) = self.tables[t].answered.take() {
            self.report.waits.push(at.elapsed().as_micros() as u64);
        }
        *self.report.kinds.entry(format!("{:?}", a.kind.as_known().unwrap_or_default())).or_default() += 1;
        self.open.insert(u.game);
        Ok(())
    }
}
/// An answer that was sent: from which seat, to what, and in which run of updates that was read.
struct Said {
    n: u32,
    ask: Ask,
    picks: Vec<Pick>,
    stream: u32,
}
/// A line of the log as text.
pub fn said(e: &proto::Event) -> String {
    e.words.iter().map(|w| w.text.as_str()).collect()
}

/// Plays these tables at once over one connection until they end or time runs out.
pub fn play(addr: &str, tables: &[Vec<Seat>], seed: u64, until: Instant) -> Res<Report> {
    let mut c = Crowd::sit(addr, &setting("ENGINE_KEY").unwrap_or_default(), tables, seed)?;
    c.restless = true;
    c.play(until.saturating_duration_since(Instant::now()), true)?;
    let mut out = c.report;
    if out.finished > 0 && out.named == 0 {
        out.errors.insert("the log never says which card it is about".into(), 1);
    }
    out.bytes = c.wire.bytes;
    out.waits.sort_unstable();
    Ok(out)
}

/// Looks on and prints what is said, until the game is over.
pub fn listen(addr: &str, game: &str, key: &str, raw: bool) -> Res<()> {
    let mut c = Caller::open(addr)?;
    c.ask(proto::Follow { r#as: 1, game: game.into(), key: key.into(), seat: key.is_empty().then_some(0), ..Default::default() })?;
    let mut v = View::default();
    while v.over.is_none() {
        let u = match c.updates.pop_front() {
            Some(u) => u,
            None => match c.packet(Instant::now() + Duration::from_secs(60))? {
                Some(packet::What::Update(u)) => *u,
                _ => continue,
            },
        };
        v.take(&u);
        if raw {
            println!("{}", buffa::text::encode_to_string(&u));
            continue;
        }
        for e in &u.events {
            println!("{}.{} {}", v.state.turn.round, v.state.turn.place, said(e));
        }
        if let Some(a) = &v.ask {
            println!("    ? {} ({} choices)", a.text.replace('\n', " / "), a.choices.len());
        }
    }
    println!("{}", v.over.map(|o| o.text.clone()).unwrap_or_default());
    Ok(())
}

/// One game played as fast as it goes, on this thread and without a wire: how many answers, how long
/// that took and how many bytes were sent. Everyone at the table follows it, and nobody else.
pub fn bench(prog: &std::sync::Arc<crate::vm::program::Program>, start: &crate::diary::Start, seed: u64, most: u64, until: Instant, profile: bool) -> (u64, Duration, u64, crate::live::Live) {
    use crate::desk::{Desk, Follower};
    use std::sync::{Arc, Mutex};
    let mut live = start.deal_at(prog, Arc::new(Mutex::new(Desk::new(false)))).unwrap();
    if profile {
        live.vm().start_profile();
    }
    let sent: Arc<Mutex<Vec<Arc<[u8]>>>> = Default::default();
    for i in 0..start.seats.len() {
        let to = sent.clone();
        live.follow(i, Follower { peer: 1, game: i as u32 + 1, out: Arc::new(move |b| to.lock().unwrap().push(b)) }, 0, 0);
    }
    let mut rng = Heap::default();
    rng.seed(seed);
    let mut seats: Vec<(Bot, View)> = start.seats.iter().map(|_| Default::default()).collect();
    let (mut took, mut answers, mut bytes) = (Duration::ZERO, 0, 0);
    let at = Instant::now();
    live.start();
    took += at.elapsed();
    while !live.is_over() && answers < most && Instant::now() < until {
        for b in std::mem::take(&mut *sent.lock().unwrap()) {
            bytes += b.len() as u64;
            let Some(packet::What::Update(u)) = Packet::decode_from_slice(&b[4..]).unwrap().what else { continue };
            seats[u.game as usize - 1].1.take(&u);
        }
        let Some((i, a)) = seats.iter().enumerate().find_map(|(i, s)| Some((i, s.1.ask.clone()?))) else { break };
        let (bot, view) = &mut seats[i];
        let picks = bot.picks(view, &a, &mut rng);
        view.ask = None;
        let at = Instant::now();
        if live.pick(i, &proto::Answer { q: a.q, picks, ..Default::default() }, || {}).is_err() {
            view.ask = Some(a);
            if bot.same > 20 {
                break;
            }
        }
        took += at.elapsed();
        answers += 1;
    }
    (answers, took, bytes, live)
}
