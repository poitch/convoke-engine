//! Bots that play whole games by the engine's own protocol, knowing only what they are sent, and
//! somebody who looks on. The bots do not think. What they check is that every game can be played
//! like this, and that what they have been sent adds up.
use crate::bots::{own, Waits};
use crate::client::{said, Caller};
use crate::crash::{is_played, returns, Plays};
use crate::game::{self, Seat};
use crate::proto::{self, ask::Kind, choice::Act, packet, reply, request::What, Ask, Code, Object, Packet, Pick, State, Update};
use crate::state;
use crate::vm::value::Heap;
use crate::flags::{setting, talk};
use buffa::Message;
use rustc_hash::FxHashMap;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

type Res<T> = Result<T, String>;

pub fn deck(d: &game::Deck) -> proto::Deck {
    let lines = |l: &[game::Line]| -> Vec<proto::Line> {
        l.iter().map(|l| proto::Line { count: l.count, name: l.name.clone(), set: l.set.clone().unwrap_or_default(), number: l.number.clone().unwrap_or_default(), ..Default::default() }).collect()
    };
    proto::Deck { commanders: lines(&d.commanders), cards: lines(&d.cards), stickers: d.stickers.clone(), ..Default::default() }
}
pub fn table(seats: &[Seat], name: &str, open: bool) -> proto::Start {
    let seats = seats.iter().enumerate().map(|(i, s)| proto::Seat { name: format!("{} {}", s.name, i + 1), deck: deck(&s.deck).into(), computer: s.skill.unwrap_or(0) as u32, ..Default::default() });
    proto::Start { name: name.into(), seats: seats.collect(), deck_type: game::FREEFORM.into(), open, ..Default::default() }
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
    /// Whether all that is wrong with an answer is the word in it, as not every word can be chosen, and some that
    /// can are offered. One of those is said next, but not over and over, as it has to be taken.
    fn is_offered(&mut self, ask: &Ask, code: Code, words: &[String]) -> bool {
        self.words = words.to_vec();
        ask.kind == Kind::KIND_WORD && code == Code::CODE_BAD_ANSWER && !words.is_empty() && self.same <= 20
    }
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
    /// From an answer to the next question at the same table, whoever it is for.
    pub waits: Waits,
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
impl Place {
    fn of(s: &proto::Started) -> Place {
        Place { id: s.game.clone(), keys: s.keys.iter().chain([&s.watch_key]).cloned().collect(), ..Default::default() }
    }
    /// Whether its game was played to its end.
    pub fn is_played(&self) -> bool {
        !self.gone && self.over.as_deref().is_some_and(is_played)
    }
    /// How it has ended, if that is not how a game ends that is played.
    pub fn lost(&self) -> Option<&str> {
        self.over.as_deref().filter(|_| !self.is_played())
    }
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
    /// The last of these from each seat.
    last: FxHashMap<u32, Said>,
    /// Follows that have no reply yet, and those that have to be tried again.
    asked: FxHashMap<u32, u32>,
    away: Vec<(Instant, u32)>,
    /// What was asked to start, by table, for as long as nobody has said whether it did.
    starting: BTreeMap<usize, proto::Start>,
    /// Now and then looks a second time, or lets go and comes back.
    pub restless: bool,
    /// Whether they may be hung up on while they play, as a router does when an engine goes down.
    pub may_be_cut: bool,
    trace: bool,
}
impl Plays for Crowd {
    fn answers(&self, table: usize) -> usize {
        self.tables[table].answers
    }
    fn has_ended(&self, table: usize) -> bool {
        self.tables[table].over.is_some()
    }
    fn is_played(&self, table: usize) -> bool {
        self.tables[table].is_played()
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
            bots: Default::default(), open: Default::default(), said: Default::default(), last: Default::default(), asked: Default::default(), away: vec![], starting: Default::default(), restless: false, may_be_cut: false, trace: talk()?.trace,
        };
        if let Err(why) = c.start(tables).and_then(|_| c.follow()) {
            return Err(c.leave().map_or_else(|left| format!("{why}; {left}"), |_| why.clone()));
        }
        Ok(c)
    }
    /// Starts a game at each of these tables. If that fails for one, the others may have begun.
    fn start(&mut self, tables: &[Vec<Seat>]) -> Res<()> {
        let start = |(t, seats): (usize, &Vec<Seat>)| (t, proto::Start { token: own("start"), ..table(seats, &format!("table {t}"), t % 2 == 1) });
        self.starting = tables.iter().enumerate().map(start).collect();
        match self.begin(Duration::from_secs(60))?.first() {
            Some(why) => Err(format!("no game: {why}")),
            None => Ok(()),
        }
    }
    /// Asks for every game that nobody has said yet has begun, and gives the reasons why some do not.
    fn begin(&mut self, long: Duration) -> Res<Vec<String>> {
        let mut begun = BTreeMap::new();
        let r = self.begun(&mut begun, Instant::now() + long);
        // In the order in which they were asked for.
        self.tables.extend(begun.into_values());
        r
    }
    fn begun(&mut self, begun: &mut BTreeMap<usize, Place>, until: Instant) -> Res<Vec<String>> {
        let (mut ids, mut refused): (FxHashMap<u32, usize>, _) = (Default::default(), vec![]);
        for (t, start) in &self.starting {
            ids.insert(self.wire.tell(start.clone())?, *t);
        }
        while !ids.is_empty() {
            let Some(what) = self.wire.packet(until)? else { return Err("the games do not start".into()) };
            let packet::What::Reply(r) = what else { continue };
            let Some(t) = ids.remove(&r.id) else { continue };
            // Then it may have begun, and is to be asked for again.
            if r.error.code != Code::CODE_AWAY {
                self.starting.remove(&t);
            }
            match r.what {
                Some(reply::What::Started(s)) => drop(begun.insert(t, Place::of(&s))),
                _ => refused.push(r.error.text.clone()),
            }
        }
        Ok(refused)
    }
    /// Starts one more game, on the engine that this is a connection to, and plays until somebody there has
    /// answered.
    pub fn one_more(&mut self, on: &mut Caller, seats: &[Seat]) -> Res<()> {
        let t = self.tables.len();
        let Some(reply::What::Started(s)) = on.ask(table(seats, &format!("table {t}"), false))? else { return Err("no game, and no reason".into()) };
        self.tables.push(Place::of(&s));
        self.report.games += 1;
        (0..self.tables[t].keys.len()).try_for_each(|i| self.follow_one(Crowd::number(t, i)))?;
        let until = Instant::now() + Duration::from_secs(20);
        while self.tables[t].answers == 0 && self.tables[t].over.is_none() {
            if Instant::now() > until {
                return Err("nobody at a new game is asked anything".into());
            }
            self.play_on(Duration::from_millis(20))?;
        }
        Ok(())
    }
    /// Stops every game, by another connection if this one is gone. Else the server keeps one that is on for a
    /// day, and one that is over for an hour.
    fn leave(&mut self) -> Res<()> {
        let (until, mut connected) = (Instant::now() + Duration::from_secs(20), true);
        loop {
            let tried = if connected { self.stop() } else { self.dial().and_then(|_| self.stop()) };
            connected = tried.is_ok();
            let why = match tried {
                Ok(None) => return Ok(()),
                Ok(Some(why)) | Err(why) => why,
            };
            if Instant::now() > until {
                return Err(format!("not every game could be stopped: {why}"));
            }
            // An engine may be on its way back.
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    /// Stops what it can, and says why something cannot be stopped yet. An error is about the connection.
    fn stop(&mut self) -> Res<Option<String>> {
        // There has to be time for more than one connection.
        const ONE: Duration = Duration::from_secs(5);
        // What has begun without our having heard of it is known after this. What is refused has not.
        let heard = self.begin(ONE);
        let mut left = self.starting.first_key_value().map(|(t, _)| format!("nobody knows whether table {t} has a game"));
        for t in self.tables.iter_mut().filter(|t| !t.gone) {
            let r = self.wire.reply(proto::Stop { game: t.id.clone(), ..Default::default() }, ONE)?;
            t.gone = !r.error.is_set() || r.error.code == Code::CODE_NO_GAME;
            if !t.gone {
                left = Some(r.error.text.clone());
            }
        }
        heard.map(|_| left)
    }
    fn dial(&mut self) -> Res<()> {
        let bytes = self.wire.bytes;
        self.wire.hang_up();
        self.wire = Caller::with(&self.at, &self.key)?;
        self.wire.bytes = bytes;
        Ok(())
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
        while let Err(e) = self.dial() {
            if Instant::now() > until {
                return Err(e);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        self.said.clear();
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
    /// The seat at this table that has a question.
    pub fn asked_at(&self, t: usize) -> Option<u32> {
        (0..self.tables[t].keys.len()).map(|i| Crowd::number(t, i)).find(|n| self.views.get(n).is_some_and(|v| v.ask.is_some()))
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
    /// The same, starting over whenever the connection is gone, which is an error unless that may be.
    pub fn play_on(&mut self, long: Duration) -> Res<()> {
        let until = Instant::now() + long;
        while Instant::now() < until && !self.is_over() {
            if let Err(e) = self.play(until - Instant::now(), true) {
                if !(self.may_be_cut && self.wire.gone) {
                    self.wrong(e);
                }
                self.again()?;
            }
        }
        Ok(())
    }
    /// Listens until nothing more comes, with every question left open. A reply is waited for, and a move that
    /// takes long. It is an error if a reply does not come, if nobody is asked anything in a game that is on, or
    /// if there is never a pause.
    pub fn settle(&mut self) -> Res<()> {
        self.settle_by(Instant::now() + returns())
    }
    fn settle_by(&mut self, until: Instant) -> Res<()> {
        loop {
            match self.wire.packet(Instant::now() + Duration::from_millis(1200))? {
                Some(_) if Instant::now() > until => return Err("it does not come to rest".into()),
                Some(packet::What::Reply(r)) => self.reply(*r)?,
                Some(packet::What::Update(u)) => self.update(*u)?,
                None => {
                    let replies = self.asked.len() + self.said.len() + self.away.len();
                    let waits = |t: &usize| self.tables[*t].over.is_none() && (self.tables[*t].answered.is_some() || self.asked_at(*t).is_none());
                    let stuck: Vec<usize> = (0..self.tables.len()).filter(waits).collect();
                    if replies == 0 && stuck.is_empty() {
                        return Ok(());
                    }
                    if Instant::now() > until {
                        return Err(format!("there is no reply to {replies} requests, and nobody is asked anything in these games: {stuck:?}"));
                    }
                    let late = std::mem::take(&mut self.away);
                    late.into_iter().try_for_each(|a| self.follow_one(a.1))?;
                }
            }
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
        self.wire.tell(proto::Unfollow { game: n, ..Default::default() })?;
        // They do not hear it if they are asked next.
        self.tables[Crowd::place(n).0].answered = None;
        Ok(())
    }
    fn say(&mut self, n: u32, a: Ask, picks: Vec<Pick>, until: u32, always: u32, times: u32) -> Res<()> {
        self.tables[Crowd::place(n).0].answered = Some(Instant::now());
        self.open.remove(&n);
        let stream = self.stream(n);
        let id = self.wire.tell(proto::Answer { game: n, q: a.q, picks: picks.clone(), until: (until as i32).into(), always: (always as i32).into(), times, stream, ..Default::default() })?;
        let again = self.last.get(&n).is_some_and(|l| (l.ask.q, l.stream) == (a.q, stream) && !l.stands);
        let x = Said { id, n, ask: a, picks, stream, again, stands: false };
        self.last.insert(n, x.clone());
        self.said.insert(id, x);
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
        if let Some(x) = was.as_ref().filter(|_| !matches!(code, Code::CODE_TOO_LATE | Code::CODE_AWAY)) {
            // The question stands, so no other is on its way.
            self.tables[Crowd::place(x.n).0].answered = None;
            if let Some(l) = self.last.get_mut(&x.n).filter(|l| l.id == r.id) {
                l.stands = true;
            }
        }
        let offered = was.as_ref().is_some_and(|x| self.bots.entry(x.n).or_default().is_offered(&x.ask, code, &r.error.words));
        match was {
            Some(x) if offered => drop(self.open.insert(x.n)),
            // It was answered before they were cut off or came back, and the reply may have been lost.
            Some(x) if code == Code::CODE_TOO_LATE && x.again => {}
            // The router could not hand it on to an engine that has just gone down. It cuts the connection
            // then, and the question comes again.
            Some(_) if code == Code::CODE_AWAY => {}
            // It was on its way when the game was made again.
            Some(x) if code == Code::CODE_TOO_LATE && x.stream != self.stream(x.n) => {}
            Some(Said { ask, picks, .. }) => self.wrong(refused(&ask, &picks, code, &r.error.text)),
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
            if let Some(l) = self.last.get(&u.game).filter(|_| what.contains("could not be done")) {
                what += &format!(" After {:?} {}", l.ask.kind, l.ask.text);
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
        let (over, ask, turns, now) = (v.over.clone(), v.ask.clone(), v.state.turn.number, v.stream);
        let who = over.iter().flat_map(|o| &o.winners).map(|w| v.name(*w)).collect::<Vec<_>>().join(", ");
        odd.into_iter().for_each(|o| self.wrong(o));
        if let Some(o) = over {
            self.open.remove(&u.game);
            if self.tables[t].over.is_none() {
                if is_played(&o.text) {
                    self.report.finished += 1;
                    self.report.turns += turns;
                    self.report.ends.push(format!("{} (won by {who})", o.text));
                }
                self.tables[t].over = Some(o.text);
            }
            return Ok(());
        }
        let roll = self.rng.random() >> 8;
        // One who comes back twice at once is told that the first time does not count any more.
        if self.restless && roll % 150 == 0 && !self.asked.values().any(|n| *n == u.game) {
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
        if let Some(Said { ask: was, picks, stream, .. }) = self.last.get(&u.game) {
            if (was.q, *stream) == (a.q, now) && !u.state.whole && !u.events.iter().any(|e| e.kind == proto::event::Kind::KIND_ERROR) {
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
            self.report.waits.0.push(at.elapsed());
        }
        *self.report.kinds.entry(format!("{:?}", a.kind.as_known().unwrap_or_default())).or_default() += 1;
        self.open.insert(u.game);
        Ok(())
    }
}
/// An answer that was sent: by which request, from which seat, to what, and in which run of updates that
/// was read.
#[derive(Clone)]
struct Said {
    id: u32,
    n: u32,
    ask: Ask,
    picks: Vec<Pick>,
    stream: u32,
    /// Whether this seat had answered that already.
    again: bool,
    /// It was refused, and the question is still open.
    stands: bool,
}

/// Plays these tables at once over one connection until they end or time runs out.
pub fn play(addr: &str, tables: &[Vec<Seat>], seed: u64, until: Instant) -> Res<Report> {
    let mut c = Crowd::sit(addr, &setting("ENGINE_KEY")?.unwrap_or_default(), tables, seed)?;
    c.restless = true;
    // If the connection goes down there is still something to report, and something to stop.
    if let Err(e) = c.play(until.saturating_duration_since(Instant::now()), true) {
        c.wrong(e);
    }
    c.report.waits.end(c.tables.iter().filter(|t| t.over.is_none()).filter_map(|t| t.answered));
    // Whatever else goes wrong, no game may be lost here.
    let lost: Vec<String> = c.tables.iter().filter_map(|t| t.lost().map(String::from)).collect();
    lost.into_iter().for_each(|end| c.wrong(end));
    if let Err(e) = c.leave() {
        c.wrong(e);
    }
    let mut out = c.report;
    if out.finished > 0 && out.named == 0 {
        out.errors.insert("the log never says which card it is about".into(), 1);
    }
    out.bytes = c.wire.bytes;
    Ok(out)
}

/// Looks on and prints what is said, until the game is over.
pub fn listen(addr: &str, game: &str, key: &str, raw: bool) -> Res<()> {
    let mut c = Caller::with(addr, &setting("ENGINE_KEY")?.unwrap_or_default())?;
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

/// What there is to say of an answer that is refused.
fn refused(ask: &Ask, picks: &[Pick], code: Code, why: &str) -> String {
    format!("{code:?} for {:?} {} with {picks:?}: {why}", ask.kind, ask.text)
}

/// One game played as fast as it goes, on this thread and without a wire: how many answers, how long
/// that took and how many bytes were sent. Everyone at the table follows it, and nobody else.
pub fn bench(prog: &std::sync::Arc<crate::vm::program::Program>, start: &crate::diary::Start, seed: u64, most: u64, until: Instant, profile: bool) -> Res<(u64, Duration, u64, crate::live::Live)> {
    use crate::desk::{Desk, Follower};
    use std::sync::{Arc, Mutex};
    let mut live = start.deal_at(prog, Arc::new(Mutex::new(Desk::new(false))))?;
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
    loop {
        // Also what the last answer led to.
        for b in std::mem::take(&mut *sent.lock().unwrap()) {
            bytes += b.len() as u64;
            let Some(packet::What::Update(u)) = Packet::decode_from_slice(&b[4..]).unwrap().what else { continue };
            seats[u.game as usize - 1].1.take(&u);
        }
        if live.is_over() || answers >= most || Instant::now() >= until {
            break;
        }
        let Some((i, a)) = seats.iter().enumerate().find_map(|(i, s)| Some((i, s.1.ask.clone()?))) else { break };
        let (bot, view) = &mut seats[i];
        let picks = bot.picks(view, &a, &mut rng);
        view.ask = None;
        let x = proto::Answer { q: a.q, picks, ..Default::default() };
        let at = Instant::now();
        let done = live.pick(i, &x, || {});
        took += at.elapsed();
        match done {
            Ok(()) => answers += 1,
            Err(no) if bot.is_offered(&a, no.code, &no.words) => view.ask = Some(a),
            Err(no) => return Err(refused(&a, &x.picks, no.code, &no.text)),
        }
    }
    Ok((answers, took, bytes, live))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bots::stand_in::two;
    use crate::{desk::framed, door};
    use std::io::{BufReader, Read, Write};
    use std::net::{Shutdown, TcpStream};

    /// What an engine does in place of answering.
    enum Odd {
        HangUp,
        SayNothing,
        /// Something that is no packet, and to nothing that was asked.
        Noise,
        /// The usual, but it takes this long.
        Late(Duration),
        Refuse(Code),
        /// The answer, for the word in it, and this one would do.
        Offer(&'static str),
        /// Of a game that somebody follows or answers in, that it is over.
        End(&'static str),
        /// One question in that game.
        Ask(Kind),
    }
    /// An engine that calls each game by its name, and gives its address. It takes so many connections, one after
    /// another, and in the end says which games it was told to stop by each.
    fn engine(connections: usize, odd: impl FnMut(&What) -> Option<Odd> + Send + 'static) -> (String, std::thread::JoinHandle<Vec<Vec<String>>>) {
        engine_at("127.0.0.1:0", connections, odd)
    }
    fn engine_at(at: &str, connections: usize, mut odd: impl FnMut(&What) -> Option<Odd> + Send + 'static) -> (String, std::thread::JoinHandle<Vec<Vec<String>>>) {
        let l = std::net::TcpListener::bind(at).unwrap();
        let at = l.local_addr().unwrap().to_string();
        let work = move || {
            let mut tokens: std::collections::HashMap<String, String> = Default::default();
            let mut serve = |mut out: TcpStream| {
                let mut from = BufReader::new(out.try_clone().unwrap());
                from.read_exact(&mut [0; door::MAGIC.len()]).unwrap();
                let mut stopped = vec![];
                // Whoever is there may have hung up first. What they sent before that is still read.
                let mut put = |b: &[u8]| drop(out.write_all(&framed(b)));
                while let Ok(Some(b)) = door::read(&mut from, 1 << 20) {
                    let r = proto::Request::decode_from_slice(&b).unwrap();
                    let (what, mut to) = (r.what.unwrap(), proto::Reply { id: r.id, ..Default::default() });
                    if let What::Start(x) = &what {
                        // Asked for again, it is the same game.
                        assert_eq!(tokens.entry(x.name.clone()).or_insert(x.token.clone()), &x.token);
                        assert!(tokens.values().filter(|t| **t == x.token).count() == 1 && !x.token.is_empty());
                    }
                    // The first game is over by the time that somebody follows it.
                    let end = |game: u32, n: u32, how: &str| Some(Update { game, n, stream: 1, over: proto::Over { text: how.into(), ..Default::default() }.into(), ..Default::default() });
                    let mut more = None;
                    match (odd(&what), what) {
                        (Some(Odd::HangUp), _) => {
                            let _ = from.get_ref().shutdown(Shutdown::Both);
                            break;
                        }
                        (Some(Odd::SayNothing), _) => continue,
                        (Some(Odd::Noise), _) => {
                            put(&[0xFF; 3]);
                            continue;
                        }
                        (Some(Odd::Late(long)), _) => std::thread::sleep(long),
                        (Some(Odd::Refuse(code)), _) => to.error = proto::Error { code: code.into(), text: format!("{code:?}"), ..Default::default() }.into(),
                        (Some(Odd::Offer(word)), _) => to.error = proto::Error { code: Code::CODE_BAD_ANSWER.into(), words: vec![word.into()], ..Default::default() }.into(),
                        (_, What::Hello(_)) => to.what = Some(proto::Welcome::default().into()),
                        (_, What::Start(x)) => to.what = Some(proto::Started { game: x.name.clone(), keys: vec!["one".into(), "two".into()], ..Default::default() }.into()),
                        (_, What::Stop(x)) => stopped.push(x.game.clone()),
                        (Some(Odd::End(how)), What::Follow(x)) => more = end(x.r#as, 1, how),
                        (Some(Odd::End(how)), What::Answer(x)) => more = end(x.game, 2, how),
                        (Some(Odd::Ask(kind)), What::Follow(x)) => {
                            let ask = Ask { q: 1, kind: kind.into(), may_pass: true, ..Default::default() };
                            more = Some(Update { game: x.r#as, n: 1, stream: 1, state: proto::State { whole: true, ..Default::default() }.into(), ask: ask.into(), ..Default::default() });
                        }
                        (_, What::Follow(x)) if x.game == "table 0" => more = end(x.r#as, 1, "one has won"),
                        (_, What::Follow(_) | What::Unfollow(_)) => {}
                        (_, r) => panic!("{r:?}"),
                    }
                    for what in [Some(to.into()), more.map(Into::into)].into_iter().flatten() {
                        put(&Packet { what: Some(what), ..Default::default() }.encode_to_vec());
                    }
                }
                stopped
            };
            (0..connections).map(|_| serve(crate::wire::accept(&l))).collect()
        };
        (at, std::thread::spawn(work))
    }
    /// Does this the first time that something is asked, and nothing odd after that.
    fn once(is: impl Fn(&What) -> bool, odd: Odd) -> impl FnMut(&What) -> Option<Odd> {
        let mut odd = Some(odd);
        move |r| if is(r) { odd.take() } else { None }
    }
    fn starts(r: &What, name: &str) -> bool {
        matches!(r, What::Start(x) if x.name == name)
    }
    fn soon() -> Instant {
        Instant::now() + Duration::from_secs(2)
    }

    #[test]
    fn if_one_game_is_refused_the_others_are_stopped() {
        let (at, engine) = engine(1, |r| starts(r, "table 1").then_some(Odd::Refuse(Code::CODE_BAD_DECK)));
        assert_eq!(Crowd::sit(&at, "", &[two(), two(), two()], 1).err().as_deref(), Some("no game: CODE_BAD_DECK"));
        assert_eq!(engine.join().unwrap(), [["table 0", "table 2"]]);
    }

    #[test]
    fn a_lost_connection_leaves_no_game_behind() {
        // At the last that is said before they play.
        let (at, engine) = engine(2, once(|r| matches!(r, What::Follow(x) if x.game == "table 1" && x.key.is_empty()), Odd::HangUp));
        let r = play(&at, &[two(), two()], 1, soon()).unwrap();
        assert!(r.errors.get("the server closed the connection") == Some(&1) && !r.errors.keys().any(|e| e.contains("could be stopped")), "{:?}", r.errors);
        assert_eq!(engine.join().unwrap(), [vec![], vec!["table 0", "table 1"]]);
    }

    #[test]
    fn a_game_that_nobody_said_has_begun_is_stopped_too() {
        // The connection is lost before that is said, or a router does not know.
        for (odd, by) in [(Odd::HangUp, [vec![], vec!["table 0", "table 1"]]), (Odd::Refuse(Code::CODE_AWAY), [vec!["table 0", "table 1"], vec![]])] {
            let away = matches!(odd, Odd::Refuse(_));
            let (at, engine) = engine(if away { 1 } else { 2 }, once(|r| starts(r, "table 1"), odd));
            let why = Crowd::sit(&at, "", &[two(), two()], 1).err();
            assert_eq!(why.as_deref() == Some("no game: CODE_AWAY"), away, "{why:?}");
            assert_eq!(engine.join().unwrap(), by[..if away { 1 } else { 2 }]);
        }
    }

    #[test]
    fn a_game_is_stopped_once_its_engine_is_back() {
        let mut away = once(|r| matches!(r, What::Stop(x) if x.game == "table 1"), Odd::Refuse(Code::CODE_AWAY));
        // And one that is not there any more needs no stopping.
        let (at, engine) = engine(1, move |r| if matches!(r, What::Stop(x) if x.game == "table 0") { Some(Odd::Refuse(Code::CODE_NO_GAME)) } else { away(r) });
        let r = play(&at, &[two(), two()], 1, soon()).unwrap();
        assert!(!r.errors.keys().any(|e| e.contains("could be stopped")), "{:?}", r.errors);
        assert_eq!(engine.join().unwrap(), [["table 1"]]);
    }

    #[test]
    fn whatever_is_not_answered_the_others_are_stopped() {
        let (at, engine) = engine(2, once(|r| starts(r, "table 1"), Odd::SayNothing));
        let mut c = Crowd::sit(&at, "", &[two()], 1).unwrap();
        // As when time is up before the answer is there.
        c.starting = [(1, proto::Start { token: own("start"), ..table(&two(), "table 1", false) })].into();
        assert_eq!(c.leave(), Ok(()));
        drop(c);
        assert_eq!(engine.join().unwrap(), [["table 0"], ["table 1"]]);
    }

    #[test]
    fn whoever_gets_no_reply_hears_what_to() {
        let (at, engine) = engine(1, |r| matches!(r, What::Follow(_)).then_some(Odd::SayNothing));
        let mut w = Caller::with(&at, "").unwrap();
        let r = w.reply(proto::Follow { r#as: 1, game: "table 0".into(), ..Default::default() }, Duration::from_millis(100));
        assert_eq!(r.unwrap_err(), "no reply to Follow within 100ms");
        drop(w);
        engine.join().unwrap();
    }

    #[test]
    fn a_game_is_stopped_once_there_is_a_server_again() {
        let (at, first) = engine(1, |r| matches!(r, What::Stop(_)).then_some(Odd::HangUp));
        let mut c = Crowd::sit(&at, "", &[two(), two()], 1).unwrap();
        let next = std::thread::spawn(move || {
            assert_eq!(first.join().unwrap(), [[""; 0]]);
            // Nobody listens for a while.
            std::thread::sleep(Duration::from_millis(500));
            engine_at(&at, 1, |_| None).1.join().unwrap()
        });
        assert_eq!(c.leave(), Ok(()));
        drop(c);
        assert_eq!(next.join().unwrap(), [["table 0", "table 1"]]);
    }

    #[test]
    fn a_game_that_is_lost_or_stopped_is_an_error() {
        use crate::{live, router, server};
        // An engine says more than `BROKEN` in two of them.
        const ENDS: [&str; 9] = [live::BROKEN, "Game stopped by an error: no such card", "Game stopped by an error in the rules engine", server::STOPPED, server::ABANDONED, server::LOST, router::LOST, router::ENDED, door::GONE];
        let (at, engine) = engine(1, |r| match r {
            What::Follow(x) => Some(ENDS.get(x.game["table ".len()..].parse::<usize>().unwrap()).map_or(Odd::Refuse(Code::CODE_NO_GAME), |e| Odd::End(e))),
            _ => None,
        });
        let r = play(&at, &vec![two(); ENDS.len() + 1], 1, soon()).unwrap();
        assert_eq!((r.finished, r.errors), (0, ENDS.into_iter().chain(["CODE_NO_GAME"]).map(|e| (e.to_string(), 1)).collect()));
        // The last is not there to be stopped.
        assert_eq!(engine.join().unwrap(), [(0..ENDS.len()).map(|t| format!("table {t}")).collect::<Vec<_>>()]);
    }

    #[test]
    fn whoever_still_waits_when_it_ends_has_waited_that_long() {
        // Nobody waits in a game that has ended with the answer.
        for ends in [false, true] {
            let (at, engine) = engine(1, move |r| match r {
                What::Follow(x) if x.game == "table 1" && x.r#as % 2 == 0 => Some(Odd::Ask(Kind::KIND_PRIORITY)),
                What::Answer(_) if ends => Some(Odd::End("two has won")),
                What::Answer(_) => Some(Odd::SayNothing),
                _ => None,
            });
            let r = play(&at, &[two(), two(), two()], 1, Instant::now() + Duration::from_millis(400)).unwrap();
            assert_eq!((r.finished, r.waits.0.len()), if ends { (2, 0) } else { (1, 1) }, "{r:?}");
            assert!(r.waits.0.iter().all(|w| *w > Duration::from_millis(100)), "{r:?}");
            engine.join().unwrap();
        }
    }

    #[test]
    fn whoever_plays_is_hung_up_on_only_where_that_may_be() {
        // What comes in place of a packet is an error there as well.
        for (noise, may, wrong) in [(false, true, 0), (false, false, 1), (true, true, 1), (true, false, 1)] {
            let mut first = Some(if noise { Odd::Noise } else { Odd::HangUp });
            let (at, engine) = engine(2, move |r| match r {
                What::Follow(_) => Some(Odd::Ask(Kind::KIND_PRIORITY)),
                What::Answer(_) => first.take().or(Some(Odd::End("two has won"))),
                _ => None,
            });
            let mut c = Crowd::sit(&at, "", &[two()], 1).unwrap();
            c.may_be_cut = may;
            c.play_on(Duration::from_secs(20)).unwrap();
            // Either way they go on by another connection.
            assert!(c.is_over() && c.report.redialled == 1, "{:?}", c.report);
            // How a connection ends is told in more than one way.
            let errors = &c.report.errors;
            assert!(errors.values().sum::<u32>() == wrong && errors.keys().all(|e| e.starts_with("not a packet") == noise), "{may} {errors:?}");
            drop(c);
            engine.join().unwrap();
        }
    }

    #[test]
    fn whoever_answers_and_goes_waits_for_the_reply_and_no_longer() {
        // More than it takes to be sure that nothing else comes.
        let (at, engine) = engine(1, |r| match r {
            What::Follow(_) => Some(Odd::Ask(Kind::KIND_PRIORITY)),
            What::Answer(_) => Some(Odd::Late(Duration::from_millis(1500))),
            _ => None,
        });
        let mut c = Crowd::sit(&at, "", &[two()], 1).unwrap();
        c.settle().unwrap();
        c.answer_and_go(1).unwrap();
        let start = Instant::now();
        c.settle().unwrap();
        assert!(c.report.answers == 1 && start.elapsed() < Duration::from_secs(60), "{} after {:?}", c.report.answers, start.elapsed());
        drop(c);
        engine.join().unwrap();
    }

    #[test]
    fn a_game_where_nobody_is_asked_anything_is_not_at_rest() {
        // The first ends at once. It is the same for whoever has just dialed again.
        let (at, engine) = engine(2, |_| None);
        let mut c = Crowd::sit(&at, "", &[two(), two()], 1).unwrap();
        for again in [false, true] {
            if again {
                c.again().unwrap();
            }
            // Until every reply is there.
            while c.tables[0].over.is_none() || !c.asked.is_empty() {
                c.play(Duration::from_millis(20), false).unwrap();
            }
            let hangs = c.settle_by(Instant::now()).unwrap_err();
            assert!(hangs.contains("no reply to 0 requests") && hangs.contains("these games: [1]"), "{hangs}");
        }
        drop(c);
        engine.join().unwrap();
    }

    #[test]
    fn nobody_waits_for_the_next_question_while_the_last_one_stands() {
        for kind in [Kind::KIND_WORD, Kind::KIND_PRIORITY] {
            let (at, engine) = engine(1, move |r| match r {
                What::Follow(_) => Some(Odd::Ask(kind)),
                What::Answer(_) => Some(Odd::Refuse(Code::CODE_BAD_ANSWER)),
                _ => None,
            });
            let mut c = Crowd::sit(&at, "", &[two()], 1).unwrap();
            c.play(Duration::from_millis(200), true).unwrap();
            let start = Instant::now();
            c.settle().unwrap();
            assert!(start.elapsed() < Duration::from_secs(60) && c.report.answers == 0 && !c.last.is_empty(), "{kind:?} {:?} {:?}", start.elapsed(), c.report);
            drop(c);
            engine.join().unwrap();
        }
    }

    #[test]
    fn a_word_that_is_offered_is_said_next_and_any_other_refusal_is_an_error() {
        // And so is it if that word is refused as well.
        for (kind, taken) in [(Kind::KIND_WORD, true), (Kind::KIND_WORD, false), (Kind::KIND_PRIORITY, false)] {
            let (at, engine) = engine(1, move |r| match r {
                What::Follow(_) => Some(Odd::Ask(kind)),
                What::Answer(x) if taken && x.picks.first().is_some_and(|p| p.text == "Karn") => Some(Odd::End("one has won")),
                What::Answer(_) => Some(Odd::Offer("Karn")),
                _ => None,
            });
            let mut c = Crowd::sit(&at, "", &[two()], 1).unwrap();
            let start = Instant::now();
            while c.tables[0].over.is_none() && c.report.errors.is_empty() && start.elapsed() < Duration::from_secs(60) {
                c.play(Duration::from_millis(50), true).unwrap();
            }
            assert!(c.tables[0].over.is_some() == taken && c.report.errors.is_empty() == taken, "{kind:?} {:?}", c.report);
            // Only a question for a word is answered again.
            assert_eq!(c.bots.values().any(|b| b.same > 0), kind == Kind::KIND_WORD);
            drop(c);
            engine.join().unwrap();
        }
    }

    #[test]
    fn only_a_question_that_was_answered_before_may_be_answered_too_late() {
        let (at, engine) = engine(3, |r| match r {
            What::Follow(_) => Some(Odd::Ask(Kind::KIND_PRIORITY)),
            What::Answer(_) => Some(Odd::Refuse(Code::CODE_TOO_LATE)),
            _ => None,
        });
        let mut c = Crowd::sit(&at, "", &[two()], 1).unwrap();
        // They dial again, and are asked for the first time. Then they do that once more, and are asked the same.
        let all = c.tables[0].keys.len();
        for times in 0..2 {
            c.again().unwrap();
            while c.bots.len() < all || c.bots.values().any(|b| b.same < times) || !c.said.is_empty() {
                c.play(Duration::from_millis(20), true).unwrap();
            }
            assert_eq!(c.report.errors.values().sum::<u32>(), all as u32, "{times} {:?}", c.report);
        }
        drop(c);
        engine.join().unwrap();
    }

    #[test]
    fn a_question_that_stands_after_a_refusal_was_not_answered() {
        let (at, engine) = engine(1, |r| match r {
            What::Follow(_) => Some(Odd::Ask(Kind::KIND_WORD)),
            What::Answer(x) if x.picks.first().is_some_and(|p| p.text == "Karn") => Some(Odd::Refuse(Code::CODE_TOO_LATE)),
            What::Answer(_) => Some(Odd::Offer("Karn")),
            _ => None,
        });
        let mut c = Crowd::sit(&at, "", &[two()], 1).unwrap();
        let start = Instant::now();
        while c.report.errors.is_empty() && start.elapsed() < Duration::from_secs(20) {
            c.play(Duration::from_millis(20), true).unwrap();
        }
        assert!(c.report.errors.keys().any(|e| e.contains("CODE_TOO_LATE")), "{:?}", c.report);
        // Of two answers to the same, the refusal of the first says nothing of the second.
        let n = Crowd::number(0, 0);
        let mut twice = [0; 2].map(|_| {
            let ask = c.views[&n].ask.clone().unwrap();
            c.say(n, ask, vec![], 0, 0, 0).unwrap();
            c.last[&n].id
        }).into_iter();
        for stands in [false, true] {
            let error = proto::Error { code: Code::CODE_BAD_ANSWER.into(), ..Default::default() };
            c.reply(proto::Reply { id: twice.next().unwrap(), error: error.into(), ..Default::default() }).unwrap();
            assert_eq!(c.last[&n].stands, stands);
        }
        drop(c);
        engine.join().unwrap();
    }

    #[test]
    fn a_question_of_the_same_number_in_another_stream_is_a_new_one() {
        let (at, engine) = engine(1, |r| matches!(r, What::Answer(_)).then_some(Odd::SayNothing));
        let mut c = Crowd::sit(&at, "", &[two()], 1).unwrap();
        let ask = Ask { q: 5, kind: Kind::KIND_PRIORITY.into(), may_pass: true, ..Default::default() };
        let me = Crowd::number(0, 0);
        let news = |stream, n, whole, ask: Option<&Ask>| Update {
            game: me, stream, n, state: proto::State { whole, ..Default::default() }.into(), ask: ask.cloned().map_or(Default::default(), Into::into), ..Default::default()
        };
        c.update(news(1, 1, true, Some(&ask))).unwrap();
        c.say(me, ask.clone(), vec![], 0, 0, 0).unwrap();
        c.update(news(1, 2, false, Some(&ask))).unwrap();
        assert!(!c.open.contains(&me), "it is only shown again");
        c.update(news(2, 1, true, None)).unwrap();
        c.update(news(2, 2, false, Some(&ask))).unwrap();
        assert!(c.open.contains(&me), "{:?}", c.report);
        c.say(me, ask, vec![], 0, 0, 0).unwrap();
        assert!(!c.last[&me].again);
        drop(c);
        engine.join().unwrap();
    }

    #[test]
    fn a_game_that_is_over_is_stopped_too() {
        let (at, engine) = engine(1, |_| None);
        let r = play(&at, &[two(), two()], 1, soon()).unwrap();
        assert_eq!((r.finished, engine.join().unwrap()), (1, vec![vec!["table 0".to_string(), "table 1".into()]]));
    }
}
