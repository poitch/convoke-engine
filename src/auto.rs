//! What is answered without anybody being asked: whatever a player has said to pass until some later
//! moment, and questions that have only one answer. What comes of it is written into the diary like
//! any other move, so a game that is made again needs to know nothing of this.
use crate::proto::{ask::Kind, choice::Act, Always, Ask, Card, Choice, Object, Pick, Step, Stops, Until, Zone};
use crate::see::Moment;
use crate::vm::host;
use crate::vm::run::{Vm, R};
use crate::vm::value::V;
use rustc_hash::FxHashSet;

/// A step's bit, by XMage's index for it, which is one less than ours.
fn bit(s: Step) -> u16 {
    1 << (s as i32 - 1).max(0)
}
/// The steps nobody gets priority in without something having happened there.
const ODD: u16 = 1 | 1 << 12;
/// In which steps XMage stops if it is not told otherwise: the main phases and the fight itself.
const USUAL: u16 = ODD | 1 << 3 | 0b1111 << 5 | 1 << 10;

/// The stops as bits, or the usual ones if none are given.
pub fn steps(s: Option<&Stops>) -> u16 {
    s.map_or(USUAL, |s| s.steps.iter().filter_map(|s| s.as_known()).filter(|s| *s != Step::STEP_UNSPECIFIED).fold(ODD, |all, s| all | bit(s)))
}

/// How much one seat wants to be asked. This part is in the diary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Manner {
    /// Where to stop in their own turns, and in those of others.
    pub mine: u16,
    pub theirs: u16,
    /// Ask although there is only one answer.
    pub all: bool,
    /// The game stops at end steps as well, for somebody who wanted to pass until one. Where that is not
    /// so any more, and it is no stop of theirs, they are passed for.
    pub ends: bool,
}
impl Default for Manner {
    fn default() -> Manner {
        Manner { mine: USUAL, theirs: USUAL, all: false, ends: false }
    }
}
impl Manner {
    /// The stops as the game has to know them.
    pub fn told(&self) -> String {
        let more = if self.ends { bit(Step::STEP_END) } else { 0 };
        format!("{},{}", self.mine | more, self.theirs | more)
    }
    /// Whether they are asked here only because the game stops at every end step.
    pub fn is_no_stop(&self, own: bool, at: &Spot) -> bool {
        let stops = if own { self.mine } else { self.theirs };
        self.ends && at.stack.is_empty() && at.step == Step::STEP_END as i32 - 1 && stops & bit(Step::STEP_END) == 0
    }
    pub fn write(&self) -> serde_json::Value {
        serde_json::json!([self.mine, self.theirs, self.all, self.ends])
    }
    pub fn read(v: &serde_json::Value) -> Option<Manner> {
        let n = |i: usize| v[i].as_u64().map(|n| n as u16);
        Some(Manner { mine: n(0)?, theirs: n(1)?, all: v[2].as_bool()?, ends: v[3].as_bool()? })
    }
}

/// Where the game is when somebody gets priority.
#[derive(Clone, Debug, Default)]
pub struct Spot {
    pub turn: u32,
    pub active: u32,
    /// By XMage's index.
    pub step: i32,
    /// Something attacks them.
    pub attacked: bool,
    /// From the top: what it is, whose, and whether it aims at them.
    pub stack: Vec<(u32, u32, bool)>,
}
impl Spot {
    pub fn read(vm: &mut Vm, game: &V, player: u32) -> R<Spot> {
        let all = host::call_static(vm, "convoke.Look", "spot", &[V::Id(player), game.clone()])?;
        let all = crate::vm::jdk::items(vm, &all)?;
        let id = |v: &V| if let V::Id(n) = v { *n } else { 0 };
        let mut out = Spot { turn: vm.int(&all[0])?.max(0) as u32, active: id(&all[1]), step: vm.int(&all[2])?, attacked: all[3].truthy(), stack: vec![] };
        out.stack = all[4..].chunks_exact(3).map(|x| (id(&x[0]), id(&x[1]), x[2].truthy())).collect();
        Ok(out)
    }
}

/// What to do for somebody who passes until something.
#[derive(Debug, PartialEq)]
pub enum Go {
    Pass,
    /// It is for them to say, and after that it goes on.
    Ask,
    /// This is what they wanted to pass until.
    Over,
}

/// Somebody passes until something.
#[derive(Clone, Debug)]
pub struct Skip {
    pub until: Until,
    /// The turn in which they said so.
    turn: u32,
    /// What was on the stack when they were last asked.
    known: FxHashSet<u32>,
    /// They did something as they said it, which has to be on the stack now. If it is not, it was taken
    /// back or was nothing of that kind.
    did: bool,
    /// The turn and the step of a fight they were last asked in.
    fought: (u32, i32),
}
impl Skip {
    pub fn new(until: Until, at: &Spot, did: bool) -> Skip {
        Skip { until, turn: at.turn, known: at.stack.iter().map(|x| x.0).collect(), did, fought: (at.turn, at.step) }
    }
    /// Whether to pass here.
    pub fn go(&mut self, me: u32, at: &Spot) -> Go {
        let did = std::mem::take(&mut self.did);
        if did && !at.stack.iter().any(|x| x.1 == me && !self.known.contains(&x.0)) {
            return Go::Over;
        }
        let over = match self.until {
            Until::UNTIL_RESOLVED => at.stack.is_empty(),
            Until::UNTIL_END_STEP => at.turn != self.turn || at.step >= Step::STEP_END as i32 - 1,
            Until::UNTIL_MY_TURN => at.active == me && at.turn != self.turn,
            Until::UNTIL_UNSPECIFIED => true,
        };
        if over {
            return Go::Over;
        }
        let far = self.until == Until::UNTIL_MY_TURN;
        let new = at.stack.iter().any(|x| x.1 != me && (x.2 || !far) && !self.known.contains(&x.0));
        self.known = at.stack.iter().map(|x| x.0).collect();
        let fight = at.attacked && at.active != me && [Step::STEP_ATTACKERS, Step::STEP_BLOCKERS].map(|s| s as i32 - 1).contains(&at.step);
        if new || far && fight && self.fought != (at.turn, at.step) {
            self.fought = (at.turn, at.step);
            return Go::Ask;
        }
        Go::Pass
    }
    /// Whether this is a turn in which they do not want to attack any more.
    pub fn is_past_fighting(&self, turn: u32) -> bool {
        matches!(self.until, Until::UNTIL_END_STEP | Until::UNTIL_MY_TURN) && self.turn == turn
    }
}

/// An ability to pass for whenever it is on top, and the turn it is for if it is not for all of them.
pub type Again = (String, Option<u32>);
pub fn again(a: Always, top: String, turn: u32) -> Option<Again> {
    let turn = match a {
        Always::ALWAYS_THIS_TURN => Some(turn),
        Always::ALWAYS_THIS_GAME => None,
        Always::ALWAYS_UNSPECIFIED => return None,
    };
    (!top.is_empty()).then_some((top, turn))
}

/// Whether making mana this way changes nothing else worth mentioning: it takes tapping, mana or life,
/// or what makes it is used up.
fn mere(text: &str, name: &str) -> bool {
    let Some((cost, _)) = text.split_once(": ") else { return false };
    cost.split(", ").all(|c| {
        let own = |x: &str| x.starts_with("this ") || x == name || name.split_once(',').is_some_and(|n| n.0 == x);
        c.starts_with('{') && c.ends_with('}') || c.starts_with("Pay ") && c.ends_with(" life") || ["Sacrifice ", "sacrifice "].iter().any(|s| c.strip_prefix(s).is_some_and(own))
    })
}

/// Everything that something else points at.
fn pointed(m: &Moment) -> FxHashSet<u32> {
    let one = |o: &Object| [o.attached_to, o.attacking, o.source].into_iter().flatten().chain(o.blocking.all.iter().chain(&o.targets.all).copied()).collect::<Vec<_>>();
    m.objects.iter().flat_map(|s| one(&s.object)).collect()
}
/// Whether nobody could tell what follows from the one choice from what follows from the other.
fn alike(m: &Moment, card: Cards, choices: &[Choice]) -> bool {
    let Some((first, rest)) = choices.split_first() else { return false };
    let said = |c: &Choice| (c.act, c.text.clone(), c.cost.clone(), c.to.clone(), c.max);
    let thing = |id: u32| {
        let s = m.object(id)?;
        let o = &s.object;
        // It matters to a creature only that it came this turn.
        let sick = o.sick.filter(|_| o.power.is_some());
        // What lies face down is not alike, whoever may look at it.
        (s.known == 0 && o.face_down != Some(true)).then(|| (o.card, Object { id: 0, order: None, card: None, sick, ..o.clone() }))
    };
    // Which printing it is makes no difference.
    let reads = |n: Option<u32>| Some(Card { id: 0, set: String::new(), number: String::new(), image: 0, ..card(n?)? });
    if !choices.iter().all(|c| c.pile.is_empty() && !c.chosen) || !rest.iter().all(|c| said(c) == said(first)) {
        return false;
    }
    if rest.is_empty() {
        return true;
    }
    let at = pointed(m);
    let Some(one) = thing(first.object).filter(|_| choices.iter().all(|c| !at.contains(&c.object))) else { return false };
    rest.iter().all(|c| thing(c.object).is_some_and(|x| x.1 == one.1 && (x.0 == one.0 || reads(x.0).is_some_and(|r| Some(r) == reads(one.0)))))
}
/// What a card says, by its number.
pub type Cards<'a> = &'a dyn Fn(u32) -> Option<Card>;

/// The answer to a question that has no other, or that leaves nothing to decide. `me` is whoever is
/// asked, and `shown` whether there is something to see with it.
pub fn only(ask: &Ask, m: &Moment, card: Cards, me: u32, shown: bool) -> Option<Vec<Pick>> {
    let c = &ask.choices;
    let pick = |c: &Choice| Pick { choice: c.id, ..Default::default() };
    let kind = ask.kind.as_known()?;
    match kind {
        Kind::KIND_PRIORITY => {
            let name = |id: u32| m.object(id).and_then(|s| card(s.object.card?)).map_or(String::new(), |c| c.name);
            let idle = c.iter().all(|c| c.act == Act::ACT_MANA && mere(&c.text, &name(c.object)));
            let stack = m.objects.iter().any(|s| s.object.zone == Some(Zone::ZONE_STACK.into()));
            let main = m.turn.active == me && [Step::STEP_MAIN_1, Step::STEP_MAIN_2].iter().any(|s| m.turn.step == *s);
            (idle && (stack || !main)).then(Vec::new)
        }
        Kind::KIND_ATTACK | Kind::KIND_BLOCK => c.is_empty().then(Vec::new),
        Kind::KIND_CHOOSE => {
            let n = ask.min.max(0) as usize;
            let sure = !shown && !ask.may_pass && n > 0 && ask.min == ask.max && n <= c.len() && !c.iter().any(|c| c.chosen || c.max > 1);
            (sure && (n == c.len() || alike(m, card, c))).then(|| c[..n].iter().map(pick).collect())
        }
        Kind::KIND_PAY => {
            // One kind of land, or whatever else only taps.
            let taps = c.iter().all(|c| c.act == Act::ACT_MANA && c.object != 0 && c.max <= 1 && c.text.split_once(": ").is_some_and(|t| t.0 == "{T}"));
            (taps && alike(m, card, c)).then(|| c.iter().map(pick).collect())
        }
        Kind::KIND_NUMBER => (ask.min == ask.max).then(|| vec![Pick { number: ask.min, ..Default::default() }]),
        Kind::KIND_SPLIT => {
            let [one] = &c[..] else { return None };
            (!ask.may_pass && ask.min == ask.max && (one.min..=one.max).contains(&ask.min)).then(|| vec![Pick { number: ask.min, ..pick(one) }])
        }
        Kind::KIND_ORDER | Kind::KIND_WORD | Kind::KIND_UNSPECIFIED => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::{Ids, Turn};

    const MAIN: i32 = Step::STEP_MAIN_1 as i32 - 1;
    const END: i32 = Step::STEP_END as i32 - 1;
    const ATTACKERS: i32 = Step::STEP_ATTACKERS as i32 - 1;
    const BLOCKERS: i32 = Step::STEP_BLOCKERS as i32 - 1;

    /// Player 1 is the one who passes.
    fn at(turn: u32, active: u32, step: i32, stack: &[(u32, u32, bool)]) -> Spot {
        Spot { turn, active, step, attacked: false, stack: stack.into() }
    }

    #[test]
    fn until_it_has_resolved() {
        let theirs = (70, 2, false);
        let mut s = Skip::new(Until::UNTIL_RESOLVED, &at(5, 1, MAIN, &[theirs]), true);
        // My answer to what they did, a trigger of mine, and then something new of theirs.
        assert_eq!(s.go(1, &at(5, 1, MAIN, &[(71, 1, false), theirs])), Go::Pass);
        assert_eq!(s.go(1, &at(5, 1, MAIN, &[(72, 1, false), (71, 1, false), theirs])), Go::Pass);
        assert_eq!(s.go(1, &at(5, 1, MAIN, &[(73, 3, false), (71, 1, false), theirs])), Go::Ask);
        assert_eq!(s.go(1, &at(5, 1, MAIN, &[(73, 3, false), (71, 1, false), theirs])), Go::Pass);
        assert_eq!(s.go(1, &at(5, 1, MAIN, &[theirs])), Go::Pass);
        assert_eq!(s.go(1, &at(5, 1, MAIN, &[])), Go::Over);
    }

    #[test]
    fn whoever_takes_a_spell_back_is_asked_again() {
        for until in [Until::UNTIL_RESOLVED, Until::UNTIL_END_STEP, Until::UNTIL_MY_TURN] {
            let before = at(5, 2, MAIN, &[(70, 2, true)]);
            assert_eq!(Skip::new(until, &before, true).go(1, &before), Go::Over);
            assert_eq!(Skip::new(until, &before, false).go(1, &before), Go::Pass);
        }
    }

    #[test]
    fn until_the_end_step() {
        let mut s = Skip::new(Until::UNTIL_END_STEP, &at(5, 2, MAIN, &[]), false);
        assert_eq!(s.go(1, &at(5, 2, MAIN, &[(70, 2, false)])), Go::Ask);
        assert_eq!(s.go(1, &at(5, 2, BLOCKERS, &[])), Go::Pass);
        assert_eq!(s.clone().go(1, &at(5, 2, END, &[])), Go::Over);
        // It never came to that.
        assert_eq!(s.go(1, &at(6, 3, MAIN, &[])), Go::Over);
    }

    #[test]
    fn until_my_turn() {
        let mut s = Skip::new(Until::UNTIL_MY_TURN, &at(5, 1, MAIN, &[]), false);
        assert!(s.is_past_fighting(5) && !s.is_past_fighting(9));
        assert_eq!(s.go(1, &at(5, 1, END, &[])), Go::Pass);
        assert_eq!(s.go(1, &at(6, 2, MAIN, &[(70, 2, false)])), Go::Pass);
        assert_eq!(s.go(1, &at(6, 2, MAIN, &[(71, 2, true)])), Go::Ask);
        assert_eq!(s.go(1, &at(6, 2, MAIN, &[(71, 2, true)])), Go::Pass);
        let hit = |step| Spot { attacked: true, ..at(7, 3, step, &[]) };
        assert_eq!([ATTACKERS, ATTACKERS, BLOCKERS, BLOCKERS, BLOCKERS + 2].map(|n| s.go(1, &hit(n))), [Go::Ask, Go::Pass, Go::Ask, Go::Pass, Go::Pass]);
        assert_eq!(s.go(1, &at(9, 1, 1, &[])), Go::Over);
    }

    #[test]
    fn stops_are_bits_by_step() {
        let usual = Manner::default();
        assert_eq!(steps(None), usual.mine);
        let end = Stops { steps: vec![Step::STEP_END.into(), Step::STEP_UPKEEP.into()], ..Default::default() };
        assert_eq!(steps(Some(&end)) & !ODD, 1 << END | 1 << 1);
        let m = Manner { theirs: steps(Some(&end)), ends: true, ..usual };
        assert_eq!(m.told(), format!("{},{}", usual.mine | 1 << END, m.theirs));
        assert!(m.is_no_stop(true, &at(1, 1, END, &[])) && !m.is_no_stop(false, &at(1, 2, END, &[])) && !m.is_no_stop(true, &at(1, 1, END, &[(1, 2, false)])));
        assert_eq!(Manner::read(&m.write()), Some(m));
    }

    /// 3 is another printing of 1.
    fn cards(n: u32) -> Option<Card> {
        let name = if n == 2 { "Mountain" } else { "Treasure" };
        Some(Card { id: n, name: name.into(), set: format!("S{n}"), number: n.to_string(), ..Default::default() })
    }
    fn land(id: u32, card: u32) -> Object {
        Object { id, zone: Some(Zone::ZONE_BATTLEFIELD.into()), card: Some(card), order: Some(id), owner: Some(1), controller: Some(1), ..Default::default() }
    }
    fn table(step: Step, objects: Vec<Object>) -> Moment {
        Moment::of(Turn { active: 1, step: step.into(), ..Default::default() }, objects)
    }
    fn asks(kind: Kind, min: i32, max: i32, choices: Vec<Choice>) -> Ask {
        let choices = choices.into_iter().zip(1..).map(|(c, id)| Choice { id, ..c }).collect();
        Ask { kind: kind.into(), min, max, choices, ..Default::default() }
    }
    fn mana(object: u32, text: &str) -> Choice {
        Choice { act: Act::ACT_MANA.into(), object, text: text.into(), ..Default::default() }
    }
    fn answer(a: &Ask, m: &Moment, me: u32) -> Option<Vec<u32>> {
        only(a, m, &cards, me, false).map(|p| p.iter().map(|p| p.choice).collect())
    }

    #[test]
    fn nothing_to_do_with_priority() {
        let main = table(Step::STEP_MAIN_1, vec![land(5, 1)]);
        let busy = table(Step::STEP_MAIN_1, vec![land(5, 1), Object { id: 9, zone: Some(Zone::ZONE_STACK.into()), ..Default::default() }]);
        let mut a = asks(Kind::KIND_PRIORITY, 0, 1, vec![mana(5, "{T}: Add {G}.")]);
        // In their own main phase they say themselves that they are done.
        assert_eq!((answer(&a, &main, 1), answer(&a, &main, 2), answer(&a, &busy, 1)), (None, Some(vec![]), Some(vec![])));
        for (text, idle) in [("{T}, Sacrifice this artifact: Add {R}.", true), ("{1}, {T}: Add {U}{B}.", true), ("Pay 3 life: Add {R}.", true), ("{T}, sacrifice Treasure: Add {R}.", true), ("Sacrifice a creature: Add {C}{C}.", false), ("Discard your hand, Sacrifice this artifact: Add {R}{R}{R}.", false)] {
            a.choices[0].text = text.into();
            assert_eq!(answer(&a, &busy, 1).is_some(), idle, "{text}");
        }
        a.choices[0] = Choice { id: 1, act: Act::ACT_CAST.into(), object: 5, ..Default::default() };
        assert_eq!(answer(&a, &busy, 1), None);
    }

    #[test]
    fn a_choice_among_alike_things_is_none() {
        let some = |ids: &[u32]| ids.iter().map(|i| Choice { object: *i, ..Default::default() }).collect::<Vec<_>>();
        let m = |more: Vec<Object>| table(Step::STEP_MAIN_1, [vec![land(5, 1), land(6, 1), land(7, 2)], more].concat());
        let a = asks(Kind::KIND_CHOOSE, 1, 1, some(&[5, 6]));
        assert_eq!(answer(&a, &m(vec![]), 1), Some(vec![1]));
        assert_eq!(answer(&asks(Kind::KIND_CHOOSE, 1, 1, some(&[5, 7])), &m(vec![]), 1), None);
        assert_eq!(answer(&asks(Kind::KIND_CHOOSE, 2, 2, some(&[5, 7])), &m(vec![]), 1), Some(vec![1, 2]));
        assert_eq!(answer(&asks(Kind::KIND_CHOOSE, 0, 1, some(&[5])), &m(vec![]), 1), None);
        assert_eq!(answer(&Ask { may_pass: true, ..a.clone() }, &m(vec![]), 1), None);
        // Something is on one of them, or aims at it.
        assert_eq!(answer(&a, &m(vec![Object { id: 8, attached_to: Some(6), ..Default::default() }]), 1), None);
        assert_eq!(answer(&a, &m(vec![Object { id: 8, targets: Ids { all: vec![5], ..Default::default() }.into(), ..Default::default() }]), 1), None);
        // They are to see what there is to see.
        assert_eq!(only(&a, &m(vec![]), &cards, 1, true), None);
    }

    #[test]
    fn one_kind_of_land_pays() {
        let m = table(Step::STEP_MAIN_1, vec![land(5, 1), Object { sick: Some(true), ..land(6, 3) }, land(7, 2), Object { tapped: Some(true), ..land(8, 1) }, Object { sick: Some(true), power: Some(1), ..land(9, 1) }, Object { power: Some(1), ..land(10, 1) }]);
        let pay = |c: Vec<Choice>| answer(&asks(Kind::KIND_PAY, 0, 9, c), &m, 1);
        let green = "{T}: Add {G}.";
        assert_eq!(pay(vec![mana(5, green), mana(6, green)]), Some(vec![1, 2]));
        assert_eq!(pay(vec![mana(5, green)]), Some(vec![1]));
        assert_eq!(pay(vec![mana(5, green), mana(7, green)]), None);
        assert_eq!(pay(vec![mana(5, green), mana(8, green)]), None);
        assert_eq!(pay(vec![mana(9, green), mana(10, green)]), None);
        assert_eq!(pay(vec![mana(5, "{T}, Sacrifice this artifact: Add {R}.")]), None);
        // What floats already may be wanted for something else.
        assert_eq!((pay(vec![mana(0, "{G}")]), pay(vec![])), (None, None));
    }

    #[test]
    fn numbers_that_are_given() {
        let m = table(Step::STEP_MAIN_1, vec![]);
        let n = |a: &Ask| only(a, &m, &cards, 1, false).map(|p| p[0].number);
        assert_eq!((n(&asks(Kind::KIND_NUMBER, 3, 3, vec![])), n(&asks(Kind::KIND_NUMBER, 0, 3, vec![]))), (Some(3), None));
        let one = Choice { min: 1, max: 4, ..Default::default() };
        assert_eq!((n(&asks(Kind::KIND_SPLIT, 4, 4, vec![one.clone()])), n(&asks(Kind::KIND_SPLIT, 4, 4, vec![one.clone(), one]))), (Some(4), None));
    }
}
