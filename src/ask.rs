//! What XMage asks, as a question of the new protocol, and an answer to that as what XMage wants to
//! hear, which is often several things one after the other: the creature, then whom it attacks, then
//! the next. Whatever follows from an answer is a `Goal`, which looks at each question that comes and
//! answers those that are for it.
use crate::game::Question;
use crate::java::sym::{intern, Sym};
use crate::proto::{ask::Kind, choice::Act, Ask, Choice, Pick, Zone};
use crate::see::{plain, Extra, Reader};
use crate::vm::host;
use crate::vm::ours;
use crate::vm::run::{uuid_parse, Answer, Vm, R};
use crate::vm::value::{Base, V};
use std::collections::VecDeque;

/// From how many on a choice is typed and not picked from a list.
const MANY: usize = 200;
/// XMage's ids for two buttons among the modes.
const DONE: &str = "33e72ad6-17ae-4bfb-a097-6e7aa06b49e9";
const CANCEL: &str = "0125bd0c-5610-4eba-bc80-fc6d0a7b9de6";

/// One answer as XMage takes it.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Id(u32),
    Yes,
    No,
    Int(i32),
    Text(Option<String>),
    /// From the player's pool.
    Mana(Sym),
    /// Undoes what this player did last.
    Back,
}
impl Do {
    pub fn answer(self, player: u32) -> Answer {
        match self {
            Do::Id(n) => Answer::Id(n),
            Do::Yes => Answer::Bool(true),
            Do::No => Answer::Bool(false),
            Do::Int(n) => Answer::Int(n),
            Do::Text(t) => Answer::Text(t),
            Do::Mana(c) => Answer::Mana(c, player),
            Do::Back => Answer::Act(player, intern("UNDO"), None),
        }
    }
}

/// A choice: what to say at once, and what if that is not all.
#[derive(Clone, Debug)]
pub struct Way {
    first: Do,
    ability: Option<u32>,
    color: Option<char>,
}
impl Way {
    fn say(first: Do) -> Way {
        Way { first, ability: None, color: None }
    }
    fn goal(&self) -> Option<Goal> {
        (self.ability.is_some() || self.color.is_some()).then_some(Goal::Ability { id: self.ability, color: self.color })
    }
}

/// How picks are to be understood. The lists go along with the choices.
#[derive(Clone, Debug)]
enum Form {
    One(Vec<Way>),
    /// Toward the cost of this ability.
    Pay(Vec<Way>, u32),
    /// Each creature, and whom or what it can attack or block.
    Fight(Vec<(u32, Vec<u32>)>, bool),
    Targets(Vec<u32>),
    Order(Vec<u32>),
    /// Of this ability.
    Modes(Vec<u32>, u32),
    Number,
    Split,
    /// What each word is to XMage.
    Word(Vec<(String, String)>),
}

/// A question as it stands open, in the game's own numbers.
#[derive(Clone, Debug)]
pub struct Open {
    pub ask: Ask,
    form: Form,
    /// What to say for no picks at all, where that is allowed.
    none: Do,
}

/// What a player wants, as far as XMage has not been told yet.
#[derive(Clone, Debug)]
pub enum Goal {
    /// Which ability of what was just picked, and which color of mana. It is asked right then or not at all.
    Ability { id: Option<u32>, color: Option<char> },
    /// Who is to fight whom, and what has been tried for that: `true` to take it back.
    Fight { want: Vec<(u32, u32)>, tried: Vec<(u32, u32, bool)>, now: Option<(u32, u32)>, block: bool },
    /// What to have chosen in the end, and what has been said for that.
    Targets { want: Vec<u32>, said: Vec<u32>, of: Option<V> },
    Order(VecDeque<u32>),
    Modes(VecDeque<u32>, u32),
    Pay(VecDeque<Way>, u32),
}
/// What comes of an answer: something to say at once or something to want, or both.
pub type Said = (Option<Do>, Option<Goal>);

/// What a goal has to say to a question.
pub enum Next {
    Say(Do),
    /// It is for the player to answer, and the goal stands.
    Wait,
    /// There is nothing left of the goal, or no way to it.
    Over,
}

/// What came with a question under a name.
pub fn option(vm: &mut Vm, q: &Question, name: &str) -> R<V> {
    let map = q.args.iter().rev().find(|a| matches!(a, V::Obj(h) if matches!(vm.heap.get(*h).base, Base::Map(..)))).cloned();
    match map {
        Some(m) => vm.call_str(&m, "get", &[V::str(name)]),
        None => Ok(V::Null),
    }
}
fn asked_by<'q>(q: &'q Question) -> &'q str {
    q.by.as_ref().map_or("", |b| b.0.str())
}
/// The first thing of a class among what the question was asked from.
fn given(r: &mut Reader, q: &Question, class: &str) -> R<Option<V>> {
    let Some(c) = r.vm.prog.find_str(class) else { return Err(r.vm.fatal(format!("no class {class}"))) };
    for v in q.by.iter().flat_map(|b| b.1.iter().skip(1)) {
        if r.vm.is_a(v, c)? {
            return Ok(Some(v.clone()));
        }
    }
    Ok(None)
}
fn enum_name(r: &Reader, v: &V) -> &'static str {
    if let V::Enum(c, i) = v { r.vm.class(*c).consts[*i as usize].str() } else { "" }
}
fn is_what(r: &mut Reader, q: &Question) -> What {
    match (q.kind.str(), asked_by(q)) {
        ("select", "selectAttackers") => What::Attack,
        ("select", "selectBlockers") => What::Block,
        ("select", _) => What::Priority,
        ("playMana", _) => What::Pay,
        ("target", _) if q.args.len() == 3 => What::Order,
        ("target", "selectCombatGroup") => What::Blocked,
        ("target", _) => {
            // The one question for a target that is about an attack.
            let fighting = matches!(given(r, q, "mage.target.common.TargetDefender"), Ok(Some(_)));
            if fighting { What::Attacked } else { What::Target }
        }
        ("chooseAbility", _) => What::Ability,
        ("chooseMode", _) => What::Mode,
        ("chooseChoice", _) => What::Word,
        ("choosePile", _) => What::Pile,
        ("amount", _) => What::Number,
        ("multiAmount", _) => What::Split,
        ("ask", _) => What::Ask,
        _ => What::Else,
    }
}
/// Whether somebody has priority, or may attack.
pub fn is_priority(q: &Question) -> bool {
    q.kind.str() == "select" && !matches!(asked_by(q), "selectAttackers" | "selectBlockers")
}
pub fn is_attack(q: &Question) -> bool {
    q.kind.str() == "select" && asked_by(q) == "selectAttackers"
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum What { Priority, Attack, Block, Attacked, Blocked, Pay, Order, Target, Ability, Mode, Word, Pile, Number, Split, Ask, Else }

/// Who attacks what, or who blocks whom.
fn fights(r: &mut Reader, block: bool) -> R<Vec<(u32, u32)>> {
    let state = r.get(&r.game.clone(), "getState")?;
    let c = r.get(&state, "getCombat")?;
    let groups = r.get(&c, "getGroups")?;
    let mut out = vec![];
    for g in r.list(&groups)? {
        let whom = r.id(&g, "getDefenderId")?;
        let attackers = r.get(&g, "getAttackers")?;
        let attackers = r.ids(&attackers)?;
        if !block {
            out.extend(attackers.iter().map(|a| (*a, whom)));
            continue;
        }
        let blockers = r.get(&g, "getBlockers")?;
        for b in r.ids(&blockers)? {
            out.extend(attackers.first().map(|a| (b, *a)));
        }
    }
    Ok(out)
}
fn act_of(r: &mut Reader, ability: &V) -> R<Act> {
    let kind = r.get(ability, "getAbilityType")?;
    Ok(match enum_name(r, &kind) {
        "PLAY_LAND" => Act::ACT_PLAY_LAND,
        "SPELL" => Act::ACT_CAST,
        "ACTIVATED_MANA" | "TRIGGERED_MANA" => Act::ACT_MANA,
        "SPECIAL_ACTION" | "SPECIAL_MANA_PAYMENT" => Act::ACT_SPECIAL,
        _ => Act::ACT_ACTIVATE,
    })
}
/// What an ability says, the way XMage's own pickers write it.
fn rule_of(r: &mut Reader, ability: &V, act: Act) -> R<String> {
    if act == Act::ACT_CAST || act == Act::ACT_PLAY_LAND {
        return Ok(plain(&r.text(ability, "toString")?));
    }
    let source = r.id(ability, "getSourceId")?;
    let name = r.name(source)?;
    let rule = r.vm.call_str(ability, "getRule", &[V::str(&name)])?;
    let mut rule = plain(&r.vm.str(&rule)?);
    if rule.is_empty() {
        rule = plain(&r.text(ability, "toString")?);
    }
    if let Some(c) = rule.chars().next() {
        rule.replace_range(..c.len_utf8(), &c.to_uppercase().to_string());
    }
    Ok(rule)
}
/// A choice for something that can be cast, played or activated.
fn able(r: &mut Reader, ability: &V, costs: bool) -> R<Choice> {
    let act = act_of(r, ability)?;
    let source = r.id(ability, "getSourceId")?;
    let mut out = Choice { act: act.into(), object: r.main(source)?, text: rule_of(r, ability, act)?, ..Default::default() };
    if costs && !matches!(act, Act::ACT_PLAY_LAND | Act::ACT_MANA) {
        // As XMage works it out when it looks for what can be played: without asking anybody anything.
        let (g, asks) = (r.game.clone(), intern("checkPlayableState"));
        r.vm.set_field(&g, asks, V::Bool(true))?;
        let cost = host::call_static(r.vm, "convoke.Look", "cost", &[ability.clone(), g.clone()]);
        r.vm.set_field(&g, asks, V::Bool(false))?;
        out.cost = r.vm.str(&cost?)?;
    }
    Ok(out)
}
/// What an ability is on the table: itself if it is on the stack, and otherwise what it is from.
fn from(r: &mut Reader, ability: &V) -> R<u32> {
    let (id, source) = (r.id(ability, "getId")?, r.id(ability, "getSourceId")?);
    let state = r.get(&r.game.clone(), "getState")?;
    let stack = r.get(&state, "getStack")?;
    let there = r.vm.call_str(&stack, "getStackObject", &[V::Id(id)])?;
    if there.is_null() { r.main(source) } else { let id = r.id(&there, "getId")?; r.main(id) }
}
/// The first thing XMage's markup in a text names.
fn named(r: &mut Reader, t: &str) -> R<u32> {
    match t.split_once("object_id='").and_then(|x| r.vm.id_parse(x.1.get(..36)?)) {
        Some(id) => r.main(id),
        None => Ok(0),
    }
}

/// A question without XMage's note of how many are chosen, which `min`, `max` and `chosen` say.
fn uncounted(text: &str) -> String {
    let Some((before, rest)) = text.split_once(" (selected ") else { return text.into() };
    let Some((count, after)) = rest.split_once(')') else { return text.into() };
    let known = count.split(' ').all(|w| matches!(w, "of" | "min") || w.trim_end_matches(',').parse::<u32>().is_ok());
    if known { format!("{before}{after}") } else { text.into() }
}
/// A mode without the number XMage lists it by.
fn unnumbered(mode: &str) -> &str {
    mode.split_once(". ").filter(|m| m.0.parse::<u32>().is_ok()).map_or(mode, |m| m.1)
}

/// Reads the open question, and cards that are only shown with it.
pub fn read(r: &mut Reader, q: &Question) -> R<(Open, Vec<Extra>)> {
    let mut extra = vec![];
    let mut ask = Ask { text: plain(&q.text), min: 1, max: 1, ..Default::default() };
    if let Some(a) = given(r, q, "mage.abilities.Ability")? {
        ask.object = from(r, &a)?;
    }
    // There is no such button. What they may see they are shown.
    ask.text = ask.text.replace(" Use switch hands button to view opponent's hand.", "");
    if ask.object != 0 && ask.text.contains("{this}") {
        ask.text = ask.text.replace("{this}", &r.name(ask.object)?);
    }
    let mut none = Do::No;
    let game = r.game.clone();
    let what = is_what(r, q);
    let form = match what {
        What::Priority => {
            ask.kind = Kind::KIND_PRIORITY.into();
            (ask.min, ask.may_pass) = (0, true);
            let who = acting(r, q)?;
            ask.player = r.id(&who, "getId")?;
            let zone = host::constant(r.vm, "mage.constants.Zone", "ALL")?;
            let list = r.vm.call_str(&who, "getPlayable", &[game.clone(), V::Bool(true), zone, V::Bool(false)])?;
            let mut ways = vec![];
            for a in r.list(&list)? {
                let c = able(r, &a, true)?;
                let source = r.id(&a, "getSourceId")?;
                // What is off the battlefield is known by the whole card, a spell by its own id.
                let spell = r.vm.call_str(&game, "getSpell", &[V::Id(source)])?;
                let there = r.vm.call_str(&game, "getPermanent", &[V::Id(source)])?;
                let say = if !spell.is_null() { r.id(&spell, "getId")? } else if there.is_null() { c.object } else { source };
                ways.push(Way { first: Do::Id(say), ability: Some(r.id(&a, "getId")?), color: None });
                ask.choices.push(c);
            }
            // A name says enough where only one thing can be done with the card.
            for i in 0..ask.choices.len() {
                let c = &ask.choices[i];
                let alone = ask.choices.iter().filter(|x| x.object == c.object).count() == 1;
                if alone && (c.act == Act::ACT_PLAY_LAND || c.act == Act::ACT_CAST) {
                    let name = r.name(c.object)?;
                    let c = &mut ask.choices[i];
                    if c.text == format!("Cast {name}") || c.act == Act::ACT_PLAY_LAND {
                        c.text.clear();
                    }
                }
            }
            specials(r, q, false, &mut ask, &mut ways)?;
            // XMage keeps the state from before for as long as what was done can be undone.
            if r.int(&who, "getStoredBookmark")? != -1 && r.id(&who, "getId")? == q.player {
                ask.choices.push(Choice { act: Act::ACT_TAKE_BACK.into(), text: "Take back".into(), ..Default::default() });
                ways.push(Way::say(Do::Back));
            }
            Form::One(ways)
        }
        What::Pay => {
            ask.kind = Kind::KIND_PAY.into();
            (ask.min, ask.may_pass) = (0, true);
            let (_, by) = q.by.as_ref().ok_or_else(|| r.vm.fatal("nobody pays"))?;
            let (player, paying, unpaid) = (by[0].clone(), by[1].clone(), by[2].clone());
            ask.cost = r.text(&unpaid, "getText")?;
            let mut ways = vec![];
            let floating = host::call_static(r.vm, "convoke.Look", "floating", &[player.clone(), paying.clone(), unpaid.clone(), game.clone()])?;
            for one in r.list(&floating)? {
                let one = r.vm.str(&one)?;
                let (name, many) = one.split_once(' ').unwrap_or((&one, "1"));
                let symbol = match name { "WHITE" => "{W}", "BLUE" => "{U}", "BLACK" => "{B}", "RED" => "{R}", "GREEN" => "{G}", _ => "{C}" };
                ask.choices.push(Choice { act: Act::ACT_MANA.into(), text: symbol.into(), max: many.parse().unwrap_or(1), ..Default::default() });
                ways.push(Way::say(Do::Mana(intern(name))));
            }
            let sources = host::call_static(r.vm, "convoke.Look", "sources", &[player, paying.clone(), unpaid.clone(), game.clone()])?;
            for a in r.list(&sources)? {
                let source = r.id(&a, "getSourceId")?;
                let way = Way { first: Do::Id(source), ability: Some(r.id(&a, "getId")?), color: None };
                let mut c = able(r, &a, false)?;
                if let V::Int(n @ 2..) = host::call_static(r.vm, "convoke.Look", "often", &[a.clone(), unpaid.clone(), game.clone()])? {
                    c.max = n;
                }
                let colors = host::call_static(r.vm, "convoke.Look", "colors", &[a, unpaid.clone(), game.clone()])?;
                let colors = r.vm.str(&colors)?;
                if colors.is_empty() {
                    ways.push(way.clone());
                    ask.choices.push(c.clone());
                }
                for color in colors.chars() {
                    ways.push(Way { color: Some(color), ..way.clone() });
                    ask.choices.push(Choice { text: format!("{{{color}}}: {}", c.text), ..c.clone() });
                }
            }
            specials(r, q, true, &mut ask, &mut ways)?;
            ask.max = ask.choices.iter().map(|c| c.max.max(1)).fold(0, i32::saturating_add);
            Form::Pay(ways, r.id(&paying, "getId")?)
        }
        What::Attack | What::Block => {
            let block = what == What::Block;
            ask.kind = if block { Kind::KIND_BLOCK } else { Kind::KIND_ATTACK }.into();
            (ask.min, ask.may_pass) = (0, true);
            let now = fights(r, block)?;
            let can = option(r.vm, q, if block { "possibleBlockers" } else { "possibleAttackers" })?;
            let mut all = r.ids(&can)?;
            let who = q.player;
            for (a, _) in &now {
                if !all.contains(a) && (!block || controlled(r, *a, who)?) {
                    all.push(*a);
                }
            }
            let state = r.get(&game, "getState")?;
            let combat = r.get(&state, "getCombat")?;
            let mut whom = vec![];
            let forced = if block {
                let groups = r.get(&combat, "getGroups")?;
                for g in r.list(&groups)? {
                    let attackers = r.get(&g, "getAttackers")?;
                    whom.extend(r.ids(&attackers)?.first().map(|a| (*a, g.clone())));
                }
                vec![]
            } else {
                let set = r.get(&combat, "getDefenders")?;
                whom.extend(r.ids(&set)?.into_iter().map(|d| (d, V::Null)));
                let map = r.get(&combat, "getCreaturesForcedToAttack")?;
                r.map(&map)?
            };
            let mut list = vec![];
            for a in all {
                let it = r.vm.call_str(&game, "getPermanent", &[V::Id(a)])?;
                if it.is_null() {
                    continue;
                }
                let must = match forced.iter().find(|f| matches!(f.0, V::Id(n) if n == a)) {
                    Some(f) => r.ids(&f.1)?,
                    None => vec![],
                };
                let mut to = vec![];
                for (d, group) in &whom {
                    let can = if block {
                        r.vm.call_str(group, "canBlock", &[it.clone(), game.clone()])?.truthy()
                    } else if must.is_empty() {
                        r.vm.call_str(&it, "canAttack", &[V::Id(*d), game.clone()])?.truthy()
                    } else {
                        must.contains(d)
                    };
                    if can || now.contains(&(a, *d)) {
                        to.push(*d);
                    }
                }
                if to.is_empty() {
                    continue;
                }
                let mut c = Choice { object: r.main(a)?, chosen: now.iter().any(|n| n.0 == a), ..Default::default() };
                for d in &to {
                    c.to.push(r.main(*d)?);
                }
                ask.choices.push(c);
                list.push((a, to));
            }
            ask.max = list.iter().map(|l| if block { l.1.len() } else { 1 }).sum::<usize>() as i32;
            Form::Fight(list, block)
        }
        What::Order => {
            ask.kind = Kind::KIND_ORDER.into();
            ask.object = 0;
            let mut ids = vec![];
            for a in r.list(&q.args[2])? {
                let mut c = able(r, &a, false)?;
                c.act = Default::default();
                ask.choices.push(c);
                ids.push(r.id(&a, "getId")?);
            }
            (ask.min, ask.max) = (ids.len() as i32, ids.len() as i32);
            Form::Order(ids)
        }
        What::Target | What::Attacked | What::Blocked => {
            ask.kind = Kind::KIND_CHOOSE.into();
            ask.text = uncounted(&ask.text);
            let from_cards = option(r.vm, q, "possibleTargets")?;
            let mut ids = vec![];
            let mut shown = vec![];
            for x in r.list(&q.args[2])? {
                match x {
                    V::Id(n) => ids.push(n),
                    x => shown.push(x),
                }
            }
            let is_cards = r.vm.prog.find_str("mage.cards.Cards").map(|c| r.vm.is_a(&q.args[2], c)).transpose()?.unwrap_or(false);
            if is_cards {
                let cards = r.now(&q.args[2], "getCards")?;
                shown = r.list(&cards)?;
                ids = r.ids(&from_cards)?;
            } else if !shown.is_empty() {
                ids = shown.iter().map(|x| r.id(x, "getId")).collect::<R<_>>()?;
            } else if !from_cards.is_null() {
                ids = r.ids(&from_cards)?;
            }
            let chosen = option(r.vm, q, "chosenTargets")?;
            let chosen = r.ids(&chosen)?;
            ids.extend(chosen.iter().filter(|c| !ids.contains(c)).copied().collect::<Vec<_>>());
            let mut must = q.args.get(3).is_some_and(V::truthy);
            if let Some(t) = given(r, q, "mage.target.Target")? {
                ask.min = r.int(&t, "getMinNumberOfTargets")?;
                ask.max = r.int(&t, "getMaxNumberOfTargets")?;
                if !chosen.is_empty() {
                    // Whether it has to be, as it was before there was enough.
                    must = if r.is(&t, "isRequiredExplicitlySet")? {
                        r.is(&t, "isRequired")?
                    } else {
                        let source = match given(r, q, "mage.abilities.Ability")? {
                            Some(a) => r.get(&a, "getSourceId")?,
                            None => V::Null,
                        };
                        r.vm.call_str(&t, "isRequired", &[source, game.clone()])?.truthy()
                    };
                }
            }
            let n = ids.len() as i32;
            ask.max = ask.max.clamp(1.min(n), n);
            ask.min = ask.min.clamp(0, ask.max);
            ask.may_pass = !must || ask.min == 0;
            // Cards that lie where nobody looks are shown with the question.
            let mut hidden = false;
            if shown.is_empty() {
                for id in &ids {
                    let card = r.vm.call_str(&game, "getCard", &[V::Id(*id)])?;
                    if !card.is_null() && unseen(r, &card, q.player)? {
                        shown.push(card);
                    }
                }
                hidden = !shown.is_empty();
            } else {
                for c in &shown {
                    hidden = hidden || unseen(r, c, q.player)?;
                }
            }
            // Whoever has an Opposition Agent is asked in their own name, but the search is the other's.
            if let (Some(c), Some(a)) = (shown.first(), given(r, q, "mage.abilities.Ability")?) {
                let whose = r.id(c, "getOwnerId")?;
                if whose != q.player && r.zone_of(c)? == Zone::ZONE_LIBRARY && r.id(&a, "getControllerId")? == whose && under(r, q.player, whose)? {
                    ask.player = whose;
                }
            }
            if hidden {
                ids = by_name(r, ids, q.player)?;
                extra.push(Extra { title: ask.text.lines().next().unwrap_or("").into(), cards: shown });
            }
            for id in &ids {
                ask.choices.push(Choice { object: r.main(*id)?, chosen: chosen.contains(id), ..Default::default() });
            }
            Form::Targets(ids)
        }
        What::Ability => {
            ask.kind = Kind::KIND_CHOOSE.into();
            ask.may_pass = true;
            let mut ways = vec![];
            for a in r.list(q.args.last().unwrap())? {
                ways.push(Way::say(Do::Id(r.id(&a, "getId")?)));
                ask.choices.push(able(r, &a, false)?);
            }
            Form::One(ways)
        }
        What::Mode => {
            ask.kind = Kind::KIND_CHOOSE.into();
            let (done, cancel) = (uuid_parse(DONE).unwrap_or(0), uuid_parse(CANCEL).unwrap_or(0));
            let mut ids = vec![];
            let mut can_end = false;
            for (id, text) in r.map(&q.args[2].clone())? {
                let V::Id(id) = id else { continue };
                if id == done || id == cancel {
                    can_end |= id == done;
                    continue;
                }
                ids.push(id);
                ask.choices.push(Choice { text: unnumbered(&plain(&r.vm.str(&text)?)).into(), ..Default::default() });
            }
            let mut of = 0;
            if let (Some(m), Some(a)) = (given(r, q, "mage.abilities.Modes")?, given(r, q, "mage.abilities.Ability")?) {
                of = r.id(&a, "getId")?;
                let selected = r.get(&m, "getSelectedModes")?;
                let selected = r.list(&selected)?.len() as i32;
                // Modes that are chosen are not in the list any more.
                if selected == 0 {
                    ask.text = uncounted(&ask.text);
                }
                let most = r.vm.call_str(&m, "getMaxModes", &[game.clone(), a.clone()])?;
                (ask.min, ask.max) = (r.int(&m, "getMinModes")? - selected, r.vm.int(&most)? - selected);
                let paws = r.int(&m, "getMaxPawPrints")?;
                if paws > 0 {
                    (ask.min, ask.max) = (0, paws);
                }
                if r.is(&m, "isMayChooseSameModeMoreThanOnce")? {
                    let most = ask.max;
                    ask.choices.iter_mut().for_each(|c| c.max = most);
                } else {
                    ask.max = ask.max.min(ids.len() as i32);
                }
                ask.min = ask.min.clamp(if can_end { 0 } else { 1 }, ask.max.max(1));
                ask.max = ask.max.max(1);
                ask.may_pass = can_end || !r.is(&a, "isTriggeredAbility")?;
            }
            none = Do::Id(if can_end { done } else { cancel });
            Form::Modes(ids, of)
        }
        What::Word => {
            let c = q.args[1].clone();
            ask.text = plain(&r.text(&c, "getMessage")?);
            let more = r.text(&c, "getSubMessage")?;
            if !more.is_empty() {
                ask.text = format!("{}\n{}", ask.text, plain(&more));
            }
            ask.may_pass = !r.is(&c, "isRequired")?;
            none = Do::Text(None);
            let words: Vec<(String, String)> = if r.is(&c, "isKeyChoice")? {
                let m = r.get(&c, "getKeyChoices")?;
                r.map(&m)?.iter().map(|(k, v)| Ok((r.vm.str(k)?, r.vm.str(v)?))).collect::<R<_>>()?
            } else {
                let l = r.get(&c, "getChoices")?;
                r.list(&l)?.iter().map(|x| r.vm.str(x).map(|t| (t.clone(), t))).collect::<R<_>>()?
            };
            if words.len() > MANY {
                ask.kind = Kind::KIND_WORD.into();
                Form::Word(words.into_iter().map(|(k, t)| (k, plain(&t))).collect())
            } else {
                ask.kind = Kind::KIND_CHOOSE.into();
                for (_, t) in &words {
                    let object = named(r, t)?;
                    ask.choices.push(Choice { object, text: plain(t), ..Default::default() });
                }
                Form::One(words.into_iter().map(|(k, _)| Way::say(Do::Text(Some(k)))).collect())
            }
        }
        What::Pile => {
            ask.kind = Kind::KIND_CHOOSE.into();
            for (i, pile) in q.args[2..4].iter().enumerate() {
                let cards = r.list(pile)?;
                let mut c = Choice { text: format!("Pile {}", i + 1), ..Default::default() };
                for x in &cards {
                    let id = r.id(x, "getId")?;
                    c.pile.push(r.main(id)?);
                }
                ask.choices.push(c);
                extra.push(Extra { title: format!("Pile {}", i + 1), cards });
            }
            Form::One(vec![Way::say(Do::Yes), Way::say(Do::No)])
        }
        What::Number => {
            ask.kind = Kind::KIND_NUMBER.into();
            (ask.min, ask.max) = (r.vm.int(&q.args[2])?, r.vm.int(&q.args[3])?);
            Form::Number
        }
        What::Split => {
            ask.kind = Kind::KIND_SPLIT.into();
            for (name, at) in [("title", 0), ("header", 1)] {
                let t = option(r.vm, q, name)?;
                if let V::Str(t) = t {
                    let t = plain(&t);
                    ask.text = if at == 0 || ask.text.is_empty() { t } else { format!("{}\n{t}", ask.text) };
                }
            }
            (ask.min, ask.max) = (r.vm.int(&q.args[2])?, r.vm.int(&q.args[3])?);
            ask.may_pass = option(r.vm, q, "canCancel")?.truthy();
            for m in r.list(&q.args[1])? {
                let text = r.vm.field_str(&m, "message")?;
                let text = r.vm.str(&text)?;
                let mut c = Choice { object: named(r, &text)?, text: plain(&text), ..Default::default() };
                for (name, to) in [("min", &mut c.min), ("max", &mut c.max), ("defaultValue", &mut c.number)] {
                    let n = r.vm.field_str(&m, name)?;
                    *to = r.vm.int(&n)?;
                }
                ask.choices.push(c);
            }
            // What there is to say if somebody says nothing has to fit.
            let mut left = ask.choices.iter().fold(ask.min, |n, c| n.saturating_sub(c.number));
            for c in &mut ask.choices {
                let more = left.clamp(0, c.max.saturating_sub(c.number).max(0));
                c.number += more;
                left -= more;
            }
            Form::Split
        }
        What::Ask | What::Else => {
            ask.kind = Kind::KIND_CHOOSE.into();
            for (name, act) in [("UI.left.btn.text", Act::ACT_YES), ("UI.right.btn.text", Act::ACT_NO)] {
                let t = option(r.vm, q, name)?;
                let text = if let V::Str(t) = t { plain(&t) } else if act == Act::ACT_YES { "Yes".into() } else { "No".into() };
                ask.choices.push(Choice { act: act.into(), text, ..Default::default() });
            }
            Form::One(vec![Way::say(Do::Yes), Way::say(Do::No)])
        }
    };
    ask.choices.iter_mut().zip(1..).for_each(|(c, i)| c.id = i);
    Ok((Open { ask, form, none }, extra))
}
/// A question nothing is known about but its words.
pub fn odd(q: &Question) -> Open {
    let choice = |id, act: Act, text: &str| Choice { id, act: act.into(), text: text.into(), ..Default::default() };
    let choices = vec![choice(1, Act::ACT_YES, "Yes"), choice(2, Act::ACT_NO, "No")];
    let ask = Ask { kind: Kind::KIND_CHOOSE.into(), text: plain(&q.text), min: 1, max: 1, choices, ..Default::default() };
    Open { ask, form: Form::One(vec![Way::say(Do::Yes), Way::say(Do::No)]), none: Do::No }
}
/// Whoever has priority, if the one asked plays this turn for them.
fn acting(r: &mut Reader, q: &Question) -> R<V> {
    let game = r.game.clone();
    let state = r.get(&game, "getState")?;
    let who = r.id(&state, "getPriorityPlayerId")?;
    let asked = r.vm.call_str(&game, "getPlayer", &[V::Id(q.player)])?;
    if who != 0 && who != q.player && under(r, q.player, who)? { r.vm.call_str(&game, "getPlayer", &[V::Id(who)]) } else { Ok(asked) }
}
/// Whether the first of two players decides for the second just now.
fn under(r: &mut Reader, first: u32, second: u32) -> R<bool> {
    let game = r.game.clone();
    let first = r.vm.call_str(&game, "getPlayer", &[V::Id(first)])?;
    let theirs = r.get(&first, "getPlayersUnderYourControl")?;
    Ok(r.ids(&theirs)?.contains(&second))
}
fn controlled(r: &mut Reader, permanent: u32, by: u32) -> R<bool> {
    let g = r.game.clone();
    let p = r.vm.call_str(&g, "getPermanent", &[V::Id(permanent)])?;
    Ok(!p.is_null() && r.id(&p, "getControllerId")? == by)
}
/// Whether a player would not see this card without being shown it.
fn unseen(r: &mut Reader, card: &V, player: u32) -> R<bool> {
    let mine = r.id(card, "getOwnerId")? == player;
    Ok(match r.zone_of(card)? {
        Zone::ZONE_LIBRARY => true,
        Zone::ZONE_HAND | Zone::ZONE_OUTSIDE => !mine,
        Zone::ZONE_EXILE => r.now(card, "isFaceDown")?.truthy(),
        _ => false,
    })
}
/// Has what is in another player's hand come last and by name. In the order they are held, the cards
/// would tell which was drawn last.
fn by_name(r: &mut Reader, ids: Vec<u32>, player: u32) -> R<Vec<u32>> {
    let game = r.game.clone();
    let mut all = vec![];
    for id in ids {
        let card = r.vm.call_str(&game, "getCard", &[V::Id(id)])?;
        let theirs = !card.is_null() && r.zone_of(&card)? == Zone::ZONE_HAND && r.id(&card, "getOwnerId")? != player;
        let key = if theirs {
            let mut text = |what| r.get(&card, what).and_then(|v| r.vm.str(&v));
            Some((text("getName")?, text("getExpansionSetCode")?, text("getCardNumber")?))
        } else {
            None
        };
        all.push((key, id));
    }
    all.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(all.into_iter().map(|x| x.1).collect())
}
/// Actions that belong to no card, such as paying with delve.
fn specials(r: &mut Reader, q: &Question, paying: bool, ask: &mut Ask, ways: &mut Vec<Way>) -> R<()> {
    let state = r.get(&r.game.clone(), "getState")?;
    let all = r.get(&state, "getSpecialActions")?;
    let mine = r.vm.call_str(&all, "getControlledBy", &[V::Id(q.player), V::Bool(paying)])?;
    for (id, a) in r.map(&mine)? {
        let V::Id(id) = id else { continue };
        let mut c = able(r, &a, false)?;
        c.act = Act::ACT_SPECIAL.into();
        ask.choices.push(c);
        ways.push(Way { first: Do::Text(Some("special".into())), ability: Some(id), color: None });
    }
    Ok(())
}
/// Gives a name to whatever can be chosen but is not on the table for these eyes.
pub fn name_unseen(r: &mut Reader, open: &mut Open, seen: impl Fn(u32) -> bool) -> R<()> {
    for c in open.ask.choices.iter_mut().filter(|c| c.text.is_empty() && !seen(c.object)) {
        c.text = r.name(c.object)?;
    }
    Ok(())
}

impl Open {
    /// What to do for these picks: something to say at once or something to want, and what remains
    /// to be done after. `sent` is the question as the player got it, whose numbers are their own.
    pub fn take(&self, sent: &Ask, picks: &[Pick]) -> Result<Said, String> {
        let ask = &self.ask;
        if picks.is_empty() && !matches!(self.form, Form::Fight(..)) {
            if ask.may_pass {
                return Ok((Some(self.none.clone()), None));
            } else if !matches!(self.form, Form::Split) {
                return Err("something has to be picked".into());
            }
        }
        if picks.len() > 2000 {
            return Err("too many picks".into());
        }
        // Which choice each pick is of, counted from 0.
        let which = || {
            let mut out: Vec<usize> = vec![];
            for p in picks {
                let i = (p.choice as usize).wrapping_sub(1);
                let c = ask.choices.get(i).ok_or_else(|| format!("there is no choice {}", p.choice))?;
                let often = out.iter().filter(|o| **o == i).count() as i32;
                if often >= c.max.max(1) {
                    return Err(format!("choice {} is picked too often", p.choice));
                }
                out.push(i);
            }
            let n = out.len() as i32;
            if n < ask.min || n > ask.max.max(1) {
                return Err(format!("{n} picked, and it has to be from {} to {}", ask.min, ask.max));
            }
            Ok(out)
        };
        Ok(match &self.form {
            Form::One(ways) => {
                let [i] = which()?[..] else { return Err("only one can be picked".into()) };
                (Some(ways[i].first.clone()), ways[i].goal())
            }
            Form::Pay(ways, toward) => {
                let mut left: VecDeque<Way> = which()?.into_iter().map(|i| ways[i].clone()).collect();
                let first = left.pop_front().unwrap();
                left.push_front(first.clone());
                (Some(first.first), Some(Goal::Pay(left, *toward)))
            }
            Form::Fight(list, block) => {
                let mut want: Vec<(u32, u32)> = vec![];
                for p in picks {
                    let i = (p.choice as usize).wrapping_sub(1);
                    let (Some((who, to)), Some(c)) = (list.get(i), sent.choices.get(i)) else { return Err(format!("there is no choice {}", p.choice)) };
                    let at = if p.to == 0 && to.len() == 1 { Some(0) } else { c.to.iter().position(|t| *t == p.to) };
                    let Some(at) = at else { return Err(format!("choice {} cannot be picked with {}", p.choice, p.to)) };
                    let pair = (*who, to[at]);
                    if want.contains(&pair) || !block && want.iter().any(|w| w.0 == *who) {
                        return Err(format!("choice {} is picked twice", p.choice));
                    }
                    want.push(pair);
                }
                (None, Some(Goal::Fight { want, tried: vec![], now: None, block: *block }))
            }
            Form::Targets(ids) => (None, Some(Goal::Targets { want: which()?.into_iter().map(|i| ids[i]).collect(), said: vec![], of: None })),
            Form::Order(ids) => (None, Some(Goal::Order(which()?.into_iter().map(|i| ids[i]).collect()))),
            Form::Modes(ids, of) => (None, Some(Goal::Modes(which()?.into_iter().map(|i| ids[i]).collect(), *of))),
            Form::Number => {
                let [p] = picks else { return Err("one number is wanted".into()) };
                if p.number < ask.min || p.number > ask.max {
                    return Err(format!("{} is not from {} to {}", p.number, ask.min, ask.max));
                }
                (Some(Do::Int(p.number)), None)
            }
            Form::Split => {
                let mut all: Vec<i32> = ask.choices.iter().map(|c| c.number).collect();
                let mut said = vec![false; all.len()];
                for p in picks {
                    let i = (p.choice as usize).wrapping_sub(1);
                    let Some(c) = ask.choices.get(i) else { return Err(format!("there is no choice {}", p.choice)) };
                    if p.number < c.min || p.number > c.max || std::mem::replace(&mut said[i], true) {
                        return Err(format!("choice {} takes one number from {} to {}", p.choice, c.min, c.max));
                    }
                    all[i] = p.number;
                }
                let sum: i64 = all.iter().map(|n| *n as i64).sum();
                if sum < ask.min as i64 || sum > ask.max as i64 {
                    return Err(format!("that makes {sum}, and it has to be from {} to {}", ask.min, ask.max));
                }
                let all: Vec<String> = all.iter().map(i32::to_string).collect();
                (Some(Do::Text(Some(all.join(" ")))), None)
            }
            Form::Word(words) => {
                let [p] = picks else { return Err("one word is wanted".into()) };
                let w = p.text.trim();
                let low = w.to_lowercase();
                // XMage notes beside some words where they are on the table: "Goblin (opponent)".
                let mut noted = words.iter().filter(|x| x.1.ends_with(')') && x.1.to_lowercase().rsplit_once(" (").is_some_and(|x| x.0 == low));
                let found = words.iter().find(|x| x.1 == w).or_else(|| words.iter().find(|x| x.1.to_lowercase() == low));
                let found = found.or_else(|| noted.next().filter(|_| noted.next().is_none()));
                let (key, _) = found.ok_or_else(|| format!("{:?} cannot be chosen", w.chars().take(LONG).collect::<String>()))?;
                (Some(Do::Text(Some(key.clone()))), None)
            }
        })
    }
}
/// No word that can be chosen is as long as this, so no more is read of one that cannot.
const LONG: usize = 200;
/// How many letters have to be put in, left out or changed to make one word the other.
fn apart(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut before = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.iter().enumerate() {
            let change = before + (x != *y) as usize;
            before = row[j + 1];
            row[j + 1] = change.min(before + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}
impl Open {
    /// If a word is wanted, some that can be chosen: those most like what was said, or the first.
    pub fn words_like(&self, picks: &[Pick]) -> Vec<String> {
        let Form::Word(all) = &self.form else { return vec![] };
        let said = picks.first().map_or(String::new(), |p| p.text.trim().chars().take(LONG).collect::<String>().to_lowercase());
        let like = |w: &str| {
            let w = w.to_lowercase();
            if w.starts_with(&said) { 0 } else if w.contains(&said) { 1 } else { 2 }
        };
        let mut found: Vec<(u32, &String)> = all.iter().map(|w| (like(&w.1), &w.1)).collect();
        found.sort_by_key(|w| w.0);
        if found.first().is_some_and(|w| w.0 == 2) {
            // Nothing has that in it, so it is misspelled: those that are nearly that, if any are.
            let long = said.chars().count();
            let most = (long / 3).max(2);
            // Every letter it is longer or shorter by is one that has to be put in or left out.
            let near = all.iter().filter(|w| w.1.chars().count().abs_diff(long) <= most);
            let mut near: Vec<(usize, &String)> = near.map(|w| (apart(&w.1.to_lowercase(), &said), &w.1)).collect();
            near.retain(|w| w.0 <= most);
            near.sort_by_key(|w| w.0);
            if !near.is_empty() {
                return near.into_iter().take(8).map(|w| w.1.clone()).collect();
            }
        }
        let best = found.first().map_or(0, |w| w.0.max(1));
        found.into_iter().filter(|w| w.0 <= best).take(20).map(|w| w.1.clone()).collect()
    }
    /// Whether this answer is one of those that picks can come to. For checking against recorded games.
    pub fn offers(&self, d: &Do) -> bool {
        let pass = matches!(d, Do::Yes | Do::No | Do::Int(_) | Do::Text(None)) && self.ask.may_pass;
        pass || *d == self.none || match (&self.form, d) {
            (Form::One(ways) | Form::Pay(ways, _), d) => ways.iter().any(|w| w.first == *d),
            (Form::Fight(list, _), Do::Id(n)) => list.iter().any(|l| l.0 == *n),
            (Form::Targets(ids) | Form::Order(ids) | Form::Modes(ids, _), Do::Id(n)) => ids.contains(n),
            // Enough has been chosen.
            (Form::Targets(_), Do::Yes | Do::No) => self.ask.choices.iter().filter(|c| c.chosen).count() as i32 >= self.ask.min,
            (Form::Number, Do::Int(n)) => (self.ask.min..=self.ask.max).contains(n),
            (Form::Split, Do::Text(Some(t))) => t.split_whitespace().count() == self.ask.choices.len(),
            (Form::Word(all), Do::Text(Some(t))) => all.iter().any(|w| w.0 == *t),
            _ => false,
        }
    }
}
/// The target a question is about, to know it again.
pub fn target(r: &mut Reader, q: &Question) -> R<Option<V>> {
    given(r, q, "mage.target.Target")
}

impl Goal {
    pub fn no_attack() -> Goal {
        Goal::Fight { want: vec![], tried: vec![], now: None, block: false }
    }
    pub fn next(&mut self, r: &mut Reader, q: &Question) -> R<Next> {
        let what = is_what(r, q);
        // Whatever led here is done once a player may do something new.
        if what == What::Priority {
            return Ok(Next::Over);
        }
        match self {
            Goal::Ability { id, color } => match what {
                What::Ability => {
                    let Some(want) = id.take() else { return Ok(Next::Over) };
                    for a in r.list(q.args.last().unwrap())? {
                        if r.id(&a, "getId")? == want {
                            return Ok(Next::Say(Do::Id(want)));
                        }
                    }
                    Ok(Next::Over)
                }
                What::Word => {
                    let c = q.args[1].clone();
                    let Some(color) = color.take() else { return Ok(Next::Over) };
                    let name = match color {
                        'W' => "White",
                        'U' => "Blue",
                        'B' => "Black",
                        'R' => "Red",
                        _ => "Green",
                    };
                    let all = r.get(&c, "getChoices")?;
                    let there = r.is(&c, "isManaColorChoice")? && r.list(&all)?.iter().any(|x| matches!(x, V::Str(t) if &**t == name));
                    Ok(if there { Next::Say(Do::Text(Some(name.into()))) } else { Next::Over })
                }
                // XMage asks whether to look at a card that lies face down, before it is played.
                What::Ask if q.text.starts_with(ours::LOOK_AT) && id.is_some() => Ok(Next::Say(Do::No)),
                _ => Ok(Next::Over),
            },
            Goal::Fight { want, tried, now, block } => {
                let main = if *block { What::Block } else { What::Attack };
                if what == if *block { What::Blocked } else { What::Attacked } {
                    return Ok(match now.take() {
                        Some((_, to)) if r.ids(&q.args[2])?.contains(&to) => Next::Say(Do::Id(to)),
                        _ => Next::Over,
                    });
                }
                if what != main {
                    // Paying to attack, for example.
                    return Ok(if q.kind.str() == "select" { Next::Over } else { Next::Wait });
                }
                let mut there = fights(r, *block)?;
                if *block {
                    let mut mine = vec![];
                    for x in there {
                        if controlled(r, x.0, q.player)? {
                            mine.push(x);
                        }
                    }
                    there = mine;
                }
                let back = there.iter().find(|x| !want.contains(x)).map(|x| (x.0, x.1, true));
                let next = back.or_else(|| want.iter().find(|x| !there.contains(x)).map(|x| (x.0, x.1, false)));
                let Some(next) = next else {
                    // It is all as wanted. If that is not allowed, the player hears why and is asked again.
                    let end = tried.contains(&(0, 0, false));
                    tried.push((0, 0, false));
                    return Ok(if end { Next::Over } else { Next::Say(Do::Yes) });
                };
                if tried.contains(&next) {
                    return Ok(Next::Over);
                }
                tried.push(next);
                *now = Some((next.0, next.1));
                Ok(Next::Say(Do::Id(next.0)))
            }
            Goal::Targets { want, said, of } => {
                // Whom to attack is asked by itself too, for a creature that has to attack.
                if !matches!(what, What::Target | What::Attacked | What::Blocked) {
                    return Ok(Next::Over);
                }
                let t = target(r, q)?;
                let same = match (&t, &*of) {
                    (Some(a), Some(b)) => crate::vm::run::same(a, b),
                    _ => said.is_empty(),
                };
                if !same {
                    return Ok(Next::Over);
                }
                *of = t;
                let chosen = option(r.vm, q, "chosenTargets")?;
                let chosen = r.ids(&chosen)?;
                let off = chosen.iter().find(|c| !want.contains(c));
                let next = off.or_else(|| want.iter().find(|w| !chosen.contains(w))).copied();
                match next {
                    None => Ok(Next::Say(Do::Yes)),
                    // It did not help, or cannot be chosen any more now that others are.
                    Some(n) if said.contains(&n) => Ok(Next::Over),
                    Some(n) => {
                        said.push(n);
                        Ok(Next::Say(Do::Id(n)))
                    }
                }
            }
            Goal::Order(left) => {
                if what != What::Order {
                    return Ok(Next::Wait);
                }
                let Some(n) = left.pop_front() else { return Ok(Next::Over) };
                for a in r.list(&q.args[2])? {
                    if r.id(&a, "getId")? == n {
                        return Ok(Next::Say(Do::Id(n)));
                    }
                }
                Ok(Next::Over)
            }
            Goal::Modes(left, of) => {
                if what != What::Mode {
                    return Ok(Next::Over);
                }
                let same = match given(r, q, "mage.abilities.Ability")? {
                    Some(a) => r.id(&a, "getId")? == *of,
                    None => *of == 0,
                };
                let offered: Vec<u32> = r.map(&q.args[2].clone())?.into_iter().filter_map(|x| if let V::Id(n) = x.0 { Some(n) } else { None }).collect();
                let next = left.pop_front().or(uuid_parse(DONE)).filter(|n| same && offered.contains(n));
                Ok(next.map_or(Next::Over, |n| Next::Say(Do::Id(n))))
            }
            Goal::Pay(left, toward) => {
                // The first is what was said already, and may need more said about it.
                if let Some(mut about) = left.front().filter(|_| matches!(what, What::Ability | What::Word | What::Ask)).and_then(Way::goal) {
                    if let Next::Say(d) = about.next(r, q)? {
                        if let Goal::Ability { id, color } = about {
                            let w = left.front_mut().unwrap();
                            (w.ability, w.color) = (id, color);
                        }
                        return Ok(Next::Say(d));
                    }
                }
                if what != What::Pay {
                    return Ok(Next::Wait);
                }
                let paying = match q.by.as_ref().and_then(|b| b.1.get(1)).cloned() {
                    Some(a) => r.id(&a, "getId")?,
                    None => 0,
                };
                if paying != *toward {
                    // For something used to pay with. The rest can wait.
                    return Ok(Next::Wait);
                }
                left.pop_front();
                if left.is_empty() {
                    return Ok(Next::Over);
                }
                // What was picked for something that is paid already is no use any more.
                let (Open { form: Form::Pay(now, _), .. }, _) = read(r, q)? else { return Ok(Next::Over) };
                let helps = |w: &Way| now.iter().any(|x| x.first == w.first && (x.color == w.color || x.color.is_none() || w.color.is_none()));
                while left.front().is_some_and(|w| !helps(w)) {
                    left.pop_front();
                }
                Ok(left.front().map_or(Next::Over, |w| Next::Say(w.first.clone())))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(form: Form, n: usize, min: i32, max: i32, may_pass: bool) -> Open {
        let choices = (0..n).map(|_| Choice::default()).collect();
        Open { ask: Ask { choices, min, max, may_pass, ..Default::default() }, form, none: Do::No }
    }
    fn pick(n: &[u32]) -> Vec<Pick> {
        n.iter().map(|c| Pick { choice: *c, ..Default::default() }).collect()
    }
    fn number(choice: u32, number: i32) -> Pick {
        Pick { choice, number, ..Default::default() }
    }

    #[test]
    fn one_thing_is_picked_of_those_there_are() {
        let o = open(Form::One(vec![Way::say(Do::Id(5)), Way { first: Do::Id(6), ability: Some(9), color: None }]), 2, 1, 1, false);
        let take = |p: &[Pick]| o.take(&o.ask, p);
        assert!(matches!(take(&pick(&[1])), Ok((Some(Do::Id(5)), None))));
        assert!(matches!(take(&pick(&[2])), Ok((Some(Do::Id(6)), Some(Goal::Ability { id: Some(9), color: None })))));
        for no in [&[][..], &[0], &[3], &[u32::MAX], &[1, 1], &[1, 2]] {
            assert!(take(&pick(no)).is_err(), "{no:?}");
        }
        let o = open(Form::One(vec![Way::say(Do::Id(5))]), 1, 0, 1, true);
        assert!(matches!(o.take(&o.ask, &[]), Ok((Some(Do::No), None))));
    }

    #[test]
    fn a_question_says_nothing_twice() {
        assert_eq!(uncounted("Select permanent (selected 0 of 2)"), "Select permanent");
        assert_eq!(uncounted("Choose mode (selected 0 of 1, min 1)\nCharm"), "Choose mode\nCharm");
        assert_eq!(uncounted("Select lands (selected 3) (to untap)"), "Select lands (to untap)");
        for as_it_is in ["Choose mode (selected 0 of 5 {P})", "Select a card", "Odd (selected 1"] {
            assert_eq!(uncounted(as_it_is), as_it_is);
        }
        assert_eq!(unnumbered("2. Draw a card."), "Draw a card.");
        assert_eq!(unnumbered("{P}{P}: Draw a card. Then discard."), "{P}{P}: Draw a card. Then discard.");
    }

    #[test]
    fn as_many_targets_as_are_wanted() {
        let mut o = open(Form::Targets(vec![11, 12, 13]), 3, 2, 3, false);
        let take = |o: &Open, n: &[u32]| o.take(&o.ask, &pick(n)).map(|r| match r.1 {
            Some(Goal::Targets { want, .. }) => want,
            _ => vec![],
        });
        assert_eq!(take(&o, &[3, 1]).unwrap(), [13, 11]);
        assert!(take(&o, &[1]).is_err() && take(&o, &[2, 2]).is_err() && take(&o, &[1, 2, 3, 1]).is_err());
        o.ask.choices[1].max = 2;
        assert_eq!(take(&o, &[2, 2]).unwrap(), [12, 12]);
    }

    #[test]
    fn mana_that_floats_pays_as_often_as_it_is_there() {
        let red = Way::say(Do::Mana(intern("RED")));
        let mut o = open(Form::Pay(vec![red.clone(), Way { first: Do::Id(6), ability: Some(9), color: None }], 1), 2, 0, 3, true);
        o.ask.choices[0].max = 2;
        let take = |n: &[u32]| o.take(&o.ask, &pick(n)).map(|r| match r {
            (Some(first), Some(Goal::Pay(left, _))) => (first, left.into_iter().map(|w| w.first).collect::<Vec<_>>()),
            _ => panic!("nothing to pay with"),
        });
        assert_eq!(take(&[1, 1, 2]).unwrap(), (red.first.clone(), vec![red.first.clone(), red.first.clone(), Do::Id(6)]));
        assert!(take(&[1, 1, 1]).is_err() && take(&[2, 2]).is_err());
    }

    #[test]
    fn a_creature_fights_what_it_can() {
        let mut o = open(Form::Fight(vec![(1, vec![50]), (2, vec![50, 60])], false), 2, 0, 0, true);
        o.ask.choices[0].to = vec![50];
        o.ask.choices[1].to = vec![50, 60];
        let to = |choice, to| Pick { choice, to, ..Default::default() };
        let take = |o: &Open, p: &[Pick]| o.take(&o.ask, p).map(|r| match r.1 {
            Some(Goal::Fight { want, .. }) => want,
            _ => vec![],
        });
        // Whom it attacks need not be said if there is one only.
        assert_eq!(take(&o, &[to(1, 0), to(2, 60)]).unwrap(), [(1, 50), (2, 60)]);
        // Nobody is an answer too, which takes back whoever was chosen. It is no passing.
        assert!(matches!(o.take(&o.ask, &[]), Ok((None, Some(Goal::Fight { want, .. }))) if want.is_empty()));
        assert!(take(&o, &[to(2, 0)]).is_err() && take(&o, &[to(2, 70)]).is_err() && take(&o, &[to(3, 50)]).is_err());
        assert!(take(&o, &[to(2, 50), to(2, 60)]).is_err());
        // One creature may block two.
        o.form = Form::Fight(vec![(1, vec![50]), (2, vec![50, 60])], true);
        assert_eq!(take(&o, &[to(2, 50), to(2, 60)]).unwrap().len(), 2);
        assert!(take(&o, &[to(2, 50), to(2, 50)]).is_err());
    }

    #[test]
    fn numbers_and_words() {
        let o = open(Form::Number, 0, 2, 5, false);
        assert!(matches!(o.take(&o.ask, &[number(0, 5)]), Ok((Some(Do::Int(5)), None))));
        assert!(o.take(&o.ask, &[number(0, 6)]).is_err() && o.take(&o.ask, &[number(0, 2), number(0, 2)]).is_err());

        let mut o = open(Form::Split, 3, 4, 4, false);
        o.ask.choices.iter_mut().for_each(|c| c.max = 4);
        let take = |p: &[Pick]| o.take(&o.ask, p);
        assert!(matches!(take(&[number(3, 3), number(1, 1)]), Ok((Some(Do::Text(Some(t))), None)) if t == "1 0 3"));
        assert!(take(&[number(1, 3)]).is_err() && take(&[number(1, 5)]).is_err() && take(&[number(1, 2), number(1, 2)]).is_err());
        // What is not said is as it was offered.
        o.ask.choices[1].number = 2;
        assert!(matches!(o.take(&o.ask, &[number(3, 2)]), Ok((Some(Do::Text(Some(t))), None)) if t == "0 2 2"));
        assert!(o.take(&o.ask, &[]).is_err());
        o.ask.choices.iter_mut().for_each(|c| c.max = i32::MAX);
        // Together they are far too many, though not once they have gone round.
        assert!(o.take(&o.ask, &[number(1, i32::MAX), number(2, i32::MAX), number(3, 6)]).is_err());

        let noted = open(Form::Word(["Goblin (opponent)", "Elf", "Bear (yours)", "Bear (opponent)"].map(|w| (w.into(), w.into())).into()), 0, 0, 0, false);
        let say = |t: &str| noted.take(&noted.ask, &[Pick { text: t.into(), ..Default::default() }]).map(|r| r.0);
        assert!(matches!(say("goblin"), Ok(Some(Do::Text(Some(w)))) if w == "Goblin (opponent)"));
        assert!(say("Bear").is_err() && say("Bear (yours)").is_ok());
        let o = open(Form::Word(vec![("k1".into(), "Elf".into()), ("k2".into(), "elf".into())]), 0, 0, 0, false);
        let word = |w: &str| o.take(&o.ask, &[Pick { text: w.into(), ..Default::default() }]).map(|r| r.0);
        assert_eq!(word("elf").unwrap(), Some(Do::Text(Some("k2".into()))));
        assert_eq!(word(" ELF ").unwrap(), Some(Do::Text(Some("k1".into()))));
        assert!(word("Goblin").is_err() && word("").is_err());
        let o = open(Form::Word(["Goblin", "Elf", "Hobgoblin", "Shelf"].map(|w| (w.into(), w.into())).into()), 0, 0, 0, false);
        let like = |w: &str| o.words_like(&[Pick { text: w.into(), ..Default::default() }]);
        assert_eq!((like("gob"), like("bgob"), like("Merfolk").len(), like("").len()), (vec!["Goblin".to_string(), "Hobgoblin".into()], vec!["Hobgoblin".into()], 4, 4));
        assert_eq!((like("golbin"), like("elve"), like("Shlef")), (vec!["Goblin".to_string()], vec!["Elf".to_string()], vec!["Shelf".to_string()]));
        // However much is said, only its beginning is read, which is close enough to this one.
        let o = open(Form::Word(vec![("k".into(), "x".repeat(150)), ("l".into(), "Elf".into())]), 0, 0, 0, false);
        let long = "x".repeat(1 << 18);
        assert_eq!(o.words_like(&[Pick { text: long.clone(), ..Default::default() }]), ["x".repeat(150)]);
        assert!(word(&long).unwrap_err().len() < 300);
        assert_eq!((apart("", "elf"), apart("elf", ""), apart("kitten", "sitting"), apart("elf", "elf")), (3, 3, 3, 0));
    }
}
