//! Checks the new protocol against the old one: that a state shows what XMage's own view of the same
//! moment does. Only for `replay --doubt`.
use crate::proto::{ask::Kind, choice::Act, Ask, Card, Choice, Counters, Object, State, Zone};
use crate::see::plain;
use crate::state::card;
use serde_json::Value;

/// What differs, in words that are the same each time it does, and name the card if it is about one.
/// `number` is what the state calls a thing of this id.
pub fn compare(text: &str, now: &State, ask: Option<&Ask>, number: &dyn Fn(&str) -> u32) -> Vec<String> {
    let Ok(old) = &serde_json::from_str::<Value>(text) else { return vec!["no view".into()] };
    let mut c = Doubts { text, now, number, out: vec![] };
    let empty = vec![];
    for p in old["players"].as_array().unwrap_or(&empty) {
        c.player(p);
    }
    if let Some(m) = old["myPlayerId"].as_str().filter(|m| !m.is_empty()) {
        c.zone("hand", &old["myHand"], Zone::ZONE_HAND, (c.number)(m), false);
    }
    c.zone("stack", &old["stack"], Zone::ZONE_STACK, 0, false);
    if let Some(a) = ask.filter(|a| a.kind == Kind::KIND_PRIORITY) {
        c.plays(&old["canPlayObjects"]["objects"], a);
    }
    // Before the first turn there is no turn yet. XMage says 1.
    if now.turn.number > 0 {
        c.same("turn", &old["turn"].as_u64().unwrap_or(0), &(now.turn.number as u64), "");
    }
    for (what, id, is) in [("active player", "activePlayerId", now.turn.active), ("priority", "priorityPlayerId", now.turn.priority)] {
        if let Some(p) = old[id].as_str() {
            c.same(what, &(c.number)(p), &is, "");
        }
    }
    c.out
}
struct Doubts<'a> {
    text: &'a str,
    now: &'a State,
    number: &'a dyn Fn(&str) -> u32,
    out: Vec<String>,
}
fn counters(old: &Value) -> Vec<(String, u64)> {
    let mut all: Vec<_> = old.as_array().into_iter().flatten().map(|c| (c["name"].as_str().unwrap_or("").to_lowercase(), c["count"].as_u64().unwrap_or(0))).filter(|c| c.1 > 0).collect();
    all.sort();
    all
}
fn counted(new: &Counters) -> Vec<(String, u64)> {
    let mut all: Vec<_> = new.all.iter().map(|c| (c.name.to_lowercase(), c.count as u64)).filter(|c| c.1 > 0).collect();
    all.sort();
    all
}
fn yes(v: &Value) -> bool {
    v.as_bool().unwrap_or(false)
}
impl Doubts<'_> {
    /// What the old view says can be played, cast or activated, against the choices.
    fn plays(&mut self, old: &Value, ask: &Ask) {
        let name = |s: &State, id: u32| s.objects.iter().find(|o| o.id == id).and_then(|o| card(s, o.card.unwrap_or(0))).map_or("?".to_string(), |c| c.name.clone());
        let mut there = vec![];
        for (id, v) in old.as_object().into_iter().flatten() {
            let n = (self.number)(id);
            let count = |k: &str| v[k].as_array().map_or(0, Vec::len);
            let (mana, more) = (count("basicManaAbilities"), count("basicPlayAbilities") + count("basicCastAbilities") + count("other"));
            let of: Vec<bool> = ask.choices.iter().filter(|c| c.object == n).map(|c| c.act == Act::ACT_MANA).collect();
            let (is_mana, is_more) = (of.iter().filter(|m| **m).count(), of.iter().filter(|m| !**m).count());
            if (mana + more > 0) != (is_mana + is_more > 0) || mana + more > is_mana + is_more {
                self.out.push(format!("plays: {}: {mana} for mana and {more} more, was {is_mana} and {is_more}", name(self.now, n)));
            }
            there.push(n);
        }
        // Of these the old view says nothing.
        let unsaid = |c: &Choice| c.act == Act::ACT_SPECIAL || c.act == Act::ACT_TAKE_BACK;
        for c in ask.choices.iter().filter(|c| !unsaid(c) && !there.contains(&c.object)) {
            self.out.push(format!("plays: {} {:?} {} is not in the old view", name(self.now, c.object), c.act.as_known(), c.text));
        }
    }
    fn same<T: PartialEq + std::fmt::Debug>(&mut self, what: &str, old: &T, new: &T, of: &str) {
        if old != new {
            self.out.push(format!("{what}: {of}: {old:?} was {new:?}"));
        }
    }
    fn player(&mut self, old: &Value) {
        let id = (self.number)(old["playerId"].as_str().unwrap_or(""));
        let Some(p) = self.now.players.iter().find(|p| p.id == id).cloned() else { return self.out.push("a player is missing".into()) };
        let n = |k: &str| old[k].as_i64().unwrap_or(0);
        self.same("life", &n("life"), &(p.life.unwrap_or(0) as i64), "");
        self.same("hand", &n("handCount"), &(p.hand.unwrap_or(0) as i64), "");
        self.same("library", &n("libraryCount"), &(p.library.unwrap_or(0) as i64), "");
        self.same("player counters", &counters(&old["counters"]), &counted(&p.counters), "");
        let m = &p.mana;
        for (k, is) in [("white", m.white), ("blue", m.blue), ("black", m.black), ("red", m.red), ("green", m.green), ("colorless", m.colorless)] {
            self.same("mana", &old["manaPool"][k].as_u64().unwrap_or(0), &(is as u64), k);
        }
        self.zone("battlefield", &old["battlefield"], Zone::ZONE_BATTLEFIELD, id, false);
        self.zone("graveyard", &old["graveyard"], Zone::ZONE_GRAVEYARD, id, true);
        self.zone("exile", &old["exile"], Zone::ZONE_EXILE, id, false);
    }
    /// Everything of one zone, `whose` it is where that matters, and in which order.
    fn zone(&mut self, name: &str, old: &Value, zone: Zone, whose: u32, ordered: bool) {
        let mut there: Vec<&Object> = self.now.objects.iter().filter(|o| o.zone.unwrap_or_default() == zone).collect();
        // The old view puts what is attached to something with whoever controls that.
        let on = |o: &Object| self.now.objects.iter().find(|x| x.id == o.attached_to.unwrap_or(0) && x.id != 0).and_then(|x| x.controller).or(o.controller);
        there.retain(|o| whose == 0 || whose == if zone == Zone::ZONE_BATTLEFIELD { on(o) } else { o.owner }.unwrap_or(0));
        there.sort_by_key(|o| o.order);
        let there: Vec<Object> = there.into_iter().cloned().collect();
        let mut ids = vec![];
        let mut all: Vec<_> = old.as_object().into_iter().flatten().collect();
        // As they were written, which a parsed object has forgotten.
        all.sort_by_key(|x| self.text.find(&format!("\"{}\":{{", x.0)));
        for (id, v) in all {
            let n = (self.number)(id);
            ids.push(n);
            match there.iter().find(|o| o.id == n && n != 0) {
                Some(o) => self.thing(name, v, o, zone),
                None => self.out.push(format!("{name}: {} is missing", v["name"].as_str().unwrap_or("?"))),
            }
        }
        for o in there.iter().filter(|o| !ids.contains(&o.id)) {
            let name_of = card(self.now, o.card.unwrap_or(0)).map_or("?", |c| &c.name);
            self.out.push(format!("{name}: {name_of} is not in the old view"));
        }
        if ordered && ids.len() == there.len() && !ids.iter().eq(there.iter().map(|o| &o.id)) {
            self.out.push(format!("{name}: in another order"));
        }
    }
    fn thing(&mut self, zone: &str, old: &Value, o: &Object, z: Zone) {
        let c = card(self.now, o.card.unwrap_or(0)).cloned().unwrap_or_default();
        let name = old["name"].as_str().unwrap_or("").to_string();
        if z != Zone::ZONE_STACK || old["name"] != "Ability" {
            if yes(&old["faceDown"]) != o.face_down.unwrap_or(false) {
                self.out.push(format!("{zone}: {name}: face down"));
            }
            if yes(&old["faceDown"]) {
                return;
            }
            self.same(&format!("{zone} name"), &name, &c.name, "");
        }
        self.looks(zone, old, &c, &name);
        if z != Zone::ZONE_BATTLEFIELD {
            return;
        }
        let was = |k: &str| yes(&old[k]);
        for (k, is, not) in [("tapped", o.tapped, false), ("flipped", o.flipped, false), ("phasedIn", o.phased_out, true), ("transformed", o.transformed, false), ("copy", o.copy, false)] {
            self.same(k, &(was(k) != not), &is.unwrap_or(false), &name);
        }
        let creature = c.types.iter().any(|t| t == "Creature");
        if creature {
            let n = |k: &str| old[k].as_str().and_then(|t| t.parse::<i32>().ok()).unwrap_or(0);
            self.same("power", &n("power"), &o.power.unwrap_or(0), &name);
            self.same("toughness", &n("toughness"), &o.toughness.unwrap_or(0), &name);
        }
        self.same("damage", &old["damage"].as_u64().unwrap_or(0), &(o.damage.unwrap_or(0) as u64), &name);
        self.same("counters", &counters(&old["counters"]), &counted(&o.counters), &name);
        let on = old["attachedTo"].as_str().map_or(0, |i| (self.number)(i));
        self.same("attached to", &on, &o.attached_to.unwrap_or(0), &name);
    }
    fn looks(&mut self, zone: &str, old: &Value, c: &Card, name: &str) {
        let list = |k: &str| -> Vec<String> { old[k].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(plain)).collect() };
        let low = |all: Vec<String>| -> Vec<String> { let mut all: Vec<_> = all.iter().map(|t| t.to_lowercase().replace(['_', ' ', '-', '\''], "")).collect(); all.sort(); all };
        if old["name"] == "Ability" {
            return;
        }
        self.same(&format!("{zone} types"), &low(list("cardTypes")), &low(c.types.clone()), name);
        self.same(&format!("{zone} supertypes"), &low(list("superTypes")), &low(c.supertypes.clone()), name);
        self.same(&format!("{zone} subtypes"), &low(list("subTypes")), &low(c.subtypes.clone()), name);
        let colors: String = [("white", 'W'), ("blue", 'U'), ("black", 'B'), ("red", 'R'), ("green", 'G')].iter().filter(|k| yes(&old["color"][k.0])).map(|k| k.1).collect();
        self.same(&format!("{zone} colors"), &colors, &c.colors, name);
        self.same(&format!("{zone} printing"), &(old["expansionSetCode"].as_str().unwrap_or("").to_string(), old["cardNumber"].as_str().unwrap_or("").to_string()), &(c.set.clone(), c.number.clone()), name);
        // The new one says elsewhere what was chosen or counted, and may have fewer words for it.
        let was = list("rules");
        for r in &c.rules {
            if !was.iter().any(|w| w == r || w.contains(r.as_str())) {
                self.out.push(format!("{zone} rules: {name}: {r:?} is not in the old view"));
            }
        }
    }
}
