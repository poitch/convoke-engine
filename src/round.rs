//! Going round a loop. As at a tournament, a player goes round once by hand and then says how often. The
//! round is found in their last answers. It is then played out with nobody being asked, until a question
//! comes that none of those answers fits, or until somebody does something about it.
use crate::auto::Cards;
use crate::proto::{ask::Kind, choice::Act, Ask, Pick, Until, Zone};
use crate::see::Moment;
use std::time::{Duration, Instant};

/// How often a round may be repeated.
pub const MOST: u32 = 1000;
/// And how long that may take. What is left of it then is for the player to say again.
const LONG: Duration = Duration::from_secs(60);
/// How many of their last answers are kept for each player.
const KEPT: usize = 200;

/// One choice of a question, or what was picked of it, in words that fit the next one like it.
#[derive(Clone, Debug, Default)]
struct Mark {
    id: u32,
    object: u32,
    /// What it is called and what it says.
    words: String,
    tapped: bool,
    to: Vec<(u32, String)>,
    most: i32,
    number: i32,
    text: String,
}
impl Mark {
    fn same(&self, m: &Mark) -> bool {
        let to = |m: &Mark| m.to.iter().map(|t| t.1.clone()).collect::<Vec<_>>();
        (&self.words, self.number, &self.text) == (&m.words, m.number, &m.text) && to(self) == to(m)
    }
}

/// One answer of a player.
#[derive(Clone, Debug)]
pub struct Step {
    asked: String,
    /// For priority: what of the others was on the stack, or nothing at all. It matters to a pass.
    over: String,
    picks: Vec<Mark>,
    pub until: Until,
}
impl Step {
    fn same(&self, s: &Step) -> bool {
        self.asked == s.asked && self.picks.len() == s.picks.len() && (!self.picks.is_empty() || self.over == s.over) && self.picks.iter().zip(&s.picks).all(|(a, b)| a.same(b))
    }
}

/// A question as somebody was really asked it.
#[derive(Clone, Debug)]
pub struct Looked {
    pub q: u32,
    pub seat: usize,
    turn: u32,
    kind: Kind,
    asked: String,
    over: String,
    may_pass: bool,
    choices: Vec<Mark>,
    /// The cards in hand, permanents and mana that each player had then.
    wealth: Vec<[u32; 3]>,
}
impl Looked {
    /// `me` is the player it is for.
    pub fn new(q: u32, seat: usize, me: u32, ask: &Ask, m: &Moment, cards: Cards) -> Looked {
        let name = |id: u32| {
            let of = |id: u32| m.object(id).and_then(|s| cards(s.object.card?)).map(|c| c.name);
            if m.players.iter().any(|p| p.id == id) {
                return format!("player {id}");
            }
            of(id).or_else(|| of(m.object(id)?.object.source?)).unwrap_or_default()
        };
        let choices = ask.choices.iter().map(|c| Mark {
            id: c.id,
            object: c.object,
            words: format!("{:?} {} {}", c.act.as_known().unwrap_or_default(), if c.object == 0 { String::new() } else { name(c.object) }, c.text),
            tapped: m.object(c.object).is_some_and(|s| s.object.tapped == Some(true)),
            to: c.to.iter().map(|t| (*t, name(*t))).collect(),
            most: c.max.max(1),
            ..Default::default()
        });
        let kind = ask.kind.as_known().unwrap_or_default();
        let choices = choices.collect();
        let stack: Vec<_> = m.objects.iter().map(|s| &s.object).filter(|o| o.zone == Some(Zone::ZONE_STACK.into())).collect();
        let mut theirs: Vec<String> = stack.iter().filter(|o| o.controller != Some(me)).map(|o| name(o.id)).collect();
        theirs.sort();
        theirs.dedup();
        Looked {
            q, seat, kind, choices,
            turn: m.turn.number,
            may_pass: ask.may_pass,
            asked: match kind {
                Kind::KIND_PRIORITY => "priority".into(),
                // What is left to pay is another matter each time.
                Kind::KIND_PAY => format!("pay {}", uncosted(&ask.text)),
                _ => format!("{kind:?} {}", ask.text),
            },
            over: match kind {
                Kind::KIND_PRIORITY if stack.is_empty() => "nothing".into(),
                Kind::KIND_PRIORITY => theirs.iter().map(|t| format!("<{t}>")).collect(),
                _ => String::new(),
            },
            wealth: wealth(m),
        }
    }
    pub fn is_priority(&self) -> bool {
        self.kind == Kind::KIND_PRIORITY
    }
    /// The answer that was given to it.
    pub fn step(&self, picks: &[Pick], until: Until) -> Step {
        let picks = picks.iter().map(|p| {
            let c = self.choices.iter().find(|c| c.id == p.choice).cloned().unwrap_or_default();
            let to = c.to.iter().filter(|t| t.0 == p.to).cloned().collect();
            Mark { to, number: p.number, text: p.text.clone(), ..c }
        });
        Step { asked: self.asked.clone(), over: self.over.clone(), picks: picks.collect(), until }
    }
    /// That answer as an answer to this one, if it is one.
    fn fit(&self, s: &Step) -> Option<Vec<Pick>> {
        if s.asked != self.asked {
            return None;
        }
        if s.picks.is_empty() {
            return (self.may_pass && s.over == self.over).then(Vec::new);
        }
        let mut left: Vec<i32> = self.choices.iter().map(|c| c.most).collect();
        let mut out = vec![];
        for p in &s.picks {
            let mut pick = Pick { number: p.number, text: p.text.clone(), ..Default::default() };
            if p.id != 0 {
                let find = |is: &dyn Fn(&Mark) -> bool| self.choices.iter().zip(&left).position(|(c, left)| *left > 0 && c.words == p.words && is(c));
                // The same thing if it is still there, or another of its kind.
                let at = find(&|c| c.object == p.object).or_else(|| find(&|c| c.tapped == p.tapped)).or_else(|| find(&|_| true));
                let Some(at) = at else {
                    // It may take less to pay with what is there now.
                    if self.kind == Kind::KIND_PAY {
                        continue;
                    }
                    return None;
                };
                left[at] -= 1;
                let c = &self.choices[at];
                pick.choice = c.id;
                if let Some(to) = p.to.first() {
                    pick.to = c.to.iter().find(|t| t.0 == to.0).or_else(|| c.to.iter().find(|t| t.1 == to.1))?.0;
                }
            }
            out.push(pick);
        }
        (!out.is_empty()).then_some(out)
    }
}

fn uncosted(t: &str) -> String {
    let mut depth = 0;
    t.chars().filter(|c| {
        depth += (*c == '{') as i32;
        let out = depth == 0;
        depth -= (*c == '}') as i32;
        out
    }).collect()
}
fn wealth(m: &Moment) -> Vec<[u32; 3]> {
    let there = |p: u32| m.objects.iter().filter(|s| s.object.zone == Some(Zone::ZONE_BATTLEFIELD.into()) && s.object.controller == Some(p)).count() as u32;
    let mana = |p: &crate::proto::Player| [p.mana.white, p.mana.blue, p.mana.black, p.mana.red, p.mana.green, p.mana.colorless].iter().sum();
    m.players.iter().map(|p| [p.hand.unwrap_or(0), there(p.id), mana(p)]).collect()
}

/// What one player has answered this turn.
#[derive(Clone, Debug, Default)]
pub struct Trail {
    turn: u32,
    steps: Vec<Step>,
}
impl Trail {
    pub fn add(&mut self, l: &Looked, picks: &[Pick], until: Until) {
        if self.turn != l.turn {
            *self = Trail { turn: l.turn, steps: vec![] };
        }
        let act = picks.first().and_then(|p| l.choices.iter().find(|c| c.id == p.choice));
        if act.is_some_and(|c| c.words.starts_with(&format!("{:?}", Act::ACT_TAKE_BACK))) {
            self.steps.pop();
            return;
        }
        if self.steps.len() >= KEPT {
            self.steps.remove(0);
        }
        self.steps.push(l.step(picks, until));
    }
    /// Where the round began that comes to its end with giving this answer again.
    fn from(&self, l: &Looked, s: &Step) -> Option<usize> {
        if self.turn != l.turn || s.picks.len() != 1 || s.picks[0].id == 0 {
            return None;
        }
        self.steps.iter().rposition(|x| x.same(s))
    }
    /// How many answers make a round for each choice, 0 where there is none.
    pub fn rounds(&self, l: &Looked) -> Vec<u32> {
        let one = matches!(l.kind, Kind::KIND_PRIORITY | Kind::KIND_CHOOSE) && self.steps.iter().any(|s| s.asked == l.asked);
        l.choices.iter().map(|c| {
            let pick = Pick { choice: c.id, ..Default::default() };
            let begins = one && !["ACT_MANA", "ACT_PLAY_LAND", "ACT_YES", "ACT_NO", "ACT_TAKE_BACK"].iter().any(|a| c.words.starts_with(a));
            let from = if begins { self.from(l, &l.step(&[pick], Until::default())) } else { None };
            from.map_or(0, |at| (self.steps.len() - at) as u32)
        }).collect()
    }
}

/// A loop that somebody goes round.
#[derive(Clone, Debug)]
pub struct Round {
    pub seat: usize,
    turn: u32,
    steps: Vec<Step>,
    /// Which of them have been given this time.
    used: Vec<usize>,
    /// Which time round this is, from 1, and how many there are to be.
    pub now: u32,
    pub times: u32,
    since: Instant,
    /// Up to which time round each of the others lets it go.
    lets: Vec<u32>,
    /// Who has been asked again since it gave them something, and who will be.
    sure: Vec<bool>,
    gained: Vec<bool>,
    wealth: Vec<[u32; 3]>,
}
impl Round {
    /// The one that begins with giving this answer to that question so often, or why there is none.
    pub fn begin(trail: &Trail, l: &Looked, picks: &[Pick], until: Until, times: u32) -> Result<Round, String> {
        if times > MOST {
            return Err(format!("{MOST} times at most"));
        }
        let from = trail.from(l, &l.step(picks, until)).ok_or("there is nothing to repeat: go round it once first, and then say it with the answer that begins it")?;
        let n = l.wealth.len();
        Ok(Round { seat: l.seat, turn: l.turn, steps: trail.steps[from..].to_vec(), used: vec![0], now: 1, times, since: Instant::now(), lets: vec![0; n], sure: vec![false; n], gained: vec![false; n], wealth: l.wealth.clone() })
    }
    /// Whether it is still the turn it began in.
    pub fn is_on(&self, turn: u32) -> bool {
        self.turn == turn
    }
    pub fn is_late(&self) -> bool {
        self.since.elapsed() > LONG
    }
    /// How many times are still to come, with this one.
    pub fn left(&self) -> u32 {
        self.times - self.now + 1
    }
    /// The answer of whoever goes round, and until when they pass with it. None if that is all, or none fits.
    pub fn says(&mut self, l: &Looked) -> Option<(Vec<Pick>, Until)> {
        if l.turn != self.turn {
            return None;
        }
        let again = self.used.len() == self.steps.len();
        if again && self.now == self.times {
            return None;
        }
        // In whichever order: a trigger goes on the stack before or after a player had priority.
        let mut next = (0..self.steps.len()).filter(|i| again || !self.used.contains(i));
        let (at, picks) = next.find_map(|i| Some((i, l.fit(&self.steps[i])?)))?;
        if again {
            self.used.clear();
            self.now += 1;
            // Whoever got something out of it may think again.
            for (i, (was, is)) in self.wealth.iter().zip(&l.wealth).enumerate() {
                if i != self.seat && was.iter().zip(is).any(|(a, b)| a < b) && !self.sure[i] {
                    self.gained[i] = true;
                    self.lets[i] = 0;
                }
            }
            self.wealth = l.wealth.clone();
        }
        self.used.push(at);
        Some((picks, self.steps[at].until))
    }
    /// This player lets it go by so often, this time included.
    pub fn let_go(&mut self, seat: usize, times: u32) {
        self.lets[seat] = self.now.saturating_add(times - 1);
        self.sure[seat] |= self.gained[seat];
    }
    pub fn lets(&self, seat: usize) -> bool {
        seat != self.seat && self.lets.get(seat).is_some_and(|n| *n >= self.now)
    }
    pub fn attend(&mut self, seat: usize) {
        (self.lets[seat], self.sure[seat]) = (0, false);
    }
    /// Whether it has come to where it was to end.
    pub fn is_done(&self) -> bool {
        self.now == self.times && self.used.len() == self.steps.len()
    }
    /// Leaves in the trail what was answered, so that it can be said again.
    pub fn leave(&self, trail: &mut Trail) {
        // The first answer of the second time round was given by hand.
        trail.steps.pop();
        if self.used.len() < self.steps.len() {
            trail.steps.extend(self.used.iter().map(|i| self.steps[*i].clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::{Card, Choice, Object, Player, Turn};

    const TREASURE: u32 = 1;
    const WALL: u32 = 2;
    fn cards(n: u32) -> Option<Card> {
        Some(Card { id: n, name: ["", "Treasure", "Wall of Blood"][n as usize].into(), ..Default::default() })
    }
    fn table(turn: u32, things: &[(u32, u32)], hand: u32) -> Moment {
        let thing = |(id, card): &(u32, u32)| Object { id: *id, card: Some(*card), controller: Some(101), zone: Some(Zone::ZONE_BATTLEFIELD.into()), ..Default::default() };
        let mut m = Moment::of(Turn { number: turn, ..Default::default() }, things.iter().map(thing).collect());
        m.players = [(101, 7), (102, hand)].map(|(id, hand)| Player { id, hand: Some(hand), ..Default::default() }).to_vec();
        m
    }
    fn priority(m: &Moment, acts: &[(u32, &str)]) -> Looked {
        let choices = acts.iter().zip(1..).map(|((object, text), id)| Choice { id, act: Act::ACT_ACTIVATE.into(), object: *object, text: text.to_string(), ..Default::default() }).collect();
        Looked::new(1, 0, 101, &Ask { kind: Kind::KIND_PRIORITY.into(), may_pass: true, choices, ..Default::default() }, m, &cards)
    }
    fn target(m: &Moment, ids: &[u32]) -> Looked {
        let choices = ids.iter().zip(1..).map(|(object, id)| Choice { id, object: *object, ..Default::default() }).collect();
        Looked::new(1, 0, 101, &Ask { kind: Kind::KIND_CHOOSE.into(), text: "Sacrifice".into(), min: 1, max: 1, choices, ..Default::default() }, m, &cards)
    }
    fn pick(choice: u32) -> Vec<Pick> {
        vec![Pick { choice, ..Default::default() }]
    }
    fn chosen(x: Option<(Vec<Pick>, Until)>) -> Option<Vec<u32>> {
        x.map(|x| x.0.iter().map(|p| p.choice).collect())
    }

    /// Activating the Wall costs a Treasure, and makes another one.
    fn trail(from: u32) -> Trail {
        let mut t = Trail::default();
        let m = table(3, &[(5, WALL), (from, TREASURE)], 7);
        t.add(&priority(&m, &[(5, "Grow")]), &pick(1), Until::UNTIL_RESOLVED);
        t.add(&target(&m, &[5, from]), &pick(2), Until::default());
        t
    }

    #[test]
    fn a_round_is_found_and_repeated() {
        let t = trail(10);
        let m = table(3, &[(11, TREASURE), (5, WALL)], 7);
        let l = priority(&m, &[(11, "Make mana"), (5, "Grow")]);
        assert_eq!(t.rounds(&l), [0, 2]);
        assert!(Round::begin(&t, &l, &pick(1), Until::default(), 3).is_err() && Round::begin(&t, &l, &pick(2), Until::default(), MOST + 1).is_err());
        let mut r = Round::begin(&t, &l, &pick(2), Until::default(), 3).unwrap();
        assert_eq!((r.now, r.left()), (1, 3));
        // Another Treasure is as good.
        assert_eq!(chosen(r.says(&target(&m, &[11, 5]))), Some(vec![1]));
        assert_eq!(r.says(&l).map(|x| (x.0[0].choice, x.1)), Some((2, Until::UNTIL_RESOLVED)));
        assert_eq!((r.now, r.left(), r.is_done()), (2, 2, false));
        assert_eq!(chosen(r.says(&target(&m, &[5, 11]))), Some(vec![2]));
        assert_eq!(chosen(r.says(&l)), Some(vec![2]));
        assert_eq!(chosen(r.says(&target(&m, &[5, 11]))), Some(vec![2]));
        assert!(r.is_done() && r.says(&l).is_none());
        let mut t = t;
        t.add(&l, &pick(2), Until::default());
        r.leave(&mut t);
        assert_eq!(t.rounds(&l), [0, 2]);
    }

    #[test]
    fn it_ends_where_nothing_fits() {
        let t = trail(10);
        let m = table(3, &[(5, WALL)], 7);
        let l = priority(&m, &[(5, "Grow")]);
        let new = || Round::begin(&t, &l, &pick(1), Until::default(), 3).unwrap();
        assert!(new().says(&target(&m, &[5])).is_none());
        // Nor in another turn.
        assert!(new().says(&target(&table(4, &[(5, WALL), (10, TREASURE)], 7), &[5, 10])).is_none());
        assert_eq!(t.rounds(&priority(&table(4, &[(5, WALL)], 7), &[(5, "Grow")])), [0]);
    }

    #[test]
    fn a_pass_goes_by_what_is_on_the_stack() {
        let mut t = Trail::default();
        let m = table(3, &[(5, WALL)], 7);
        let on = |by: u32| Moment::of(Turn { number: 3, ..Default::default() }, vec![Object { id: 9, card: Some(TREASURE), controller: Some(by), zone: Some(Zone::ZONE_STACK.into()), ..Default::default() }]);
        let l = priority(&m, &[(5, "Grow")]);
        t.add(&l, &pick(1), Until::default());
        t.add(&priority(&on(101), &[]), &[], Until::default());
        let new = || Round::begin(&t, &l, &pick(1), Until::default(), 2).unwrap();
        assert_eq!(chosen(new().says(&priority(&on(101), &[]))), Some(vec![]));
        // Not over what somebody else put there, and not to end the phase.
        assert_eq!(chosen(new().says(&priority(&on(102), &[]))), None);
        assert_eq!(chosen(new().says(&l)), None);
    }

    #[test]
    fn the_others_let_it_go() {
        let t = trail(10);
        let at = |hand| table(3, &[(5, WALL), (10, TREASURE)], hand);
        let l = |hand| priority(&at(hand), &[(5, "Grow")]);
        let mut r = Round::begin(&t, &l(7), &pick(1), Until::default(), 9).unwrap();
        let round = |r: &mut Round, hand| {
            assert!(r.says(&target(&at(hand), &[10])).is_some() && r.says(&l(hand)).is_some());
            r.lets(1)
        };
        assert!(!r.lets(1) && !r.lets(0));
        r.let_go(1, 2);
        assert!(r.lets(1) && round(&mut r, 7) && !round(&mut r, 7));
        r.let_go(1, 9);
        // They draw a card, and then let all the rest of it go.
        assert!(round(&mut r, 7) && !round(&mut r, 8));
        r.let_go(1, 9);
        assert!(round(&mut r, 9) && round(&mut r, 10));
        r.attend(1);
        assert!(!r.lets(1));
    }

    #[test]
    fn what_is_taken_back_was_never_said() {
        let mut t = trail(10);
        let m = table(3, &[(5, WALL)], 7);
        let choices = vec![Choice { id: 1, act: Act::ACT_TAKE_BACK.into(), text: "Take back".into(), ..Default::default() }];
        let l = Looked::new(1, 0, 101, &Ask { kind: Kind::KIND_PRIORITY.into(), may_pass: true, choices, ..Default::default() }, &m, &cards);
        t.add(&l, &pick(1), Until::default());
        assert_eq!(t.steps.len(), 1);
        assert_eq!(uncosted("Pay {2}{R} for it"), "Pay  for it");
    }
}
