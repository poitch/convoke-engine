//! What a table is asked to do besides answering questions, tried over the wire one thing at a time:
//! watching, coming back after a lost connection, undoing, skipping, chatting, conceding.
use crate::bots::{clear, open_table, own, Booked, Bot};
use crate::crash::Faults;
use crate::game::Seat;
use crate::live::DESERTED;
use crate::server::{asks, TABLE_REMOVED};
use crate::vm::value::Heap;
use crate::wire::Wire;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

type Res<T> = Result<T, String>;

pub fn question(e: &Value) -> bool {
    asks(of(e, "method"))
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
    /// Whoever watches, by a connection of their own.
    fan: Option<Wire>,
    game: String,
    ids: HashMap<String, String>,
    bots: HashMap<String, Bot>,
    rng: Heap,
    /// What was answered, for when something goes wrong.
    trail: Vec<String>,
}
impl Tour {
    fn send(&mut self, user: &str, kind: &str, value: Value) -> Res<()> {
        self.wire.ask(json!({"op": "send", "user": user, "gameId": self.game, "kind": kind, "value": value, "data": null, "playerId": self.ids[user]})).map(|_| ())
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
            if let Some(fan) = &mut self.fan {
                fan.keep_up().map_err(|e| format!("whoever watches: {e}"))?;
            }
            let e = self.wire.event(what, left.max(1), |e| question(e) || of(e, "method") == "GAME_OVER" || is(e))?;
            if is(&e) {
                return Ok(e);
            }
            if of(&e, "method") == "GAME_OVER" {
                return Err(format!("the game ended before {what}"));
            }
            let user = of(&e, "user").to_string();
            if !self.ids.contains_key(&user) {
                // They are not there any more.
                continue;
            }
            let (kind, v) = self.bots.entry(user.clone()).or_default().answer(of(&e, "method"), &e["data"], &mut self.rng);
            self.trail.push(format!("{} #{} for {user}, turn {}: {} -> {kind} {v}", of(&e, "method"), e["messageId"], e["data"]["gameView"]["turn"], of(&e["data"], "message").chars().take(60).collect::<String>()));
            self.send(&user, kind, v)?;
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

/// One time through it all. Others may be playing on the same server.
struct Run<'a> {
    addr: &'a str,
    seats: &'a [Seat],
    seed: u64,
    /// The names of everybody in it begin with this.
    own: String,
    /// Every table that was asked for, and who was to sit there.
    booked: RefCell<Vec<Booked>>,
}
impl Run<'_> {
    fn name(&self, who: &str) -> String {
        format!("{}_{who}", self.own)
    }
    /// So many names for one part of it.
    fn names(&self, part: &str, n: usize) -> Vec<String> {
        (0..n).map(|i| format!("{}_{i}", self.name(part))).collect()
    }
    /// Seats for people, and for computers of this skill.
    fn three(&self, skills: [Option<i32>; 3]) -> Vec<Seat> {
        skills.into_iter().zip(self.seats.iter().cycle()).map(|(skill, s)| Seat { skill, ..s.clone() }).collect()
    }
    /// A connection that hears what those in this part are told, or everybody in the run if there is none.
    fn dial(&self, part: &str) -> Res<Wire> {
        Wire::open(self.addr, &self.name(part))
    }
    fn open(&self, w: &mut Wire, seats: &[Seat], names: &[String], title: &str, watchable: bool) -> Res<(Value, Vec<Value>)> {
        let n = self.booked.borrow().len();
        // They are logged in also if they get no table.
        self.booked.borrow_mut().push(Booked { names: names.into(), ..Default::default() });
        let (table, joins) = open_table(w, seats, names, title, watchable)?;
        self.booked.borrow_mut()[n].table = table.as_str().unwrap_or("").into();
        Ok((table, joins))
    }
    /// Opens a table that others can watch, and seats everybody at it.
    fn seated(&self, w: &mut Wire, seats: &[Seat], names: &[String], title: &str) -> Res<Value> {
        let (table, joins) = self.open(w, seats, names, title, true)?;
        joins.into_iter().try_for_each(|j| w.ask(j).map(|_| ()))?;
        Ok(table)
    }
    /// Takes away whatever is left of it.
    fn clear(&self) -> Res<()> {
        let mut all = self.booked.take();
        all.push(Booked { names: [STRANGER, FAN, LATECOMER].map(|n| self.name(n)).into(), ..Default::default() });
        clear(self.addr, &all)
    }
}
const STRANGER: &str = "stranger";
const FAN: &str = "fan";
/// Comes by the connection of the other watcher, which hears both as their names begin alike.
const LATECOMER: &str = "fan_late";

/// Runs through it all, printing each thing as it is found to work or not.
pub fn run(addr: &str, seats: &[Seat], seed: u64) -> Faults {
    let run = Run { addr, seats, seed, own: own("tour"), booked: Default::default() };
    let mut faults = Faults::default();
    // What a server says that this does not expect can bring it down, too.
    if catch_unwind(AssertUnwindSafe(|| everything(&run, &mut faults))).is_err() {
        faults.push("it stopped: a check fell over what it was told".into());
    }
    faults.extend(run.clear().err().map(|e| format!("everything is taken away: {e}")));
    faults
}
fn everything(run: &Run, faults: &mut Faults) {
    let seats = run.seats;
    let mut report = |what: &str, r: Res<String>| {
        let (ok, more) = (r.is_ok(), r.unwrap_or_else(|e| e));
        faults.check(ok, format!("{what}{}{more}", if more.is_empty() { "" } else { ": " }));
    };
    ranks(run, &mut report);
    report("a game without people ends", alone(run));
    report("a table is gone for good, whenever it is removed", early(run));
    report("whoever leaves while it is being dealt, and logs out, has left", hasty(run));
    report("whoever comes too late for the start of a match is told of it, and nobody else", late(run));
    let names = run.names("guest", seats.len());
    let mut t = match sit(run, seats, &names, "guest") {
        Ok(t) => t,
        Err(e) => {
            report("a table starts", Err(e));
            return;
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
        return;
    };
    let user = of(&first, "user").to_string();
    report("a player gets to act", Ok(String::new()));

    // Someone else, on a connection of their own.
    let (its, latecomer) = (&run.name(FAN), &run.name(LATECOMER));
    let watches = |game: &str| -> Res<Wire> {
        let mut w = run.dial(FAN)?;
        w.ask(json!({"op": "login", "user": its}))?;
        w.ask(json!({"op": "watch", "user": its, "gameId": game}))?;
        Ok(w)
    };
    report("someone can watch, and sees no hand, also if they lose the connection and come again", (|| {
        for _ in 0..2 {
            let fan = t.fan.insert(watches(&t.game)?);
            let e = fan.event("a first view", 10, |e| of(e, "user") == its && of(e, "method") == "GAME_INIT")?;
            let v = &e["data"];
            if v["players"].as_array().map_or(0, |p| p.len()) != seats.len() {
                return Err("not every player is in the view".into());
            }
            if hands(v) > 0 {
                return Err("the view shows a hand".into());
            }
        }
        Ok(String::new())
    })());

    report("a lost connection can be taken up again", (|| {
        t.wire = run.dial("guest")?;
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
        let log = s["log"].as_array().map_or(&[][..], |l| l);
        let came = log.iter().filter(|l| l["username"] == **its && of(l, "message").contains("has started watching")).count();
        match (log.len(), came) {
            (0, _) => Err("the log is empty".into()),
            (n, 1) => Ok(format!("{n} lines of the log")),
            _ => Err(format!("the log says {came} times that the same person has started watching")),
        }
    })());

    report("everyone reads what one says", (|| {
        t.wire.ask(json!({"op": "chat", "user": user, "gameId": t.game, "message": "a < b"}))?;
        t.wire.event("the line", 10, |e| of(e, "method") == "CHATMESSAGE" && e["data"]["message"] == json!("a &lt; b"))?;
        let fan = t.fan.as_mut().ok_or("no connection")?;
        fan.event("the line, for the watcher", 10, |e| of(e, "user") == its && of(e, "method") == "CHATMESSAGE" && e["data"]["message"] == json!("a &lt; b")).map(|_| String::new())
    })());

    report("mana can be taken back", (|| {
        // Someone in their main phase with a land to tap. The question before has been answered with nothing.
        t.send(&user, "boolean", json!(false))?;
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
        t.send(&who, "uuid", json!(land))?;
        let e = t.wire.event("the question after the mana", 10, |e| question(e) && of(e, "user") == who)?;
        let now = (tapped(&e["data"]["gameView"]), pool(&e["data"]["gameView"]));
        if now.1 <= was.1 {
            return Err(format!("tapped and pool went from {was:?} to {now:?}: {}", e["data"]["message"]));
        }
        t.send(&who, "action", json!("UNDO"))?;
        let e = t.wire.event("the question after undoing", 10, |e| question(e) && of(e, "user") == who)?;
        let back = (tapped(&e["data"]["gameView"]), pool(&e["data"]["gameView"]));
        t.send(&who, "boolean", json!(false))?;
        if back == was { Ok(String::new()) } else { Err(format!("tapped and pool were {was:?}, then {now:?}, and after undoing {back:?}")) }
    })());

    report("a player can skip to their next turn", (|| {
        // Whoever does may lose before that, and then it is up to another.
        for _ in 0..seats.len() {
            let e = t.until("a main phase", 40, main_phase)?;
            let who = of(&e, "user").to_string();
            let turn = e["data"]["gameView"]["turn"].as_i64().unwrap_or(0);
            t.send(&who, "action", json!("PASS_PRIORITY_UNTIL_MY_NEXT_TURN"))?;
            // Combat and forced choices still ask. Priority does not.
            let e = t.until("their next priority", 45, |e| question(e) && (of(e, "user") == who && of(&e["data"], "message").starts_with("Play ") || left(&e["data"]["gameView"], &who)))?;
            let v = &e["data"]["gameView"];
            if left(v, &who) {
                t.wire.events.push_front(e.clone());
                continue;
            }
            t.send(&who, "boolean", json!(false))?;
            let on = v["turn"].as_i64().unwrap_or(0);
            return if on > turn && of(v, "activePlayerId") == t.ids[&who] { Ok(format!("from turn {turn} to {on}")) } else { Err(format!("asked again on turn {on}, after turn {turn}: {}", e["data"]["message"])) };
        }
        Err("everybody who did so lost before that".into())
    })());

    report("the watcher was kept up to date, and never saw a hand", (|| {
        let fan = t.fan.as_mut().ok_or("no connection")?;
        // A player has a seat to leave, which this is not.
        for (user, left) in [(its.as_str(), true), (names[0].as_str(), false)] {
            let said = fan.ask(json!({"op": "stopWatching", "user": user, "gameId": t.game}))?;
            if (said["left"] == true) != left {
                return Err(format!("{user} stops watching, and is told {said}"));
            }
        }
        let (mut seen, mut turn) = (0, 0);
        for e in std::mem::take(&mut fan.events) {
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
        // Some may have lost already.
        let stays = names.iter().position(|n| !left(&v, n)).ok_or("nobody is left")?;
        for who in names.iter().filter(|n| **n != names[stays]) {
            t.send(who, "action", json!("CONCEDE"))?;
        }
        // The game may not have got to the last of these yet.
        t.fan.as_mut().ok_or("no connection")?.ask(json!({"op": "watch", "user": its, "gameId": t.game}))?;
        let e = t.wire.event("the end of the game", 20, |e| of(e, "method") == "GAME_OVER")?;
        let end = of(&e["data"], "message").to_string();
        if end.contains(&names[stays]) { Ok(end) } else { Err(end) }
    })());
    report("whoever comes to watch as it ends, or after that, is shown how it did, and no hand", (|| {
        let there = t.fan.as_mut().ok_or("no connection")?;
        there.ask(json!({"op": "login", "user": latecomer}))?;
        there.ask(json!({"op": "watch", "user": latecomer, "gameId": t.game}))?;
        let told = |fan: &mut Wire, user: &str| -> Res<()> {
            let e = fan.event("the end of the game, for a watcher", 10, |e| of(e, "user") == user && of(e, "method") == "GAME_OVER")?;
            let fine = !of(&e["data"], "message").is_empty() && e["data"]["gameView"].is_object() && hands(&e["data"]["gameView"]) == 0;
            if fine { Ok(()) } else { Err(format!("{user} is told {}", e["data"])) }
        };
        told(there, its)?;
        told(there, latecomer)?;
        // Somebody whose connection was lost before that may ask again.
        told(&mut watches(&t.game)?, its).map_err(|e| format!("asked again: {e}"))?;
        Ok(String::new())
    })());
}

/// What only the owner of a table may do, and what only its players may: each is tried by somebody who
/// may not and then by somebody who may.
fn ranks(run: &Run, report: &mut dyn FnMut(&str, Res<String>)) {
    let names = ["owner", "player", "computer"].map(|n| run.name(n));
    let (owner, player, stranger) = (&names[0], &names[1], run.name(STRANGER));
    let three = run.three([None, None, Some(1)]);
    let opened = run.dial("").and_then(|mut w| {
        w.ask(json!({"op": "login", "user": stranger}))?;
        let (table, joins) = run.open(&mut w, &three, &names, "a closed table", false)?;
        Ok((w, table, joins))
    });
    let (mut w, table, joins) = match opened {
        Ok(o) => o,
        Err(e) => {
            report("a closed table is opened", Err(e));
            return;
        }
    };
    let w = &mut w;
    // What it says to one who may not, if it then lets one who may.
    let both = |no: Res<Value>, yes: Res<Value>| match (no, yes) {
        (Err(why), Ok(_)) if [": only the owner", ": Only the owner", ": this game is not open", ": you do not sit", ": a player's name", ": that is too many cards"].iter().any(|w| why.contains(w)) => Ok(why),
        (no, yes) => Err(format!("one who may not hears {no:?}, and one who may {yes:?}")),
    };
    let marked = w.ask(json!({"op": "login", "user": "<b>x</b>"}));
    report("nobody is called what the log cannot say", both(marked, w.ask(json!({"op": "login", "user": player}))));
    let mut heavy = joins[0].clone();
    heavy["deck"]["cards"].as_array_mut().unwrap().push(json!({"name": "Forest", "amount": 2001}));
    let (no, yes) = (w.ask(heavy), w.ask(joins[0].clone()));
    report("nobody brings two thousand cards", both(no, yes));
    if let Err(e) = w.ask(joins[1].clone()) {
        report("a second player sits down", Err(e));
    }
    let mut by = joins[2].clone();
    by["user"] = json!(player);
    let (no, yes) = (w.ask(by), w.ask(joins[2].clone()));
    report("only the owner of a table brings a computer", both(no, yes));
    let op = |w: &mut Wire, op: &str, on: (&str, &Value), no: &str, yes: &str| {
        let mut ask = |user: &str| {
            let mut r = json!({"op": op, "user": user, "message": "hello", "kind": "action", "value": "PASS_PRIORITY_CANCEL_ALL_ACTIONS"});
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
            report("only its players do anything in one", op(w, "send", its, &stranger, player));
        }
        Err(e) => report("a closed game begins", Err(e)),
    }
    report("only the owner of a table removes it", op(w, "removeTable", ("tableId", &table), player, owner));
}

/// The only person at a table gives up, and the computers do not play on by themselves.
fn alone(run: &Run) -> Res<String> {
    let names = run.names("alone", 3);
    let three = run.three([None, Some(6), Some(6)]);
    let mut t = sit(run, &three, &names, "alone")?;
    t.wire.event("a first question", 40, question)?;
    t.send(&names[0], "action", json!("CONCEDE"))?;
    let e = t.wire.event("the end of the game", 20, |e| of(e, "method") == "GAME_OVER")?;
    let end = of(&e["data"], "message").to_string();
    if end.contains(DESERTED) { Ok(end) } else { Err(end) }
}

/// The owner removes a table while its game is being dealt. Nothing of the game is there after that.
fn early(run: &Run) -> Res<String> {
    let names = run.names("early", run.seats.len());
    let mut w = run.dial("early")?;
    let table = run.seated(&mut w, run.seats, &names, "a short evening")?;
    w.tell(json!({"op": "startMatch", "user": names[0], "tableId": table}))?;
    w.ask(json!({"op": "removeTable", "user": names[0], "tableId": table}))?;
    // That it has begun is heard before the reply, and so is that it is gone.
    let began = w.events.iter().find(|e| of(e, "method") == "START_GAME" && of(e, "user") == names[0]);
    let game = began.map(|e| e["data"]["gameId"].clone()).ok_or("it is gone before it has begun")?;
    if !w.events.iter().any(|e| of(e, "method") == TABLE_REMOVED && e["objectId"] == game) {
        return Err("whoever removed the table does not hear that its game is gone".into());
    }
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        match w.ask(json!({"op": "snapshot", "user": names[0], "gameId": game})) {
            Err(e) if e.contains("no game") => return Ok(String::new()),
            r if Instant::now() > until => return Err(format!("asked for its game, it still says {r:?}")),
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// A router asks about a table whose match has started, by a connection that was there and by a new one.
fn late(run: &Run) -> Res<String> {
    let names = run.names("late", run.seats.len());
    let mut w = run.dial("late")?;
    let table = run.seated(&mut w, run.seats, &names, "a late evening")?;
    w.ask(json!({"op": "startMatch", "user": names[0], "tableId": table}))?;
    let mut t = begun(run, w, run.seats)?;
    let asks = json!({"op": "fate", "user": names[0], "gameId": table});
    let there = t.wire.ask(asks.clone())?;
    let mut new = run.dial("late")?;
    let told = new.ask(asks)?;
    let start = &told["start"];
    if there["start"] != Value::Null || told["fate"] != "begun" || start["gameId"] != t.game.as_str() || start["playerId"] != t.ids[&names[0]].as_str() {
        return Err(format!("who was there hears {there}, and who was not {told}"));
    }
    new.event("the game", 20, |e| of(e, "user") == names[0] && of(e, "objectId") == t.game)?;
    t.wire.ask(json!({"op": "removeTable", "user": names[0], "tableId": table}))?;
    Ok(String::new())
}

/// Somebody leaves while the game is being dealt, and logs out at once. It goes on without them.
fn hasty(run: &Run) -> Res<String> {
    let names = run.names("hasty", run.seats.len().max(3));
    let all: Vec<Seat> = run.seats.iter().cycle().take(names.len()).cloned().collect();
    let mut w = run.dial("hasty")?;
    for wait in 0.. {
        let table = run.seated(&mut w, &all, &names, "a short stay")?;
        let start = json!({"op": "startMatch", "user": names[0], "tableId": table});
        w.tell(start.clone())?;
        std::thread::sleep(Duration::from_millis(5 << wait));
        w.tell(json!({"op": "leaveTable", "user": names[1], "tableId": table}))?;
        w.tell(json!({"op": "logout", "user": names[1]}))?;
        let said = w.ask(start).err().unwrap_or_default();
        if said.contains("already started") {
            break;
        }
        if wait > 6 {
            return Err(format!("no match starts: {said}"));
        }
        // That was before the deal, when a seat is only free again.
        w.ask(json!({"op": "removeTable", "user": names[0], "tableId": table}))?;
    }
    let mut t = begun(run, w, &all)?;
    t.ids.remove(&names[1]);
    let e = t.until("the game to go on without them", 20, |e| question(e) && left(&e["data"]["gameView"], &names[1]))?;
    if left(&e["data"]["gameView"], &names[2]) { Err("somebody else has left".into()) } else { Ok(String::new()) }
}

fn sit(run: &Run, seats: &[Seat], names: &[String], part: &str) -> Res<Tour> {
    let mut wire = run.dial(part)?;
    let table = run.seated(&mut wire, seats, names, "a tour")?;
    wire.ask(json!({"op": "startMatch", "user": names[0], "tableId": table}))?;
    begun(run, wire, seats)
}
/// Hears for each person at a table that their game has begun.
fn begun(run: &Run, mut wire: Wire, seats: &[Seat]) -> Res<Tour> {
    let people = seats.iter().filter(|s| s.skill.is_none()).count();
    let mut ids = HashMap::new();
    let mut game = String::new();
    while ids.len() < people {
        let e = wire.event("the start of the game", 20, |e| of(e, "method") == "START_GAME")?;
        ids.insert(of(&e, "user").to_string(), of(&e["data"], "playerId").to_string());
        game = of(&e["data"], "gameId").into();
    }
    let mut rng = Heap::default();
    rng.seed(run.seed);
    Ok(Tour { wire, fan: None, game, ids, bots: HashMap::new(), rng, trail: vec![] })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bots::stand_in::{engine, of as asked, say, takes_away, two};

    #[test]
    fn whoever_was_logged_in_is_logged_out_whether_they_got_a_table_or_not() {
        let (at, engine) = engine(2, |r, out| r["op"] == "createTable" && r["name"] == "refused" && say(out, json!({"id": r["id"], "ok": false, "error": "no more tables"})).is_ok());
        let run = Run { addr: &at, seats: &two(), seed: 1, own: own("tour"), booked: Default::default() };
        let mut w = run.dial("").unwrap();
        // The same people at two tables, and others at none.
        for title in ["one", "two"] {
            run.seated(&mut w, run.seats, &run.names("early", 2), title).unwrap();
        }
        assert_eq!(run.seated(&mut w, run.seats, &run.names("late", 2), "refused"), Err("createTable: no more tables".into()));
        drop(w);
        run.clear().unwrap();
        let heard = engine.join().unwrap();
        assert!(asked(&heard[0], "login", "user").len() == 6 && takes_away(&heard[1], &heard[0], &["1", "2"]), "{heard:?}");
        // Those who watch log in by themselves.
        assert!([STRANGER, FAN, LATECOMER].iter().all(|n| asked(&heard[1], "logout", "user").contains(&run.name(n))));
    }
}
