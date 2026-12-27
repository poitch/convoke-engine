//! What a table is asked to do besides answering questions, tried over the wire one thing at a time:
//! watching, coming back after a lost connection, undoing, skipping, chatting, conceding.
use crate::bots::{table_requests, Bot};
use crate::game::Seat;
use crate::vm::value::Heap;
use crate::wire::Wire;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

type Res<T> = Result<T, String>;

pub fn question(e: &Value) -> bool {
    const TOLD: &[&str] = &["GAME_INIT", "GAME_UPDATE", "GAME_UPDATE_AND_INFORM", "GAME_ERROR", "GAME_OVER", "GAME_INFORM_PERSONAL"];
    e["method"].as_str().is_some_and(|m| m.starts_with("GAME_") && !TOLD.contains(&m))
}
/// A main phase with nothing on the stack.
fn main_phase(e: &Value) -> bool {
    e["data"]["message"].as_str().is_some_and(|m| m.starts_with("Play spells"))
}
pub fn of<'a>(e: &'a Value, k: &str) -> &'a str {
    e[k].as_str().unwrap_or("")
}

struct Tour {
    wire: Wire,
    game: String,
    ids: HashMap<String, String>,
    bots: HashMap<String, Bot>,
    rng: Heap,
    /// What was answered, for when something goes wrong.
    trail: Vec<String>,
}
impl Tour {
    fn send(&mut self, user: &str, kind: &str, value: Value, data: Value) -> Res<()> {
        self.wire.ask(json!({"op": "send", "user": user, "gameId": self.game, "kind": kind, "value": value, "data": data, "playerId": self.ids[user]})).map(|_| ())
    }
    /// Lets the bots play until a question this accepts, which stays open.
    fn until(&mut self, what: &str, secs: u64, mut is: impl FnMut(&Value) -> bool) -> Res<Value> {
        let end = Instant::now() + Duration::from_secs(secs);
        loop {
            let left = end.saturating_duration_since(Instant::now()).as_secs();
            if left == 0 {
                self.trail.iter().rev().take(24).rev().for_each(|l| println!("      {l}"));
                return Err(format!("waited {secs} s for {what}"));
            }
            let e = self.wire.event(what, left.max(1), |e| question(e) || of(e, "method") == "GAME_OVER" || is(e))?;
            if is(&e) {
                return Ok(e);
            }
            if of(&e, "method") == "GAME_OVER" {
                return Err(format!("the game ended before {what}"));
            }
            let user = of(&e, "user").to_string();
            let (kind, v) = self.bots.entry(user.clone()).or_default().answer(of(&e, "method"), &e["data"], &mut self.rng);
            self.trail.push(format!("{} #{} for {user}, turn {}: {} -> {kind} {v}", of(&e, "method"), e["messageId"], e["data"]["gameView"]["turn"], of(&e["data"], "message").chars().take(60).collect::<String>()));
            self.send(&user, kind, v, Value::Null)?;
        }
    }
    fn view(&mut self, user: &str) -> Res<Value> {
        self.wire.ask(json!({"op": "snapshot", "user": user, "gameId": self.game}))
    }
}

/// Whether this player is out of the game.
fn left(view: &Value, who: &str) -> bool {
    view["players"].as_array().into_iter().flatten().any(|p| of(p, "name") == who && p["hasLeft"] == true)
}
/// How many cards a view shows in hands: the viewer's own and any they were let to see.
fn hands(view: &Value) -> usize {
    let size = |v: &Value| v.as_object().map_or(0, |m| m.len());
    size(&view["myHand"]) + ["opponentHands", "watchedHands"].iter().map(|k| view[*k].as_object().map_or(0, |m| m.values().map(size).sum())).sum::<usize>()
}
fn me(view: &Value) -> Value {
    let id = of(view, "myPlayerId");
    view["players"].as_array().and_then(|p| p.iter().find(|p| of(p, "playerId") == id)).cloned().unwrap_or_default()
}
fn tapped(view: &Value) -> usize {
    me(view)["battlefield"].as_object().map_or(0, |b| b.values().filter(|p| p["tapped"] == json!(true)).count())
}
fn pool(view: &Value) -> i64 {
    me(view)["manaPool"].as_object().map_or(0, |p| p.values().filter_map(Value::as_i64).sum())
}

/// Runs through it all, printing each thing as it is found to work. Gives what did not.
pub fn run(addr: &str, seats: &[Seat], seed: u64) -> Vec<String> {
    let mut failed = vec![];
    let mut report = |what: &str, r: Res<String>| {
        match &r {
            Ok(more) => println!("ok    {what}{}{more}", if more.is_empty() { "" } else { ": " }),
            Err(e) => {
                println!("FAIL  {what}: {e}");
                failed.push(format!("{what}: {e}"));
            }
        }
        r.is_ok()
    };
    ranks(addr, seats, seed, &mut report);
    let names: Vec<String> = (0..seats.len()).map(|i| format!("guest_{seed}_{i}")).collect();
    let mut t = match sit(addr, seats, &names, seed) {
        Ok(t) => t,
        Err(e) => {
            report("a table starts", Err(e));
            return failed;
        }
    };
    report("a table starts", Ok(String::new()));

    let r = (|| {
        let e = t.until("a first turn", 20, main_phase)?;
        let hand = hands(&e["data"]["gameView"]);
        if hand == 0 { Err("the player asked is not shown a hand".into()) } else { Ok(e) }
    })();
    let Ok(first) = r else {
        report("a player gets to act", r.map(|_| String::new()));
        return failed;
    };
    let user = of(&first, "user").to_string();
    report("a player gets to act", Ok(String::new()));

    // Someone else, on a connection of their own.
    let mut fan = Wire::open(addr).ok();
    report("someone can watch, and sees no hand", (|| {
        let fan = fan.as_mut().ok_or("no connection")?;
        fan.ask(json!({"op": "login", "user": "fan"}))?;
        fan.ask(json!({"op": "watch", "user": "fan", "gameId": t.game}))?;
        let e = fan.event("a first view", 10, |e| of(e, "user") == "fan" && of(e, "method") == "GAME_INIT")?;
        let v = &e["data"];
        if v["players"].as_array().map_or(0, |p| p.len()) != seats.len() {
            return Err("not every player is in the view".into());
        }
        if hands(v) > 0 { Err("the view shows a hand".into()) } else { Ok(String::new()) }
    })());

    report("a lost connection can be taken up again", (|| {
        t.wire = Wire::open(addr)?;
        for n in &names {
            t.wire.ask(json!({"op": "login", "user": n}))?;
        }
        let s = t.view(&user)?;
        if s["prompt"]["data"]["message"] != first["data"]["message"] {
            return Err(format!("the open question came back as {}", s["prompt"]));
        }
        if hands(&s["view"]) != hands(&first["data"]["gameView"]) {
            return Err("the view came back without the hand".into());
        }
        let log = s["log"].as_array().map_or(0, |l| l.len());
        if log == 0 { Err("the log is empty".into()) } else { Ok(format!("{log} lines of the log")) }
    })());

    report("everyone reads what one says", (|| {
        t.wire.ask(json!({"op": "chat", "user": user, "gameId": t.game, "message": "a < b"}))?;
        t.wire.event("the line", 10, |e| of(e, "method") == "CHATMESSAGE" && e["data"]["message"] == json!("a &lt; b"))?;
        let fan = fan.as_mut().ok_or("no connection")?;
        fan.event("the line, for the watcher", 10, |e| of(e, "user") == "fan" && of(e, "method") == "CHATMESSAGE" && e["data"]["message"] == json!("a &lt; b")).map(|_| String::new())
    })());

    report("mana can be taken back", (|| {
        // Someone in their main phase with a land to tap. The question before has been answered with nothing.
        t.send(&user, "boolean", json!(false), Value::Null)?;
        let mut land = String::new();
        let e = t.until("a land to tap", 40, |e| {
            let Some(can) = e["data"]["gameView"]["canPlayObjects"]["objects"].as_object().filter(|_| main_phase(e)) else { return false };
            let mine = me(&e["data"]["gameView"]);
            // One with nothing else to do, or the next question is which ability.
            let only = |o: &Value| o.as_object().is_some_and(|o| o.values().filter_map(|l| l.as_array()).map(|l| l.len()).sum::<usize>() == 1);
            let found = can.iter().find(|(id, o)| only(o) && o["basicManaAbilities"].as_array().is_some_and(|a| a.len() == 1) && mine["battlefield"][id.as_str()]["cardTypes"].to_string().contains("LAND"));
            land = found.map_or(String::new(), |f| f.0.clone());
            !land.is_empty()
        })?;
        let who = of(&e, "user").to_string();
        let was = (tapped(&e["data"]["gameView"]), pool(&e["data"]["gameView"]));
        t.send(&who, "uuid", json!(land), Value::Null)?;
        let e = t.wire.event("the question after the mana", 10, |e| question(e) && of(e, "user") == who)?;
        let now = (tapped(&e["data"]["gameView"]), pool(&e["data"]["gameView"]));
        if now.1 <= was.1 {
            return Err(format!("tapped and pool went from {was:?} to {now:?}: {}", e["data"]["message"]));
        }
        t.send(&who, "action", json!("UNDO"), Value::Null)?;
        let e = t.wire.event("the question after undoing", 10, |e| question(e) && of(e, "user") == who)?;
        let back = (tapped(&e["data"]["gameView"]), pool(&e["data"]["gameView"]));
        t.send(&who, "boolean", json!(false), Value::Null)?;
        if back == was { Ok(String::new()) } else { Err(format!("tapped and pool were {was:?}, then {now:?}, and after undoing {back:?}")) }
    })());

    report("a player can skip to their next turn", (|| {
        let e = t.until("a main phase", 40, main_phase)?;
        let who = of(&e, "user").to_string();
        let turn = e["data"]["gameView"]["turn"].as_i64().unwrap_or(0);
        t.send(&who, "action", json!("PASS_PRIORITY_UNTIL_MY_NEXT_TURN"), Value::Null)?;
        // Combat and forced choices still ask. Priority does not.
        let e = t.until("their next priority", 45, |e| question(e) && (of(e, "user") == who && of(&e["data"], "message").starts_with("Play ") || left(&e["data"]["gameView"], &who)))?;
        let v = &e["data"]["gameView"];
        if left(v, &who) {
            t.wire.events.push_front(e.clone());
            return Ok(format!("not seen, as {who} lost before that, on turn {}", v["turn"]));
        }
        t.send(&who, "boolean", json!(false), Value::Null)?;
        let on = v["turn"].as_i64().unwrap_or(0);
        if on > turn && of(v, "activePlayerId") == t.ids[&who] { Ok(format!("from turn {turn} to {on}")) } else { Err(format!("asked again on turn {on}, after turn {turn}: {}", e["data"]["message"])) }
    })());

    report("the watcher was kept up to date, and never saw a hand", (|| {
        let fan = fan.as_mut().ok_or("no connection")?;
        fan.ask(json!({"op": "stopWatching", "user": "fan", "gameId": t.game}))?;
        let (mut seen, mut turn) = (0, 0);
        // A connection hears what everyone is sent, as the one from convoke's server has to.
        for e in std::mem::take(&mut fan.events).into_iter().filter(|e| of(e, "user") == "fan") {
            let v = if e["data"]["players"].is_array() { &e["data"] } else { &e["data"]["gameView"] };
            if v.is_object() {
                seen += 1;
                turn = turn.max(v["turn"].as_i64().unwrap_or(0));
                if hands(v) > 0 || question(&e) {
                    return Err(format!("a {} for the watcher shows a hand or asks something", of(&e, "method")));
                }
            }
        }
        if seen < 5 { Err(format!("only {seen} views came")) } else { Ok(format!("{seen} views, to turn {turn}")) }
    })());

    report("the last to stay wins when the others give up", (|| {
        let v = t.view(&names[0])?["view"].take();
        // The first stays, or the last if the first has lost already.
        let stays = if left(&v, &names[0]) { names.len() - 1 } else { 0 };
        for who in names.iter().filter(|n| **n != names[stays]) {
            t.send(who, "action", json!("CONCEDE"), Value::Null)?;
        }
        let e = t.wire.event("the end of the game", 20, |e| of(e, "method") == "GAME_OVER")?;
        let end = of(&e["data"], "message").to_string();
        if end.contains(&names[stays]) { Ok(end) } else { Err(end) }
    })());
    failed
}

/// What only the owner of a table may do, and what only its players may: each is tried by somebody who
/// may not and then by somebody who may.
fn ranks(addr: &str, seats: &[Seat], seed: u64, report: &mut dyn FnMut(&str, Res<String>) -> bool) {
    let names = ["owner", "player", "computer"].map(|n| format!("{n}_{seed}"));
    let (owner, player, stranger) = (&names[0], &names[1], format!("stranger_{seed}"));
    let three: Vec<Seat> = [None, None, Some(1)].into_iter().zip(seats.iter().cycle()).map(|(skill, s)| Seat { skill, ..s.clone() }).collect();
    let (mut create, mut joins) = table_requests(&three, &names, "a closed table");
    create["spectators"] = json!(false);
    let mut wire = None;
    let opened = (|| {
        let mut w = Wire::open(addr)?;
        for u in [owner, player, &stranger] {
            w.ask(json!({"op": "login", "user": u}))?;
        }
        let table = w.ask(create)?["tableId"].clone();
        for j in &mut joins {
            j["tableId"] = table.clone();
        }
        for j in &joins[..2] {
            w.ask(j.clone())?;
        }
        wire = Some(w);
        Ok(table)
    })();
    let table = match opened {
        Ok(t) => t,
        Err(e) => {
            report("a closed table is opened", Err(e));
            return;
        }
    };
    let w = wire.as_mut().unwrap();
    // What it says to one who may not, if it then lets one who may.
    let both = |no: Res<Value>, yes: Res<Value>| match (no, yes) {
        (Err(why), Ok(_)) if why.contains(": only the owner") || why.contains(": Only the owner") || why.contains(": this game is not open") => Ok(why),
        (no, yes) => Err(format!("one who may not hears {no:?}, and one who may {yes:?}")),
    };
    let mut by = joins[2].clone();
    by["user"] = json!(player);
    let (no, yes) = (w.ask(by), w.ask(joins[2].clone()));
    report("only the owner of a table brings a computer", both(no, yes));
    let op = |w: &mut Wire, op: &str, on: (&str, &Value), no: &str, yes: &str| {
        let mut ask = |user: &str| {
            let mut r = json!({"op": op, "user": user, "message": "hello"});
            r[on.0] = on.1.clone();
            w.ask(r)
        };
        let (no, yes) = (ask(no), ask(yes));
        both(no, yes)
    };
    report("only the owner of a table starts its match", op(w, "startMatch", ("tableId", &table), player, owner));
    let begun = w.event("the start of the game", 20, |e| of(e, "method") == "START_GAME" && of(e, "user") == player);
    match begun {
        Ok(e) => {
            let its = ("gameId", &e["data"]["gameId"]);
            report("only its players are shown a closed game", op(w, "snapshot", its, &stranger, player));
            report("only its players talk at one", op(w, "chat", its, &stranger, player));
        }
        Err(e) => {
            report("a closed game begins", Err(e));
        }
    }
    report("only the owner of a table removes it", op(w, "removeTable", ("tableId", &table), player, owner));
}

fn sit(addr: &str, seats: &[Seat], names: &[String], seed: u64) -> Res<Tour> {
    let mut wire = Wire::open(addr)?;
    for n in names {
        wire.ask(json!({"op": "login", "user": n}))?;
    }
    let (create, joins) = table_requests(seats, names, "a tour");
    let table = wire.ask(create)?["tableId"].clone();
    for mut j in joins {
        j["tableId"] = table.clone();
        wire.ask(j)?;
    }
    wire.ask(json!({"op": "startMatch", "user": names[0], "tableId": table}))?;
    let mut ids = HashMap::new();
    let mut game = String::new();
    while ids.len() < seats.iter().filter(|s| s.skill.is_none()).count() {
        let e = wire.event("the start of the game", 20, |e| of(e, "method") == "START_GAME")?;
        ids.insert(of(&e, "user").to_string(), of(&e["data"], "playerId").to_string());
        game = of(&e["data"], "gameId").into();
    }
    let mut rng = Heap::default();
    rng.seed(seed);
    Ok(Tour { wire, game, ids, bots: HashMap::new(), rng, trail: vec![] })
}
