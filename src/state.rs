//! What changes from one `State` to the next, and how a client puts it back together. See
//! proto/convoke.proto for the rules; this is them in code, for the server, the bot and the checks.
use crate::proto::{Ask, Card, Object, Player, State};
use buffa::MessageField;
use rustc_hash::{FxHashMap, FxHashSet};

/// A field that may or may not be said. Not saying it in a whole state means 0, false or empty.
trait Slot: Sized {
    /// Nothing that a client would not assume anyway.
    fn blank(&self) -> bool;
    fn same(&self, other: &Self) -> bool;
    /// The same, but said even if it is blank.
    fn said(&self) -> Self;
    fn is_said(&self) -> bool;
}
impl<T: Clone + Default + PartialEq> Slot for Option<T> {
    fn blank(&self) -> bool {
        self.as_ref().is_none_or(|x| *x == T::default())
    }
    fn same(&self, other: &Self) -> bool {
        self == other || self.blank() && other.blank()
    }
    fn said(&self) -> Self {
        Some(self.clone().unwrap_or_default())
    }
    fn is_said(&self) -> bool {
        self.is_some()
    }
}
impl<T: Clone + Default + PartialEq + buffa::DefaultInstance> Slot for MessageField<T, buffa::Inline<T>> {
    fn blank(&self) -> bool {
        !self.is_set() || **self == T::default()
    }
    fn same(&self, other: &Self) -> bool {
        **self == **other
    }
    fn said(&self) -> Self {
        (**self).clone().into()
    }
    fn is_said(&self) -> bool {
        self.is_set()
    }
}

/// Those after the `;` say something by being there, also if they are 0.
macro_rules! fields {
    ($t:ident: $($f:ident)*; $($p:ident)*) => {
        impl Piece for $t {
            fn id(&self) -> u32 {
                self.id
            }
            fn since(&self, was: &$t) -> Option<$t> {
                let mut out = $t { id: self.id, ..Default::default() };
                let mut any = false;
                $(if !self.$f.same(&was.$f) {
                    out.$f = self.$f.said();
                    any = true;
                })*
                $(if self.$p != was.$p && self.$p.is_some() {
                    out.$p = self.$p;
                    any = true;
                })*
                any.then_some(out)
            }
            fn take(&mut self, new: &$t) {
                $(if new.$f.is_said() {
                    self.$f = if new.$f.blank() { Default::default() } else { new.$f.clone() };
                })*
                $(self.$p = new.$p.or(self.$p);)*
            }
            fn trim(&mut self) {
                $(if self.$f.blank() {
                    self.$f = Default::default();
                })*
            }
        }
    };
}
/// A player or an object.
trait Piece: Clone + Default {
    fn id(&self) -> u32;
    /// What is different from before, if anything.
    fn since(&self, was: &Self) -> Option<Self>;
    fn take(&mut self, new: &Self);
    /// Leaves out what says nothing.
    fn trim(&mut self);
}
fields!(Player: name life hand library mana counters titles out spells wounds computer sheets; attractions);
fields!(Object: zone card owner controller order tapped sick face_down transformed flipped phased_out copy commander power toughness damage
    counters attached_to attacking blocking targets source x pile notes stickers;);

/// Makes a whole state say each thing in one way, so that equal ones are equal.
pub fn trim(s: &mut State) {
    s.players.iter_mut().for_each(Piece::trim);
    s.objects.iter_mut().for_each(Piece::trim);
    s.objects.sort_by_key(|o| o.id);
}

/// What there is in the second whole state that was not in the first, or `None` if nothing. The
/// cards are left to the caller, who knows which have been sent.
pub fn since(old: &State, new: &State) -> Option<State> {
    fn parts<T: Piece>(old: &[T], new: &[T]) -> Vec<T> {
        let was: FxHashMap<u32, &T> = old.iter().map(|x| (x.id(), x)).collect();
        new.iter().filter_map(|x| match was.get(&x.id()) {
            Some(was) => x.since(was),
            None => {
                let mut x = x.clone();
                x.trim();
                Some(x)
            }
        }).collect()
    }
    let still: FxHashSet<u32> = new.objects.iter().map(|o| o.id).collect();
    let out = State {
        gone: old.objects.iter().map(|o| o.id).filter(|id| !still.contains(id)).collect(),
        players: parts(&old.players, &new.players),
        objects: parts(&old.objects, &new.objects),
        turn: if *old.turn == *new.turn { Default::default() } else { new.turn.said() },
        piles: if *old.piles == *new.piles { Default::default() } else { new.piles.said() },
        ..Default::default()
    };
    // Something that goes away is said by being empty, which is equal to its not being said.
    let any = !out.gone.is_empty() || !out.players.is_empty() || !out.objects.is_empty() || out.turn.is_set() || out.piles.is_set();
    any.then_some(out)
}

/// What a client does with an update's `state`. Its own is always whole.
pub fn apply(own: &mut State, new: &State) {
    if new.whole {
        *own = State { whole: true, ..Default::default() };
    }
    own.cards.extend(new.cards.iter().cloned());
    let gone: FxHashSet<u32> = new.gone.iter().copied().collect();
    own.objects.retain(|o| !gone.contains(&o.id));
    fn parts<T: Piece>(own: &mut Vec<T>, new: &[T]) {
        let mut at: FxHashMap<u32, usize> = own.iter().enumerate().map(|(i, x)| (x.id(), i)).collect();
        for x in new {
            let i = *at.entry(x.id()).or_insert_with(|| {
                own.push(T::default());
                own.len() - 1
            });
            if own[i].id() == x.id() { own[i].take(x) } else { own[i] = x.clone() }
        }
    }
    parts(&mut own.players, &new.players);
    parts(&mut own.objects, &new.objects);
    if new.turn.is_set() {
        own.turn = new.turn.clone();
    }
    if new.piles.is_set() {
        own.piles = if new.piles.all.is_empty() { Default::default() } else { new.piles.clone() };
    }
    own.objects.sort_by_key(|o| o.id);
}

/// Passes every number of a player or an object through `f`, which gives 0 for what is not to be
/// named. Lists lose those.
pub fn renumber(s: &mut State, f: &mut impl FnMut(u32) -> u32) {
    let mut one = |n: &mut u32| if *n != 0 { *n = f(*n) };
    s.players.iter_mut().for_each(|p| one(&mut p.id));
    s.objects.iter_mut().for_each(|o| one(&mut o.id));
    let mut list = |l: &mut Vec<u32>| {
        l.iter_mut().for_each(&mut one);
        l.retain(|n| *n != 0);
    };
    for o in &mut s.objects {
        for x in [&mut o.blocking, &mut o.targets].into_iter().filter(|x| x.is_set()) {
            x.modify(|x| list(&mut x.all));
        }
    }
    if s.piles.is_set() {
        s.piles.modify(|p| p.all.iter_mut().for_each(|p| list(&mut p.objects)));
    }
    for o in &mut s.objects {
        for n in [&mut o.owner, &mut o.controller, &mut o.attached_to, &mut o.attacking, &mut o.source].into_iter().flatten() {
            one(n);
        }
    }
    if s.turn.is_set() {
        s.turn.modify(|t| [&mut t.active, &mut t.priority, &mut t.waiting].into_iter().for_each(one));
    }
}
/// The same for a question.
pub fn renumber_ask(a: &mut Ask, f: &mut impl FnMut(u32) -> u32) {
    let mut one = |n: &mut u32| if *n != 0 { *n = f(*n) };
    one(&mut a.object);
    one(&mut a.player);
    for c in &mut a.choices {
        one(&mut c.object);
        c.to.iter_mut().for_each(&mut one);
        c.pile.iter_mut().for_each(&mut one);
    }
}

/// The card a number stands for, in a state that has it.
pub fn card(s: &State, id: u32) -> Option<&Card> {
    s.cards.iter().find(|c| c.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::{Counter, Counters, Ids, Pile, Piles, Turn, Zone};
    use buffa::Message;

    fn object(id: u32, zone: Zone, card: u32) -> Object {
        Object { id, zone: Some(zone.into()), card: Some(card), ..Default::default() }
    }
    fn whole(objects: Vec<Object>) -> State {
        let players = vec![Player { id: 1, name: Some("ann".into()), life: Some(40), ..Default::default() }];
        State { whole: true, players, objects, turn: Turn { number: 1, ..Default::default() }.into(), ..Default::default() }
    }
    /// Sends what is new as bytes and has the client end up with the same.
    fn passes(own: &mut State, old: &State, new: &State) -> State {
        let mut new = new.clone();
        trim(&mut new);
        let said = since(old, &new).unwrap_or_default();
        let read = State::decode_from_slice(&said.encode_to_vec()).unwrap();
        assert_eq!(read, said);
        apply(own, &read);
        assert_eq!(*own, new);
        new
    }

    #[test]
    fn a_client_ends_up_with_the_same_state() {
        let none = State { whole: true, ..Default::default() };
        let mut own = State::default();
        apply(&mut own, &none);
        let mut a = object(5, Zone::ZONE_BATTLEFIELD, 1);
        (a.tapped, a.power, a.toughness) = (Some(false), Some(0), Some(3));
        a.counters = Counters { all: vec![Counter { name: "+1/+1".into(), count: 2 }] }.into();
        let first = passes(&mut own, &none, &whole(vec![object(9, Zone::ZONE_HAND, 2), a.clone()]));
        assert!(since(&first, &first).is_none());
        // Things change to nothing as well as to something.
        (a.tapped, a.power, a.counters) = (Some(true), None, Default::default());
        a.blocking = Ids { all: vec![9] }.into();
        let mut next = whole(vec![a, object(11, Zone::ZONE_STACK, 2)]);
        next.players[0].life = Some(0);
        next.piles = Piles { all: vec![Pile { title: "Revealed".into(), objects: vec![5], secret: false }] }.into();
        let said = since(&first, &next).unwrap();
        assert_eq!((said.gone.clone(), said.players[0].life, said.players[0].name.clone()), (vec![9], Some(0), None));
        let blocker = said.objects.iter().find(|o| o.id == 5).unwrap();
        assert!(blocker.zone.is_none() && blocker.power.is_none() && blocker.counters.is_set() && blocker.counters.all.is_empty());
        let second = passes(&mut own, &first, &next);
        // And the piles go away again, and nothing else.
        next.piles = Default::default();
        let third = passes(&mut own, &second, &next);
        assert!(!own.piles.is_set());
        assert!(passes(&mut own, &third, &first) == first);
    }

    #[test]
    fn an_empty_attraction_deck_is_not_none() {
        let none = State { whole: true, ..Default::default() };
        let mut own = State::default();
        apply(&mut own, &none);
        let mut s = whole(vec![]);
        s.players.push(Player { id: 2, attractions: Some(1), ..Default::default() });
        let first = passes(&mut own, &none, &s);
        s.players[1].attractions = Some(0);
        let last = passes(&mut own, &first, &s);
        assert_eq!((last.players[0].attractions, last.players[1].attractions), (None, Some(0)));
        // And so it is for whoever comes only now.
        let mut late = State::default();
        apply(&mut late, &none);
        passes(&mut late, &none, &s);
        assert_eq!(late.players[1].attractions, Some(0));
    }

    #[test]
    fn numbers_that_mean_nothing_are_left_out() {
        let mut o = object(30, Zone::ZONE_STACK, 1);
        (o.owner, o.source) = (Some(20), Some(77));
        o.targets = Ids { all: vec![77, 30] }.into();
        let mut s = whole(vec![o]);
        s.players[0].id = 20;
        s.turn.modify(|t| t.active = 20);
        renumber(&mut s, &mut |n| match n {
            20 => 1,
            30 => 2,
            _ => 0,
        });
        let o = &s.objects[0];
        assert_eq!((o.id, o.owner, o.source, &o.targets.all[..], s.players[0].id, s.turn.active), (2, Some(1), Some(0), &[2][..], 1, 1));
    }
}
