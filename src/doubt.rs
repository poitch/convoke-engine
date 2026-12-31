//! Checks the new protocol against the old one: that a state shows what XMage's own view of the same
//! moment does. Only for `replay --doubt`.
use crate::proto::{ask::Kind, choice::Act, Ask, Card, Choice, Counters, Object, State, Zone};
use crate::see::{plain, step_of};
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
        c.same("step", &step_of(old["step"].as_str().unwrap_or("")), &now.turn.step.as_known().unwrap_or_default(), "");
    }
    for (what, id, is) in [("active player", "activePlayerId", now.turn.active), ("priority", "priorityPlayerId", now.turn.priority)] {
        if let Some(p) = old[id].as_str() {
            c.same(what, &(c.number)(p), &is, "");
        }
    }
    c.combat(&old["combat"]);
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
        self.same("out", &yes(&old["hasLeft"]), &p.out.unwrap_or(false), "");
        let held = [("monarch", "Monarch"), ("initiative", "Initiative")].into_iter().filter(|(k, _)| yes(&old[k])).map(|(_, title)| title);
        let titles: Vec<&str> = held.chain(old["designationNames"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect();
        self.same("titles", &titles, &p.titles.all.iter().map(String::as_str).collect(), "");
        self.same("player counters", &counters(&old["counters"]), &counted(&p.counters), "");
        let m = &p.mana;
        for (k, is) in [("white", m.white), ("blue", m.blue), ("black", m.black), ("red", m.red), ("green", m.green), ("colorless", m.colorless)] {
            self.same("mana", &old["manaPool"][k].as_u64().unwrap_or(0), &(is as u64), k);
        }
        self.zone("battlefield", &old["battlefield"], Zone::ZONE_BATTLEFIELD, id, false);
        self.zone("graveyard", &old["graveyard"], Zone::ZONE_GRAVEYARD, id, true);
        self.zone("exile", &old["exile"], Zone::ZONE_EXILE, id, false);
        self.command(&old["commandList"], id);
    }
    /// What a player has in the command zone. Emblems, dungeons and planes are called something else there.
    fn command(&mut self, old: &Value, id: u32) {
        let there: Vec<&str> = self.now.objects.iter().filter(|o| o.zone.unwrap_or_default() == Zone::ZONE_COMMAND && o.controller == Some(id)).map(|o| card(self.now, o.card.unwrap_or(0)).map_or("?", |c| &c.name)).collect();
        let was: Vec<&Value> = old.as_array().into_iter().flatten().collect();
        let lost: Vec<&str> = was.iter().filter(|o| o["mageObjectType"] == "COMMANDER").map(|o| o["name"].as_str().unwrap_or("")).filter(|n| !there.contains(n)).collect();
        if there.len() != was.len() || !lost.is_empty() {
            self.out.push(format!("command zone: {} things were {there:?}, without {lost:?}", was.len()));
        }
    }
    /// Who attacks whom, and who blocks that.
    fn combat(&mut self, old: &Value) {
        let mut was = vec![];
        for g in old.as_array().into_iter().flatten() {
            let all = |k: &str| -> Vec<u32> { g[k].as_object().into_iter().flatten().map(|x| (self.number)(x.0)).collect() };
            let (attackers, whom) = (all("attackers"), (self.number)(g["defenderId"].as_str().unwrap_or("")));
            was.extend(attackers.iter().map(|a| (*a, whom, true)));
            was.extend(all("blockers").into_iter().flat_map(|b| attackers.iter().map(move |a| (b, *a, false))));
        }
        let of = |o: &Object| o.attacking.into_iter().map(|w| (o.id, w, true)).chain(o.blocking.all.iter().map(|a| (o.id, *a, false))).collect::<Vec<_>>();
        let mut now: Vec<_> = self.now.objects.iter().flat_map(of).collect();
        (was.sort(), now.sort());
        self.same("combat", &was, &now, "");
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
        if ordered {
            // As they were written, which a parsed object has forgotten.
            all.sort_by_cached_key(|x| self.text.find(&format!("\"{}\":{{", x.0)));
        }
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
        for (k, is, not) in [("tapped", o.tapped, false), ("flipped", o.flipped, false), ("phasedIn", o.phased_out, true), ("transformed", o.transformed, false), ("copy", o.copy, false), ("summoningSickness", o.sick, false)] {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::{Ids, Player, Step, Texts, Turn};
    use serde_json::json;

    /// Number 1 attacks player 9, and 2 blocks it. A commander is still where it was.
    fn both() -> (Value, State) {
        let card = |id: u32, name: &str| Card { id, name: name.into(), ..Default::default() };
        let object = |id: u32, zone: Zone, card: u32| Object { id, zone: Some(zone.into()), card: Some(card), ..Default::default() };
        let now = State {
            cards: vec![card(5, "Norin the Wary")],
            objects: vec![
                Object { attacking: Some(9), ..object(1, Zone::ZONE_BATTLEFIELD, 4) },
                Object { blocking: Ids { all: vec![1], ..Default::default() }.into(), ..object(2, Zone::ZONE_BATTLEFIELD, 4) },
                Object { controller: Some(8), ..object(3, Zone::ZONE_COMMAND, 5) },
            ],
            turn: Turn { number: 3, step: Step::STEP_BLOCKERS.into(), ..Default::default() }.into(),
            ..Default::default()
        };
        let old = json!({"turn": 3, "step": "DECLARE_BLOCKERS", "combat": [{"attackers": {"1": {}}, "blockers": {"2": {}}, "defenderId": "9"}]});
        (old, now)
    }
    fn doubts(old: &Value, now: &State) -> Vec<String> {
        compare(&old.to_string(), now, None, &|id| id.parse().unwrap_or(0))
    }

    #[test]
    fn combat_and_the_step_are_compared() {
        let (mut old, now) = both();
        assert_eq!(doubts(&old, &now), [""; 0]);
        for (at, is) in [("/combat/0/attackers", json!({})), ("/combat/0/blockers", json!({})), ("/combat/0/defenderId", json!("7")), ("/combat", json!([]))] {
            let was = std::mem::replace(old.pointer_mut(at).unwrap(), is);
            assert!(matches!(&doubts(&old, &now)[..], [d] if d.starts_with("combat")), "{at}");
            *old.pointer_mut(at).unwrap() = was;
        }
        old["step"] = json!("DECLARE_ATTACKERS");
        assert!(matches!(&doubts(&old, &now)[..], [d] if d.starts_with("step")));
    }

    #[test]
    fn who_is_out_what_they_hold_and_what_is_sick_are_compared() {
        let now = State {
            cards: vec![Card { id: 5, name: "Norin the Wary".into(), ..Default::default() }],
            players: vec![Player { id: 8, titles: Texts { all: vec!["Monarch".into(), "Initiative".into(), "City's Blessing".into()], ..Default::default() }.into(), ..Default::default() }, Player { id: 9, out: Some(true), ..Default::default() }],
            objects: vec![Object { id: 1, zone: Some(Zone::ZONE_BATTLEFIELD.into()), card: Some(5), controller: Some(8), sick: Some(true), ..Default::default() }],
            ..Default::default()
        };
        let old = json!({"players": [
            {"playerId": "8", "monarch": true, "initiative": true, "designationNames": ["City's Blessing"], "battlefield": {"1": {"name": "Norin the Wary", "phasedIn": true, "summoningSickness": true}}},
            {"playerId": "9", "hasLeft": true},
        ]});
        assert_eq!(doubts(&old, &now), [""; 0]);
        for (at, is, what) in [
            ("/players/0/monarch", json!(false), "titles"), ("/players/0/initiative", json!(false), "titles"), ("/players/0/designationNames", json!([]), "titles"),
            ("/players/1/hasLeft", json!(false), "out"), ("/players/0/battlefield/1/summoningSickness", json!(false), "summoningSickness"),
        ] {
            let mut old = old.clone();
            *old.pointer_mut(at).unwrap() = is;
            assert!(matches!(&doubts(&old, &now)[..], [d] if d.starts_with(what)), "{at}: {:?}", doubts(&old, &now));
        }
    }

    #[test]
    fn what_is_in_the_command_zone_is_compared() {
        let (_, now) = both();
        let found = |all: Value| {
            let mut c = Doubts { text: "", now: &now, number: &|_| 0, out: vec![] };
            c.command(&all, 8);
            c.out.len()
        };
        let one = |name: &str| json!({"name": name, "mageObjectType": "COMMANDER"});
        assert_eq!([json!([one("Norin the Wary")]), json!([one("Krenko, Mob Boss")]), json!([]), json!([one("Norin the Wary"), {"name": "Emblem Koth"}])].map(found), [0, 1, 1, 1]);
    }
}
