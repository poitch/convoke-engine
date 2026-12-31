//! One game being played: what its players and watchers are sent, and what they send back. The
//! messages are the ones XMage's own server sends its clients.
use crate::ask::{self, Do, Goal, Next, Open};
use crate::auto::{self, Again, Go, Manner, Skip, Spot};
use crate::desk::{lock, Desk, Follower, Lap, Replay};
use crate::diary::Move;
use crate::door::Refused;
use crate::game::{Game, Question, Status};
use crate::java::sym::{intern, Sym};
use crate::json::{self, quoted};
use crate::proto::{self, ask::Kind as Asks, event::Kind, Always, Code, Until};
use crate::round::{Looked, Round, Trail};
use crate::see::{Eyes, Known, Moment, Reader, ALL};
use crate::vm::host::{self, make};
use crate::vm::jdk::items;
use crate::vm::ours;
use crate::vm::run::{Answer, Exc, Vm, R};
use crate::vm::value::{Base, V};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Where messages go: the user, XMage's name for the message, and its data as JSON.
pub type Send = Arc<dyn Fn(&str, &str, &str) + std::marker::Send + Sync>;

#[derive(Clone, Debug)]
struct Viewer {
    user: String,
    /// An id for the user, which is not the id of the player.
    id: u32,
    /// Nothing for someone who only watches.
    player: Option<u32>,
}

/// One answer sets off at most this much work before the machine gives up on it, and as much again to
/// show what comes of it meanwhile. With computers at the table it is longer, since their turns are part
/// of it.
const LONGEST: Duration = Duration::from_secs(60);
/// How often in a row a question may end in an error before the game is stopped.
const TRIES: u32 = 3;
/// How many questions in a row are answered for the players before one of them is really asked, and for
/// how long. Without an end, a loop that goes on by itself would never be seen by anybody.
const FREE: u32 = 1000;
const FREELY: Duration = Duration::from_secs(20);
/// After this long the rest of that waits until others have had their turn: whoever wants something of
/// this game, and the other games.
const SLICE: Duration = Duration::from_millis(50);

/// Who is there, and how they are told of things.
#[derive(Default)]
struct Room {
    /// What its server calls this game, for messages about it.
    name: String,
    viewers: Vec<Viewer>,
    replay: Replay,
    /// What came of moves that are made again and are no old news: whom to tell when everyone is shown
    /// the game again, how and what.
    held: Vec<(String, &'static str, String)>,
    /// Of whom no view could be made during this move. They get none before it is over, so that nobody
    /// has to wait for that again and again.
    missed: Vec<u32>,
    /// Whether there was an error for them, even if it is old news.
    wrong: bool,
}

/// Is told of every move of a game that is played through a desk, before and after it is made. One
/// answer of a player's can be several.
pub trait Scribe: std::marker::Send + Sync {
    /// The move as a diary has it.
    fn before(&self, user: &str, m: &Move, lap: Option<&Lap>, at: u64);
    /// `late` if it took too long, or too much memory, and was given up.
    fn after(&self, mark: u32, over: bool, late: bool);
}
/// How long something took that is made again from a diary.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pace {
    /// It came to an end, however long that takes this time.
    InTime,
    /// It took too long, or too much memory. How far it came by then is not known, so it is given up at once.
    Late,
}

/// What is known of the start or of a move, if it is made again from a diary.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Recall {
    pub pace: Option<Pace>,
    /// These seats have been told what came of it for them alone.
    pub told: Eyes,
}

pub struct Live {
    game: Game,
    room: Arc<Mutex<Room>>,
    send: Send,
    /// Who the open question was put to, and what they were sent.
    asked: Option<(String, &'static str, String)>,
    failures: u32,
    /// How long a move may take.
    longest: Duration,
    /// How long it may take to look at the game, and in all to tell what a move reports while it is made.
    longest_look: Duration,
    pace: Option<Pace>,
    /// The last move was given up.
    late: bool,
    /// How it ended, once it is over.
    ended: Option<String>,
    /// Shows the game to those who play by the new protocol. The messages of the old one, which
    /// `send` is for, are not made then.
    desk: Option<Arc<Mutex<Desk>>>,
    pub scribe: Option<Box<dyn Scribe>>,
    /// What each seat has said it wants and the game has not asked for yet, the latest last.
    goals: Vec<Vec<Goal>>,
    /// How much each seat wants to be asked, until when it passes, and what it always lets through.
    manners: Vec<Manner>,
    skips: Vec<Option<Skip>>,
    always: Vec<Vec<Again>>,
    /// What each has answered this turn, the question that is shown, and the loop somebody goes round.
    trails: Vec<Trail>,
    looked: Option<Looked>,
    round: Option<Round>,
    /// How many questions have been answered for the players since one of them said something, and when
    /// that was.
    free: (u32, Instant),
    /// When this turn on a thread began, if threads are shared, and that there is more to do in the next.
    began: Option<Instant>,
    more: bool,
    /// Moves made so far, so that a question can have a number.
    moves: u32,
}

/// Seconds since 1970.
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
/// The year, month and day so many seconds after 1970 began.
pub fn day(t: u64) -> (i64, i64, i64) {
    // Counting years from March, so that a leap day comes last.
    let z = (t / 86400) as i64 + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1)
}
/// A time the way Gson writes a date.
fn date(t: u64) -> String {
    let ((y, m, d), s) = (day(t), t % 86400);
    let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][m as usize - 1];
    let h = s / 3600;
    format!("{month} {d}, {y} {}:{:02}:{:02} {}", if h % 12 == 0 { 12 } else { h % 12 }, s / 60 % 60, s % 60, if h < 12 { "AM" } else { "PM" })
}

/// A line of the log or of the chat.
pub fn chat(user: &str, text: &str, color: &str, kind: &str, turn: Option<&str>, at: Option<u64>) -> String {
    let mut out = format!("{{\"username\":{}", quoted(user));
    if let Some(at) = at {
        out += &format!(",\"time\":{}", quoted(&date(at)));
    }
    if let Some(t) = turn {
        out += &format!(",\"turnInfo\":{}", quoted(t));
    }
    out + &format!(",\"message\":{},\"color\":\"{color}\",\"messageType\":\"{kind}\"}}", quoted(text))
}

/// Time spent making views and writing them out, in nanoseconds, and how many. For the benchmark.
pub static VIEWS: [std::sync::atomic::AtomicU64; 4] = [const { std::sync::atomic::AtomicU64::new(0) }; 4];

/// What each of these people can see of the game now. Whoever is `asked` is told what they could play, or
/// gets the table without that if it cannot be found out. A view that cannot be made is empty, and does
/// not keep the others from having theirs: each has a share of the time there is, and is tried again
/// without what was made before it.
fn views(vm: &mut Vm, game: &V, name: &str, all: &[Viewer], asked: Option<u32>) -> Vec<String> {
    let end = vm.deadline;
    let mut out = vec![String::new(); all.len()];
    let mut left: VecDeque<(usize, bool)> = all.iter().enumerate().map(|(i, w)| (i, asked == Some(w.id) && w.player.is_some())).collect();
    // What somebody could play can take the longest, so that comes last.
    left.make_contiguous().sort_by_key(|x| x.1);
    while !left.is_empty() {
        // Together, as they have much in common. The outcome is in `out`, and this comes to nothing.
        let _ = vm.look(|vm| {
            vm.moment = Some(Default::default());
            let mut first = true;
            while let Some((i, playable)) = left.pop_front() {
                // Whoever is asked may need another one for the table alone.
                let shares = 1 + left.len() + left.back().map_or(playable, |x| x.1) as usize;
                let now = Instant::now();
                vm.deadline = end.map(|e| now + e.saturating_duration_since(now) / shares as u32);
                match view(vm, game, &all[i], playable) {
                    Ok(v) => (out[i], first) = (v, false),
                    // It may be because of what was made before it, so it comes first in the next look.
                    Err(_) if !first => {
                        left.push_front((i, playable));
                        break;
                    }
                    Err(e) => {
                        let what = if playable { "what they could play is not known" } else { "no view" };
                        eprintln!("[engine] {name}: {what} for {}: {}", all[i].user, vm.describe(&e));
                        if playable {
                            left.push_front((i, false));
                        }
                        break;
                    }
                }
            }
            vm.moment = None;
            Ok(V::Null)
        });
    }
    vm.deadline = end;
    out
}
fn view(vm: &mut Vm, game: &V, who: &Viewer, playable: bool) -> R<String> {
    const PLAYER: &str = "mage.server.game.GameSessionPlayer";
    let start = Instant::now();
    let (user, seat) = (V::Id(who.id), who.player.map_or(V::Null, V::Id));
    let v = if playable {
        host::call_static(vm, PLAYER, "prepareGameView", &[game.clone(), seat, user])?
    } else {
        let state = vm.call_str(game, "getState", &[])?;
        let user_seen = if who.player.is_some() { V::Null } else { user.clone() };
        let v = make(vm, "mage.view.GameView", &[state, game.clone(), seat.clone(), user_seen])?;
        if who.player.is_some() {
            let p = vm.call_str(game, "getPlayer", &[seat])?;
            host::call_static(vm, PLAYER, "processControlledPlayers", &[game.clone(), p, v.clone()])?;
        }
        host::call_static(vm, PLAYER, "processWatchedHands", &[game.clone(), user, v.clone()])?;
        v
    };
    let made = Instant::now();
    let out = json::of(vm, &v);
    for (at, n) in [(playable as usize, made - start), (2, made.elapsed()), (3, Duration::from_nanos(1))] {
        VIEWS[at].fetch_add(n.as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
    }
    out
}

/// A view as it stands in a message. Without one, whoever reads that goes on with the last.
fn or_null(view: &str) -> &str {
    if view.is_empty() { "null" } else { view }
}
/// Puts a view into what is an object already.
fn with_view(mut data: String, view: &str) -> String {
    data.pop();
    data += &format!("{}\"gameView\":{}}}", if data.len() > 1 { "," } else { "" }, or_null(view));
    data
}
/// XMage's `GameClientMessage`, which carries most of what is sent.
fn message(view: &str, text: Option<&str>, more: &str) -> String {
    let mut out = String::with_capacity(view.len() + more.len() + 200);
    out += "{\"gameView\":";
    out += or_null(view);
    if let Some(t) = text {
        out += ",\"message\":";
        json::text(t, &mut out);
    }
    if !more.contains("\"flag\":") {
        out += ",\"flag\":false";
    }
    if !more.contains("\"min\":") {
        out += ",\"min\":0,\"max\":0";
    }
    out += more;
    out.push('}');
    out
}

fn is(vm: &mut Vm, v: &V, class: &str) -> R<bool> {
    match vm.prog.find_str(class) {
        Some(c) => vm.is_a(v, c),
        None => Err(vm.fatal(format!("no class {class}"))),
    }
}

/// `,"name":value` for something a question came with, or nothing.
fn field(vm: &mut Vm, name: &str, v: Option<&V>) -> R<String> {
    Ok(match v {
        None | Some(V::Null) => String::new(),
        Some(v) => format!(",\"{name}\":{}", json::of(vm, v)?),
    })
}

/// A question as its player is sent it: XMage's name for it, and its data.
fn question(vm: &mut Vm, game: &V, q: &Question, seat: u32, view: &str) -> R<(&'static str, String)> {
    let a = &q.args;
    let said = Some(q.text.as_str());
    Ok(match q.kind.str() {
        "ask" => {
            let mut options = match a.get(3) {
                None | Some(V::Null) => "{}".to_string(),
                Some(o) => json::of(vm, o)?,
            };
            if !a[2].is_null() {
                // What lets a player have this answered for them from now on.
                let id = vm.call_str(&a[2], "getOriginalId", &[])?;
                let id = json::of(vm, &id)?;
                options.pop();
                options += &format!("{}\"originalId\":{id}}}", if options.len() > 1 { "," } else { "" });
            }
            ("GAME_ASK", message(view, said, &format!(",\"options\":{options}")))
        }
        "select" => ("GAME_SELECT", message(view, said, &field(vm, "options", a.get(2))?)),
        "playMana" => ("GAME_PLAY_MANA", message(view, said, &field(vm, "options", a.get(2))?)),
        "playXMana" => ("GAME_PLAY_XMANA", message(view, said, "")),
        "amount" => {
            let more = format!(",\"min\":{},\"max\":{}", vm.int(&a[2])?, vm.int(&a[3])?);
            ("GAME_GET_AMOUNT", message(view, said, &more))
        }
        "multiAmount" => {
            let more = format!(",\"min\":{},\"max\":{}{}{}", vm.int(&a[2])?, vm.int(&a[3])?, field(vm, "options", a.get(4))?, field(vm, "messages", a.get(1))?);
            ("GAME_GET_MULTI_AMOUNT", message(view, None, &more))
        }
        "chooseChoice" => ("GAME_CHOOSE_CHOICE", message(view, None, &field(vm, "choice", a.get(1))?)),
        "choosePile" => {
            let mut more = String::new();
            for (n, p) in [("cardsView1", &a[2]), ("cardsView2", &a[3])] {
                let cards = make(vm, "mage.view.CardsView", &[game.clone(), p.clone(), V::Id(seat)])?;
                more += &field(vm, n, Some(&cards))?;
            }
            ("GAME_CHOOSE_PILE", message(view, said, &more))
        }
        "chooseAbility" | "chooseMode" => {
            let args = if a.len() == 4 { vec![V::Null, a[2].clone(), a[3].clone(), a[1].clone()] } else { vec![V::Null, a[2].clone(), a[1].clone()] };
            let picker = make(vm, "mage.view.AbilityPickerView", &args)?;
            ("GAME_CHOOSE_ABILITY", with_view(json::of(vm, &picker)?, view))
        }
        "target" => {
            let from = &a[2];
            let set = matches!(from, V::Obj(h) if matches!(vm.heap.get(*h).base, Base::Set(..) | Base::View(..)));
            let (mut targets, mut required) = (String::new(), a.get(3).is_some_and(V::truthy));
            let cards = if from.is_null() {
                make(vm, "mage.view.CardsView", &[])?
            } else if is(vm, from, "mage.cards.Cards")? {
                let cards = vm.call_str(from, "getCards", std::slice::from_ref(game))?;
                make(vm, "mage.view.CardsView", &[game.clone(), cards, V::Id(seat), V::Bool(true)])?
            } else if set {
                targets = field(vm, "targets", Some(from))?;
                make(vm, "mage.view.CardsView", &[])?
            } else if a.len() == 3 {
                // Triggered abilities, to be put on the stack in an order.
                required = true;
                make(vm, "mage.view.CardsView", &[from.clone(), game.clone()])?
            } else {
                let out = make(vm, "mage.view.CardsView", &[])?;
                for p in items(vm, from)? {
                    let id = vm.call_str(&p, "getId", &[])?;
                    let card = vm.call_str(game, "getCard", std::slice::from_ref(&id))?;
                    let seen = make(vm, "mage.view.PermanentView", &[p, card, V::Id(seat), game.clone()])?;
                    vm.call_str(&out, "put", &[id, seen])?;
                }
                out
            };
            let more = format!(",\"flag\":{required}{targets}{}{}", field(vm, "options", a.get(4))?, field(vm, "cardsView1", Some(&cards))?);
            ("GAME_TARGET", message(view, said, &more))
        }
        k => return Err(vm.fatal(format!("no message for {k}"))),
    })
}

/// Which turn it is, for a line of the log. The line is told without that if it cannot be found out.
fn turn(vm: &mut Vm, game: &V, name: &str) -> Option<String> {
    let t = host::call_static(vm, "mage.util.CardUtil", "getTurnInfo", std::slice::from_ref(game));
    match t.and_then(|t| if t.is_null() { Ok(None) } else { vm.str(&t).map(Some) }) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("[engine] {name}: no turn: {}", vm.describe(&e));
            None
        }
    }
}

/// Tells somebody what came of a move. While the past is made again that has to wait, and is only done if
/// it is no old news. They may still hear it twice, as a move can have ended without the diary saying so.
fn deliver(room: &Mutex<Room>, send: &Send, user: &str, method: &'static str, data: String) {
    let mut r = lock(room);
    r.wrong |= method == "GAME_ERROR";
    if !r.replay.quiet {
        drop(r);
        send(user, method, &data);
    } else if !r.replay.is_old() {
        r.held.push((user.into(), method, data));
    }
}
/// The same in the middle of a move, for whoever has a view then.
fn glances(vm: &mut Vm, game: &V, room: &Mutex<Room>, name: &str, mut all: Vec<Viewer>) -> Vec<(Viewer, String)> {
    all.retain(|w| !lock(room).missed.contains(&w.id));
    let seen = views(vm, game, name, &all, None);
    let (seen, missed): (Vec<_>, Vec<_>) = all.into_iter().zip(seen).partition(|x| !x.1.is_empty());
    lock(room).missed.extend(missed.iter().map(|x| x.0.id));
    seen
}
/// Tells everyone what the game reports while it runs.
fn hear(vm: &mut Vm, game: &V, room: &Mutex<Room>, send: &Send, kind: Sym, a: &[V]) {
    let (name, viewers, quiet, time) = {
        let r = lock(&room);
        (r.name.clone(), r.viewers.clone(), r.replay.quiet, r.replay.time())
    };
    let text = a.iter().find_map(|x| if let V::Str(t) = x { Some(t.clone()) } else { None });
    if kind.str() == "informPlayer" {
        if let (Some(V::Id(p)), Some(t)) = (a.first(), text) {
            for w in viewers.iter().filter(|w| w.player == Some(*p)) {
                // Whoever hears it later is shown the game as it is then.
                let seen = if quiet { None } else { glances(vm, game, room, &name, vec![w.clone()]).pop() };
                deliver(room, send, &w.user, "GAME_INFORM_PERSONAL", message(seen.as_ref().map_or("", |x| &x.1), Some(&t), ""));
            }
        }
        return;
    }
    let (Some(V::Enum(c, i)), "fireTableEvent") = (a.first(), kind.str()) else { return };
    match (vm.class(*c).consts[*i as usize].str(), text) {
        ("UPDATE", _) if quiet => {}
        ("UPDATE", _) => {
            for (w, seen) in glances(vm, game, room, &name, viewers) {
                send(&w.user, "GAME_UPDATE", &seen);
            }
        }
        (k @ ("INFO" | "STATUS"), Some(t)) if !t.is_empty() => {
            let mut flags = a.iter().filter_map(|x| if let V::Bool(b) = x { Some(*b) } else { None });
            let (timed, with_turn) = (flags.next().unwrap_or(true), flags.next().unwrap_or(true));
            let turn = if with_turn { turn(vm, game, &name) } else { None };
            let line = chat("", &t, if k == "INFO" { "BLACK" } else { "ORANGE" }, "GAME", turn.as_deref(), timed.then_some(time));
            viewers.iter().for_each(|w| send(&w.user, "CHATMESSAGE", &line));
        }
        // With where in XMage's source it was, as XMage's own server tells them.
        ("ERROR", t) => {
            let data = quoted(&format!("{}{}", t.map_or(String::new(), |t| t.to_string()), cause(vm, a)));
            viewers.iter().for_each(|w| deliver(room, send, &w.user, "GAME_ERROR", data.clone()));
        }
        _ => {}
    }
}

/// What XMage says that an error of its own came from.
fn cause(vm: &mut Vm, a: &[V]) -> String {
    match a.get(2) {
        Some(x @ V::Obj(_)) => format!("\n\n{}", vm.describe(&Exc::Throw(x.clone()))),
        _ => String::new(),
    }
}

/// The same for those who follow it at a desk. `people` are the players who are no computers.
fn show(vm: &mut Vm, game: &V, desk: &Mutex<Desk>, people: &[u32], kind: Sym, a: &[V]) -> R<()> {
    let mut d = lock(desk);
    let event = match (a.first(), kind.str()) {
        (Some(V::Enum(c, i)), "fireTableEvent") => vm.class(*c).consts[*i as usize].str(),
        _ => "",
    };
    // The rounds of a loop are not shown one by one.
    if event == "UPDATE" && !d.is_going() {
        return d.show(vm, game, None, false, None).map(drop);
    }
    // What is said is told even if this cannot be found out, as being of the last turn that is known.
    if let Err(e) = d.tick(vm, game) {
        eprintln!("[engine] {}: no turn: {}", d.name, vm.describe(&e));
    }
    if kind.str() == "shuffled" {
        d.shuffled(&a.iter().filter_map(|x| if let V::Id(id) = x { Some(*id) } else { None }).collect());
        return Ok(());
    }
    let text = a.iter().find_map(|x| if let V::Str(t) = x { Some(t.clone()) } else { None });
    if let ("informPlayer", Some(V::Id(p)), Some(t)) = (kind.str(), a.first(), &text) {
        // It would wait for a computer without end.
        if people.contains(p) {
            d.tell(Kind::KIND_NOTICE, t, Some(*p));
        }
    }
    match (event, text) {
        ("INFO" | "STATUS", Some(t)) => d.tell(Kind::KIND_LOG, &t, None),
        ("ERROR", t) => {
            let t = t.map_or_else(|| "Something went wrong".to_string(), |t| t.to_string());
            // Where in XMage's source is nothing for players.
            if !d.replay.is_old() {
                eprintln!("[engine] {}: {t}{}", d.name, cause(vm, a));
            }
            d.tell(Kind::KIND_ERROR, &t, None)
        }
        _ => {}
    }
    Ok(())
}

/// With TRIP=1 there are two answers that bring down the thread, or all of the server, as an error in the
/// engine might, whatever the question. For the crash test.
fn trips(answer: &str) -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    answer.starts_with("trip ") && *ON.get_or_init(|| crate::flags::trials().is_ok_and(|t| t.trip))
}
/// How a game ends that the engine cannot go on with.
pub const BROKEN: &str = "Game stopped by an error";
/// What the players hear of a move that comes to nothing. Then a colon and why, unless it brought down
/// the thread that it was made on.
pub const FAILED: &str = "The rules engine could not carry that out";
/// Why a game ends that nobody is left in to answer anything. The computers would go on for a long time.
pub const DESERTED: &str = "Only computers were left in the game";
/// Whether that is so. With one of them left, the game is about to end with a winner.
fn deserted(vm: &mut Vm, game: &V, seats: &[u32], people: &[u32]) -> R<bool> {
    let mut still = |p: &u32| -> R<bool> {
        let p = vm.call_str(game, "getPlayer", &[V::Id(*p)])?;
        Ok(vm.call_str(&p, "isInGame", &[])?.truthy())
    };
    for p in people {
        if still(p)? {
            return Ok(false);
        }
    }
    let mut left = 0;
    for p in seats {
        left += still(p)? as usize;
    }
    Ok(left > 1)
}
/// Ends a game like that. It is looked at whenever there is something new to show.
fn unless_deserted(vm: &mut Vm, game: &V, told: &[V], seats: &[u32], people: &[u32]) -> R<()> {
    let new = matches!(told, [V::Enum(c, i), ..] if vm.class(*c).consts[*i as usize].str() == "UPDATE");
    if new && deserted(vm, game, seats, people)? { Err(Exc::Deserted) } else { Ok(()) }
}
/// All players of a game, and those of them who are no computers.
fn sitting(game: &Game, users: &[Option<String>]) -> (Vec<u32>, Vec<u32>) {
    let people = users.iter().zip(&game.players).filter(|u| u.0.is_some()).map(|u| *u.1).collect();
    (game.players.clone(), people)
}

impl Live {
    /// A game that is shown at a desk, which keeps those who follow it already.
    pub fn at_desk(game: Game, users: &[Option<String>], desk: Arc<Mutex<Desk>>) -> Live {
        lock(&desk).begin(&game.players, &game.names, game.vm.secret);
        let (seats, people) = sitting(&game, users);
        let mut l = Live::new(game, users, Arc::new(|_, _, _| {}));
        let (to, it) = (desk.clone(), l.game.game.clone());
        l.game.vm.tap = Some(Arc::new(move |vm, kind, a| {
            vm.besides(|vm| {
                if let Err(e) = show(vm, &it, &to, &people, kind, a) {
                    eprintln!("[engine] {}: could not show {kind}: {}", lock(&to).name, vm.describe(&e));
                }
            });
            unless_deserted(vm, &it, a, &seats, &people)
        }));
        let n = l.game.players.len();
        (l.goals, l.manners, l.skips, l.always, l.trails) = (vec![vec![]; n], vec![Manner::default(); n], vec![None; n], vec![vec![]; n], vec![Trail::default(); n]);
        l.desk = Some(desk);
        l
    }
    /// `users` are in the order of the game's seats, with nobody where a computer sits.
    pub fn new(mut game: Game, users: &[Option<String>], send: Send) -> Live {
        let viewers: Vec<Viewer> = users
            .iter()
            .zip(game.players.clone())
            .filter_map(|(u, p)| Some((u.as_ref()?, p)))
            .map(|(u, p)| {
                let V::Id(id) = game.vm.uuid() else { unreachable!() };
                Viewer { user: u.clone(), id, player: Some(p) }
            })
            .collect();
        let room = Arc::new(Mutex::new(Room { viewers, ..Default::default() }));
        let (who, to, it) = (room.clone(), send.clone(), game.game.clone());
        let (seats, people) = sitting(&game, users);
        game.vm.tap = Some(Arc::new(move |vm, kind, a| {
            vm.besides(|vm| hear(vm, &it, &who, &to, kind, a));
            unless_deserted(vm, &it, a, &seats, &people)
        }));
        let longest = if users.contains(&None) { LONGEST * 15 } else { LONGEST };
        Live { game, room, send, longest, longest_look: LONGEST, pace: None, late: false, asked: None, failures: 0, ended: None, desk: None, scribe: None, goals: vec![], manners: vec![], skips: vec![], always: vec![], trails: vec![], looked: None, round: None, free: (0, Instant::now()), began: None, more: false, moves: 0 }
    }
    pub fn vm(&mut self) -> &mut Vm {
        &mut self.game.vm
    }
    pub fn sleep(&mut self) {
        self.game.sleep();
        if let Some(d) = &self.desk {
            lock(d).sleep();
        }
    }
    /// Has to come before anything else is asked of a game that may be asleep.
    pub fn wake(&mut self) {
        self.game.wake();
    }
    /// A player's id, as they are to know it.
    pub fn player(&self, user: &str) -> Option<String> {
        self.seat(user).map(|p| self.game.vm.id_text(p))
    }
    fn seat(&self, user: &str) -> Option<u32> {
        // At a desk a host may also give up for a computer, which is no viewer.
        if self.desk.is_some() {
            return self.game.names.iter().position(|n| n == user).map(|i| self.game.players[i]);
        }
        lock(&self.room).viewers.iter().find(|w| w.user == user).and_then(|w| w.player)
    }
    /// What its server calls this game.
    pub fn call(&mut self, name: String) {
        if let Some(d) = &self.desk {
            lock(d).name = name.clone();
        }
        lock(&self.room).name = name;
    }
    fn name(&self) -> String {
        lock(&self.room).name.clone()
    }
    /// Shows nobody anything from here on, while the past is made again. `loud` is the way back.
    pub fn quiet(&mut self) {
        self.game.vm.hurry = true;
        self.replay(|r| r.quiet = true);
    }
    /// Says when what comes next happened.
    pub fn at(&mut self, when: Option<u64>) {
        self.replay(|r| r.clock = when);
    }
    fn replay(&mut self, set: impl Fn(&mut Replay)) {
        set(&mut lock(&self.room).replay);
        if let Some(d) = &self.desk {
            set(&mut lock(d).replay);
        }
    }
    /// Shows everyone the game as it is now, with the open question or how it ended. What they may not
    /// have been told yet comes first.
    pub fn loud(&mut self) {
        self.game.vm.hurry = false;
        self.replay(|r| *r = Replay::default());
        if self.desk.is_some() {
            return self.show();
        }
        let held = {
            let mut r = lock(&self.room);
            let mut held = std::mem::take(&mut r.held);
            held.retain(|h| r.viewers.iter().any(|w| w.user == h.0));
            held
        };
        held.iter().for_each(|(user, method, data)| (self.send)(user, method, data));
        if self.is_over() {
            let all = self.everyone();
            return self.tell_end(&all);
        }
        self.ask_again();
    }
    pub fn is_over(&self) -> bool {
        self.ended.is_some()
    }
    /// Whether an error was shown in the game by now, or would have been if it were not made again.
    pub fn went_wrong(&self) -> bool {
        lock(&self.room).wrong || self.desk.as_ref().is_some_and(|d| lock(d).wrong)
    }
    /// Stands for all that has happened in the game: after something else, it would be another.
    pub fn mark(&self) -> u32 {
        let h = &self.game.vm.heap;
        let (who, what) = self.asked.as_ref().map_or(("", ""), |q| (&q.0, &q.2));
        let mut out = 0xcbf2_9ce4_8422_2325u64;
        for b in h.rng.to_le_bytes().iter().chain(&h.next_id.to_le_bytes()).chain(who.as_bytes()).chain(what.as_bytes()).chain(&[self.is_over() as u8]) {
            out = (out ^ *b as u64).wrapping_mul(0x100_0000_01b3);
        }
        (out ^ out >> 32) as u32
    }
    /// Does something with the game that leaves no trace in it.
    fn aside<T>(&mut self, f: impl FnOnce(&mut Vm, &V) -> R<T>) -> Result<T, String> {
        // None while a diary is played again, as who is asked next has to come out as it did.
        let limit = self.pace.is_none().then_some(self.longest_look);
        let (vm, game) = (&mut self.game.vm, self.game.game.clone());
        let mut out = None;
        match vm.look_for(limit, |vm| {
            out = Some(f(vm, &game)?);
            Ok(V::Null)
        }) {
            Ok(_) => Ok(out.unwrap()),
            Err(e) => Err(vm.describe(&e)),
        }
    }
    fn views(&mut self, all: &[Viewer], asked: Option<u32>) -> Vec<String> {
        let name = self.name();
        self.aside(|vm, game| Ok(views(vm, game, &name, all, asked))).unwrap_or_else(|_| vec![String::new(); all.len()])
    }
    /// Shows everyone the game.
    fn tell(&mut self, method: &str) {
        let all = self.everyone();
        self.tell_these(&all, method, |v| v);
    }
    /// Says how the game has ended.
    fn tell_end(&mut self, all: &[Viewer]) {
        if let Some(how) = self.ended.clone() {
            self.tell_these(all, "GAME_OVER", |v| message(&v, Some(&how), ""));
        }
    }
    /// Sends these the same kind of message, each with their own view in it. One that would be nothing
    /// but a view that could not be made is not sent.
    fn tell_these(&mut self, all: &[Viewer], method: &str, data: impl Fn(String) -> String) {
        if self.desk.is_some() || lock(&self.room).replay.quiet {
            return;
        }
        for (w, v) in all.iter().zip(self.views(all, None)) {
            let data = data(v);
            if !data.is_empty() {
                (self.send)(&w.user, method, &data);
            }
        }
    }
    fn everyone(&self) -> Vec<Viewer> {
        lock(&self.room).viewers.clone()
    }
    fn say(&mut self, user: &str, text: &str, color: &str, kind: &str) {
        if self.desk.is_some() {
            return;
        }
        let name = self.name();
        let turn = if kind == "TALK" { None } else { self.aside(|vm, g| Ok(turn(vm, g, &name))).ok().flatten() };
        let time = lock(&self.room).replay.time();
        let line = chat(user, text, color, kind, turn.as_deref(), Some(time));
        self.everyone().iter().for_each(|w| (self.send)(&w.user, "CHATMESSAGE", &line));
    }

    pub fn start(&mut self) {
        for w in self.everyone() {
            let name = self.aside(|vm, g| {
                let p = vm.call_str(g, "getPlayer", &[V::Id(w.player.unwrap())])?;
                let n = vm.call_str(&p, "getLogName", &[])?;
                vm.str(&n)
            });
            self.say("", &format!("{} has joined the game", name.unwrap_or(w.user)), "ORANGE", "GAME");
        }
        self.tell("GAME_INIT");
        let s = self.timed(Game::start);
        self.settle(s);
        self.show();
        self.game.rest();
    }

    /// Someone with no seat looks on. They see what is on the table and no hand. Whoever asks for that
    /// again may have lost their connection, and what they were sent since with it.
    pub fn watch(&mut self, user: &str) {
        let there = self.everyone().into_iter().find(|w| w.user == user);
        let comes = there.is_none();
        let w = there.unwrap_or_else(|| {
            let V::Id(id) = self.game.vm.uuid() else { unreachable!() };
            let w = Viewer { user: user.into(), id, player: None };
            lock(&self.room).viewers.push(w.clone());
            w
        });
        if self.is_over() {
            // The last move may have been in line when they asked.
            self.tell_end(&[w]);
        } else if w.player.is_none() {
            self.tell_these(&[w], "GAME_INIT", |v| v);
        }
        if comes {
            self.say(user, " has started watching", "BLUE", "STATUS");
        }
    }
    pub fn leave(&mut self, user: &str) {
        let mut r = lock(&self.room);
        let before = r.viewers.len();
        r.viewers.retain(|w| w.user != user || w.player.is_some());
        if r.viewers.len() < before {
            drop(r);
            self.say(user, " has stopped watching", "BLUE", "STATUS");
        }
    }
    pub fn talk(&mut self, user: &str, text: &str) {
        let text = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
        self.say(user, &text, "BLUE", "TALK");
    }

    /// An answer to the open question. Anyone else's says nothing, as in XMage.
    pub fn answer(&mut self, user: &str, a: Answer) {
        if !self.is_over() && self.asked.as_ref().is_some_and(|q| q.0 == user) {
            self.go(a);
        }
    }
    /// A named id, or one that names nothing here and so is refused by whatever asked.
    pub fn named(&self, id: &str) -> Answer {
        Answer::Id(self.game.vm.id_parse(id).unwrap_or(0))
    }
    /// An answer in words.
    pub fn name_of(&mut self, a: Option<Answer>) -> String {
        match a {
            Some(Answer::Id(n)) => self.aside(|vm, g| {
                let o = vm.call_str(g, "getObject", &[V::Id(n)])?;
                let o = if o.is_null() { vm.call_str(g, "getPlayer", &[V::Id(n)])? } else { o };
                if o.is_null() { Ok("nothing".into()) } else { vm.call_str(&o, "getName", &[]).and_then(|n| vm.str(&n)) }
            }).unwrap_or_default(),
            a => format!("{a:?}"),
        }
    }
    /// What the new protocol gets wrong at this moment, going by the old one: in the state of these
    /// seats, and in the question if this answer to it was given once and is not offered.
    pub fn doubt(&mut self, seats: &[usize], answer: Option<(&str, &Answer)>) -> Vec<String> {
        let Some(d) = self.desk.clone() else { return vec![] };
        let mut out = vec![];
        let asked = self.asked.as_ref().filter(|_| !self.is_over()).map(|a| a.0.clone());
        for i in seats {
            // A computer looks at nothing.
            let Some(w) = self.everyone().into_iter().find(|w| w.player.is_some() && w.player == self.game.players.get(*i).copied()) else { continue };
            let ask = asked.as_ref() == Some(&w.user);
            let old = match self.aside(|vm, g| view(vm, g, &w, ask)) {
                Ok(v) => v,
                Err(e) => return vec![format!("no view: {e}")],
            };
            let (now, numbers) = lock(&d).seen(*i);
            // A spell is known by its card, and half a card by the whole.
            let me = std::cell::RefCell::new(&mut *self);
            let number = |id: &str| {
                let mut me = me.borrow_mut();
                let Some(n) = me.game.vm.id_parse(id) else { return 0 };
                numbers.get(&n).copied().unwrap_or_else(|| {
                    let whole = me.aside(|vm, g| {
                        let spell = vm.call_str(g, "getSpell", &[V::Id(n)])?;
                        let n = if spell.is_null() { V::Id(n) } else { vm.call_str(&spell, "getSourceId", &[])? };
                        let card = vm.call_str(g, "getCard", &[n])?;
                        if card.is_null() { return Ok(V::Null) }
                        let card = vm.call_str(&card, "getMainCard", &[])?;
                        vm.call_str(&card, "getId", &[])
                    });
                    if let Ok(V::Id(n)) = whole { numbers.get(&n).copied().unwrap_or(0) } else { 0 }
                })
            };
            let question = lock(&d).asked(*i).filter(|_| ask).map(|a| a.0);
            let found = crate::doubt::compare(&old, &now, question.as_ref(), &number);
            out.extend(found);
        }
        let Some((user, a)) = answer.filter(|a| asked.as_deref() == Some(a.0)) else { return out };
        let Some(seat) = self.game.names.iter().position(|n| n == user) else { return out };
        let what = match a {
            Answer::Id(n) => Do::Id(*n),
            Answer::Bool(true) => Do::Yes,
            Answer::Bool(false) => Do::No,
            Answer::Int(n) => Do::Int(*n),
            Answer::Text(t) => Do::Text(t.clone()),
            Answer::Mana(c, _) => Do::Mana(*c),
            _ => return out,
        };
        let open = lock(&d).asked(seat);
        let name = if let Answer::Id(n) = a { self.name_of(Some(Answer::Id(*n))) } else { String::new() };
        match open {
            None => out.push("nothing is asked".into()),
            Some((ask, open)) if !open.offers(&what) => {
                let offered: Vec<String> = ask.choices.iter().take(12).map(|c| c.text.chars().take(30).collect()).collect();
                out.push(format!("not offered: {what:?} {name} at {:?} {} of {} [{}]", ask.kind.as_known().unwrap_or_default(), ask.text.chars().take(160).collect::<String>(), ask.choices.len(), offered.join("|")));
            }
            _ => {}
        }
        out
    }
    /// Something a player may do whenever they like.
    pub fn act(&mut self, user: &str, what: Sym, about: Option<String>) {
        let Some(p) = self.seat(user) else { return };
        if self.is_over() {
            return;
        }
        let p = match &self.game.status {
            // At a desk that is a choice of this question's, and it may be about somebody else, whose turn
            // they play. By the old protocol it is what they did themselves, as in XMage.
            Some(q) if what.str() == "UNDO" && self.desk.is_some() => q.player,
            _ => p,
        };
        let before = self.asked.clone();
        self.go(if what.str() == "CONCEDE" { Answer::Concede(p) } else { Answer::Act(p, what, about) });
        // The table takes the question away as it sends some of these. If it still stands, put it again.
        let shown = what.str().starts_with("PASS_PRIORITY_UNTIL") || what.str() == "UNDO";
        if let (true, false, Some(q)) = (shown, self.is_over(), before) {
            if q.0 == user && self.asked.as_ref() == Some(&q) {
                self.ask_again();
            }
        }
    }
    fn go(&mut self, a: Answer) {
        self.step(a);
        self.show();
        self.game.rest();
    }
    fn step(&mut self, a: Answer) {
        self.moves += 1;
        self.make(a);
    }
    fn make(&mut self, a: Answer) {
        match &a {
            Answer::Text(Some(t)) if trips(t) && t == "trip thread" => panic!("tripped"),
            Answer::Text(Some(t)) if trips(t) => std::process::abort(),
            _ => {}
        }
        self.late = false;
        let late = self.pace == Some(Pace::Late);
        if let Some(d) = &self.desk {
            lock(d).moves();
        }
        let s = self.timed(|g| if late { g.late(a) } else { g.answer(a) });
        self.settle(s);
    }
    /// Says how the start or the next move went the first time, if a diary knows that.
    pub fn recalls(&mut self, what: Recall) {
        self.pace = what.pace;
        self.replay(|r| (r.ended, r.told) = (what.pace.is_some(), what.told));
        // Also for looking at the game in between, which says who is asked next.
        self.game.vm.sure = what.pace.is_some();
    }
    /// Whether the last move was given up because it took too long, or too much memory. Says so once, as
    /// what comes next may be no move that takes any.
    pub fn was_late(&mut self) -> bool {
        std::mem::take(&mut self.late)
    }
    /// Gives the game as long as a move may take, unless it is known how that went.
    fn timed(&mut self, f: impl FnOnce(&mut Game) -> Status) -> Status {
        lock(&self.room).missed.clear();
        self.game.vm.besides_left = self.longest_look;
        self.game.vm.deadline = self.pace.is_none().then(|| Instant::now() + self.longest);
        let s = f(&mut self.game);
        self.game.vm.deadline = None;
        s
    }

    /// Someone follows the game from this seat, or watches it if there is none of that number.
    pub fn follow(&mut self, seat: usize, f: Follower, stream: u32, n: u32) {
        let Some(d) = &self.desk else { return };
        let shown = lock(d).follow(seat, f, stream, n);
        if !shown {
            self.joined();
        }
    }
    /// Someone is at the desk who has not been shown the game as it is.
    pub fn joined(&mut self) {
        // If there is more to do, the open question may be answered for them. Until it is known what that
        // comes to, there is only the table to be seen.
        if self.more {
            self.show_table();
        } else {
            self.show();
        }
    }
    /// Shows the game as it is, at a desk.
    fn show(&mut self) {
        self.present(false);
    }
    /// The same without a question.
    fn show_table(&mut self) {
        let Some(d) = self.desk.clone() else { return };
        if let Err(e) = self.aside(|vm, g| lock(&d).show(vm, g, None, false, None)) {
            eprintln!("[engine] {}: could not show the game: {e}", self.name());
        }
    }
    /// Shows it with the open question, unless that may be answered here and can be: then the answer comes
    /// back, and nobody has been shown anything.
    fn present(&mut self, may: bool) -> Option<ask::Said> {
        let d = self.desk.clone()?;
        let Some((seat, q)) = self.seat_asked().zip(self.game.status.clone()) else {
            self.show_table();
            return None;
        };
        let (me, to, n) = (q.player, self.game.players[seat], self.number());
        let (all, mut round, mut trail) = (self.manners[seat].all, self.round.take(), std::mem::take(&mut self.trails[seat]));
        let (mut looked, mut until, before) = (None, None, round.as_ref().map_or(0, |r| r.now));
        let mut ended = None;
        let mut say = |o: &mut Open, m: &Moment, cards: auto::Cards, shown: bool| {
            // Whoever plays somebody else's turn is asked for that player, whose main phase it then is.
            let me = if o.ask.player != 0 { o.ask.player } else { me };
            if let Some(r) = round.as_mut().filter(|r| may && r.seat == seat) {
                let l = Looked::new(n, seat, me, &o.ask, m, cards);
                if let Some((said, u, did)) = r.says(&l).and_then(|(picks, u)| Some((o.take(&o.ask, &picks).ok()?, u, l.is_priority() && !picks.is_empty()))) {
                    until = Some((u, did));
                    return Some(said);
                }
            }
            let only = if may && !all { auto::only(&o.ask, m, cards, me, shown) } else { None };
            if let Some(said) = only.and_then(|picks| o.take(&o.ask, &picks).ok()) {
                return Some(said);
            }
            // It is for them to answer.
            let l = Looked::new(n, seat, me, &o.ask, m, cards);
            if let Some(r) = round.take_if(|r| may && (r.seat == seat || !r.is_on(m.turn.number))) {
                if r.seat == seat {
                    r.leave(&mut trail);
                }
                ended = Some(r);
            }
            o.ask.choices.iter_mut().zip(trail.rounds(&l)).for_each(|(c, n)| c.round = n);
            o.ask.repeats = round.as_ref().filter(|r| r.seat != seat && l.is_priority()).map_or(0, Round::left);
            looked = Some(l);
            None
        };
        let said = self.aside(|vm, g| lock(&d).show(vm, g, Some((&q, to, n)), false, Some(&mut say)));
        self.trails[seat] = trail;
        self.round = round;
        self.looked = looked.or(self.looked.take());
        if let Some(r) = ended.filter(|r| !r.is_done()) {
            self.interrupted(&r);
            self.present(false);
        }
        match said {
            Ok(said) => {
                if let Some((u, did)) = until {
                    self.pass_on(seat, u, None, did);
                    let r = self.round.as_ref().filter(|r| r.now != before);
                    if let Some(r) = r {
                        lock(&d).round(&self.game.names[r.seat]);
                    }
                }
                return said;
            }
            Err(e) => eprintln!("[engine] {}: could not show {} {:?}: {e}", self.name(), q.kind, q.text),
        }
        if let Err(e) = self.aside(|vm, g| lock(&d).show(vm, g, Some((&q, to, n)), true, None)) {
            eprintln!("[engine] {}: could not show it as it is: {e}", self.name());
        }
        None
    }
    /// Tells whoever went round a loop that it did not come to its end.
    fn interrupted(&mut self, r: &Round) {
        let Some(d) = self.desk.clone() else { return };
        lock(&d).tell(Kind::KIND_NOTICE, &format!("The loop ended in round {} of {}.", r.now, r.times), self.game.players.get(r.seat).copied());
    }
    /// The open question in words, and whose it is.
    pub fn about(&self) -> String {
        format!("{:?}", self.game.status.as_ref().map(|q| (q.kind, &q.text, q.player)))
    }
    /// The open question's number.
    pub fn number(&self) -> u32 {
        self.moves + 1
    }
    /// What the player in this seat has chosen. `heard` is called once that is understood and written
    /// down, before anything comes of it.
    pub fn pick(&mut self, seat: usize, x: &proto::Answer, heard: impl FnOnce()) -> Result<(), Refused> {
        let (q, picks) = (x.q, &x.picks[..]);
        let late = || (Code::CODE_TOO_LATE, "that question is not open any more".to_string());
        let d = self.desk.clone().ok_or_else(late)?;
        let user = self.game.names.get(seat).cloned().ok_or_else(late)?;
        if self.is_over() || q != self.number() || self.asked.as_ref().is_none_or(|a| a.0 != user) {
            return Err(late().into());
        }
        let mut asked = lock(&d).asked(seat);
        if asked.is_none() {
            // It was forgotten while the game slept.
            self.show();
            asked = lock(&d).asked(seat);
        }
        let (sent, open) = asked.ok_or((Code::CODE_FAILED, "the question cannot be read".to_string()))?;
        // It was read when everything had another number, such as before a crash.
        if x.stream != 0 && x.stream != lock(&d).stream(seat) {
            return Err(late().into());
        }
        let test = picks.first().filter(|p| trips(&p.text));
        let (first, goal) = match test {
            Some(p) => (Some(Do::Text(Some(p.text.clone()))), None),
            None => open.take(&sent, picks).map_err(|text| Refused { code: Code::CODE_BAD_ANSWER, text, words: open.words_like(picks) })?,
        };
        let (priority, until) = (sent.kind == Asks::KIND_PRIORITY, x.until.as_known().unwrap_or_default());
        let looked = self.looked.take().filter(|l| l.q == q && l.seat == seat);
        let others = self.round.as_ref().is_some_and(|r| r.seat != seat);
        let mut round = None;
        if x.times > 1 && !(others && priority && picks.is_empty()) {
            let begun = looked.as_ref().ok_or("this cannot be repeated".to_string()).and_then(|l| Round::begin(&self.trails[seat], l, picks, until, x.times));
            match begun {
                Ok(r) => round = Some(r),
                Err(text) => {
                    self.looked = looked;
                    return Err(Refused { code: Code::CODE_BAD_ANSWER, text, words: vec![] });
                }
            }
        }
        self.free = (0, Instant::now());
        // To do something is to have done with a loop, one's own or somebody else's.
        if priority && !picks.is_empty() || round.is_some() {
            if let Some(r) = self.round.take() {
                r.leave(&mut self.trails[r.seat]);
                if r.seat != seat {
                    self.interrupted(&r);
                }
            }
        } else if let Some(r) = self.round.as_mut().filter(|r| r.seat != seat && priority && x.times > 0) {
            r.let_go(seat, x.times);
        }
        if let Some(l) = &looked {
            self.trails[seat].add(l, picks, until);
        }
        if let Some(r) = round {
            lock(&d).round(&user);
            self.round = Some(r);
        }
        let always = x.always.as_known().filter(|a| priority && *a != Always::ALWAYS_UNSPECIFIED);
        self.pass_on(seat, until, always, priority && !picks.is_empty());
        self.goals[seat].extend(goal);
        let next = first.or_else(|| self.wanted());
        if next.is_none() {
            // Whatever can be picked has to lead somewhere, so this is a fault of ours.
            eprintln!("[engine] {}: nothing comes of {picks:?} for {:?} {}", self.name(), sent.kind, sent.text);
            lock(&d).ask_again(seat);
            self.sorry("That could not be done.");
        }
        self.run(next, heard);
        Ok(())
    }
    /// Makes this move, and then every other that follows from what is known, until somebody has to be
    /// asked. `heard` is called when the first is written down.
    fn run(&mut self, mut next: Option<Do>, heard: impl FnOnce()) {
        let mut heard = Some(heard);
        while let Some(x) = next.take() {
            let Some((user, p)) = self.asked.as_ref().zip(self.game.status.as_ref()).map(|(a, q)| (a.0.clone(), q.player)) else { break };
            self.note(&user, x.clone(), p);
            if let Some(heard) = heard.take() {
                heard();
            }
            self.step(x.answer(p));
            next = self.follows();
            self.game.rest();
            self.noted();
        }
        if let Some(heard) = heard {
            heard();
        }
    }
    /// What there is to say to the open question without asking anybody. If there is nothing, everyone is
    /// shown the game.
    fn follows(&mut self) -> Option<Do> {
        self.outlived();
        let next = self.wanted();
        self.more = next.is_none() && !self.is_over() && self.began.is_some_and(|b| b.elapsed() > SLICE);
        if let Some(d) = self.desk.as_ref().filter(|_| self.more) {
            // Else the last question would seem to be open until all of it is done.
            lock(d).close();
        }
        let next = next.or_else(|| if self.more { None } else { self.passes().or_else(|| self.only()) });
        self.game.vm.hurry = next.is_some();
        next
    }
    /// A turn on a thread begins.
    pub fn begins(&mut self) {
        self.began = Some(Instant::now());
    }
    /// Whether it broke off what it was doing. Nobody has been shown the open question yet.
    pub fn has_more(&self) -> bool {
        self.more
    }
    pub fn carry_on(&mut self) {
        if self.more {
            let next = self.follows();
            self.run(next, || {});
        }
    }
    /// Shows everyone the game, unless there is only one answer to its question.
    fn only(&mut self) -> Option<Do> {
        let seat = self.seat_asked();
        let may = seat.is_some() && self.is_free();
        // It takes too long, or the game is over.
        if !may && self.end_round() {
            self.present(false);
            return None;
        }
        let (first, goal) = self.present(may)?;
        self.goals[seat?].extend(goal);
        let next = first.or_else(|| self.wanted());
        if next.is_none() {
            self.show();
        }
        next
    }
    /// Counts a question that is answered for a player, if that can go on.
    fn is_free(&mut self) -> bool {
        if let Some(r) = &self.round {
            return !r.is_late();
        }
        self.free.0 += 1;
        self.free.0 <= FREE && self.free.1.elapsed() < FREELY
    }
    /// The seat of whoever has to answer.
    fn seat_asked(&self) -> Option<usize> {
        let to = self.seat(&self.asked.as_ref().filter(|_| !self.is_over())?.0)?;
        self.game.players.iter().position(|p| *p == to)
    }
    /// Notes until when somebody passes, or that they do not any more, as they answer.
    fn pass_on(&mut self, seat: usize, until: Until, always: Option<Always>, did: bool) {
        if did {
            self.skips[seat] = None;
        }
        if until != Until::UNTIL_UNSPECIFIED || always.is_some() {
            let me = self.game.players[seat];
            match self.spot(me, always.is_some()) {
                Ok((at, top)) => {
                    let again = always.and_then(|a| auto::again(a, top, at.turn));
                    self.always[seat].retain(|a| a.1.is_none_or(|t| t == at.turn));
                    self.always[seat].extend(again);
                    if until != Until::UNTIL_UNSPECIFIED {
                        self.skips[seat] = Some(Skip::new(until, &at, did));
                    }
                    if until == Until::UNTIL_END_STEP && !self.manners[seat].ends {
                        // The game has to stop there for this to end there.
                        self.settle_manner(seat, Manner { ends: true, ..self.manners[seat] }, || {});
                    }
                }
                Err(e) => eprintln!("[engine] {}: cannot pass for them: {e}", self.name()),
            }
        }
        self.tell_passing(seat);
    }
    /// Where the game is for this player, and what is on top of the stack if that is wanted.
    fn spot(&mut self, me: u32, top: bool) -> Result<(Spot, String), String> {
        self.aside(|vm, g| {
            let top = if top { let t = host::call_static(vm, "convoke.Look", "top", std::slice::from_ref(g))?; vm.str(&t)? } else { String::new() };
            Ok((Spot::read(vm, g, me)?, top))
        })
    }
    fn tell_passing(&mut self, seat: usize) {
        if let Some(d) = &self.desk {
            lock(d).passing[seat] = self.skips[seat].as_ref().map_or(Until::default(), |s| s.until);
        }
    }
    /// The answer of somebody who has said that they pass here.
    fn passes(&mut self) -> Option<Do> {
        let q = self.game.status.clone()?;
        let seat = self.seat_asked()?;
        let me = self.game.players[seat];
        if let Some(r) = &self.round {
            let lets = r.lets(seat);
            // A loop with a number is no draw.
            let answered = q.text.contains(ours::LOOPING) || lets && q.player == me && ask::is_priority(&q);
            if answered {
                let turn = self.turn();
                if self.round.as_ref().is_some_and(|r| r.is_on(turn)) {
                    return Some(Do::No);
                }
            }
        }
        // Whoever plays somebody else's turn is asked for them each time.
        if q.player != me || self.skips[seat].is_none() && self.always[seat].is_empty() && !self.manners[seat].ends || !self.is_free() {
            return None;
        }
        let (fight, all) = (ask::is_attack(&q), !self.always[seat].is_empty());
        if !fight && !ask::is_priority(&q) {
            return None;
        }
        let (at, top) = self.spot(me, all).map_err(|e| eprintln!("[engine] {}: cannot pass for them: {e}", self.name())).ok()?;
        if fight {
            let past = at.active == me && self.skips[seat].as_ref().is_some_and(|s| s.is_past_fighting(at.turn));
            // Unless some have to.
            self.goals[seat].extend(past.then(Goal::no_attack));
            return if past { self.wanted() } else { None };
        }
        if self.always[seat].iter().any(|a| a.0 == top && a.1.is_none_or(|t| t == at.turn)) {
            return Some(Do::No);
        }
        match self.skips[seat].as_mut().map(|s| s.go(me, &at)) {
            Some(Go::Pass) => return Some(Do::No),
            Some(Go::Ask) => return None,
            Some(Go::Over) => {
                self.skips[seat] = None;
                self.tell_passing(seat);
                return None;
            }
            None => {}
        }
        self.manners[seat].is_no_stop(at.active == me, &at).then_some(Do::No)
    }
    /// How much the player in this seat wants to be asked from now on.
    pub fn set(&mut self, seat: usize, x: &proto::Settings, heard: impl FnOnce()) {
        let steps = |s: &buffa::MessageField<proto::Stops, buffa::Inline<proto::Stops>>| auto::steps(s.is_set().then(|| &**s));
        if self.is_over() || self.manners.get(seat).is_none() {
            return heard();
        }
        let m = Manner { mine: steps(&x.mine), theirs: steps(&x.theirs), all: x.ask_all, ends: self.manners[seat].ends };
        if m == self.manners[seat] {
            return heard();
        }
        self.settle_manner(seat, m, heard);
    }
    fn settle_manner(&mut self, seat: usize, m: Manner, heard: impl FnOnce()) {
        let user = self.game.names[seat].clone();
        self.before(&user, Move::Settings(m));
        heard();
        self.manner(&user, m);
        self.noted();
    }
    /// The turn it is, counting every player's.
    fn turn(&mut self) -> u32 {
        self.aside(|vm, g| {
            let state = vm.call_str(g, "getState", &[])?;
            let n = vm.call_str(&state, "getTurnNum", &[])?;
            vm.int(&n)
        }).unwrap_or(0).max(0) as u32
    }
    /// A loop has ended if whoever went round it is out of the game.
    fn outlived(&mut self) {
        let Some(p) = self.round.as_ref().map(|r| self.game.players[r.seat]) else { return };
        let still = self.aside(|vm, g| {
            let p = vm.call_str(g, "getPlayer", &[V::Id(p)])?;
            Ok(vm.call_str(&p, "isInGame", &[])?.truthy())
        });
        if still == Ok(false) {
            self.end_round();
        }
    }
    /// Has done with the loop somebody goes round, if anyone does.
    fn end_round(&mut self) -> bool {
        let Some(r) = self.round.take() else { return false };
        r.leave(&mut self.trails[r.seat]);
        self.interrupted(&r);
        true
    }
    /// The same as it is done, and done again from a diary. The question that is open stays the same.
    pub fn manner(&mut self, user: &str, m: Manner) {
        let Some(seat) = self.game.names.iter().position(|n| n == user).filter(|s| !self.is_over() && *s < self.manners.len()) else { return };
        self.manners[seat] = m;
        self.make(Answer::Act(self.game.players[seat], intern("STOPS"), Some(m.told())));
        self.game.rest();
    }
    /// The player in this seat wants to be asked again.
    pub fn attend(&mut self, seat: usize) {
        if self.is_over() || self.skips.get(seat).is_none() {
            return;
        }
        self.skips[seat] = None;
        self.always[seat].clear();
        self.tell_passing(seat);
        match &mut self.round {
            Some(r) if r.seat != seat => r.attend(seat),
            _ => drop(self.end_round()),
        }
        // If there is more to do, that comes to a question.
        if !self.more {
            self.show();
        }
    }
    /// The player in this seat gives up.
    pub fn concede(&mut self, seat: usize, heard: impl FnOnce()) {
        let (Some(user), Some(p)) = (self.game.names.get(seat).cloned(), self.game.players.get(seat).copied()) else { return heard() };
        if self.is_over() || self.desk.is_none() {
            return heard();
        }
        self.goals[seat].clear();
        self.skips[seat] = None;
        self.tell_passing(seat);
        // The table is another one from here on, whoever's loop it was.
        self.end_round();
        self.before(&user, Move::Act(intern("CONCEDE"), None));
        heard();
        self.step(Answer::Concede(p));
        let next = self.follows();
        self.game.rest();
        self.noted();
        self.run(next, || {});
    }
    /// Ends the game without a winner.
    pub fn stop(&mut self, why: &str) {
        if !self.is_over() {
            self.finish(why);
            self.show();
        }
    }
    /// Tells everyone at the desk of something that went wrong.
    pub fn sorry(&mut self, text: &str) {
        if let Some(d) = &self.desk {
            lock(d).tell(Kind::KIND_ERROR, text, None);
        }
        self.show();
    }
    fn note(&mut self, user: &str, x: Do, player: u32) {
        let id = |n| self.game.vm.id_text(n);
        let m = match x {
            Do::Id(n) => Move::Named(id(n)),
            Do::Yes => Move::Bool(true),
            Do::No => Move::Bool(false),
            Do::Int(n) => Move::Int(n),
            Do::Text(t) => Move::Text(t),
            Do::Mana(c) => Move::Mana(c, id(player)),
            Do::Back => Move::Act(intern("UNDO"), None),
        };
        self.before(user, m);
    }
    fn before(&mut self, user: &str, m: Move) {
        let lap = self.desk.as_ref().and_then(|d| lock(d).lap());
        let at = now();
        self.at(Some(at));
        if let Some(s) = &self.scribe {
            s.before(user, &m, lap.as_ref(), at);
        }
    }
    fn noted(&mut self) {
        self.at(None);
        if let Some(s) = &self.scribe {
            s.after(self.mark(), self.is_over(), self.late);
        }
    }
    /// What the open question's player has said already that answers it.
    fn wanted(&mut self) -> Option<Do> {
        let q = self.game.status.clone().filter(|_| !self.is_over())?;
        let seat = self.seat_asked()?;
        let mut goals = std::mem::take(&mut self.goals[seat]);
        let mut found = None;
        let seats = self.game.players.clone();
        let mut at = goals.len();
        while at > 0 && found.is_none() {
            at -= 1;
            let g = &mut goals[at];
            let next = self.aside(|vm, game| {
                let mut known = Known::default();
                let mut r = Reader::new(vm, game, &mut known, &seats, false, ALL)?;
                g.next(&mut r, &q)
            });
            match next {
                Ok(Next::Say(d)) => found = Some(d),
                Ok(Next::Wait) => {}
                Ok(Next::Over) => drop(goals.remove(at)),
                Err(e) => {
                    eprintln!("[engine] {}: {:?}: {e}", self.name(), goals[at]);
                    goals.remove(at);
                }
            }
        }
        self.goals[seat] = goals;
        found
    }
    fn ask_again(&mut self) {
        if let Some(q) = self.game.status.clone() {
            self.ask(&q);
        }
    }

    fn settle(&mut self, mut s: Status) {
        loop {
            match s {
                Status::Asking(q) => {
                    // Without news, the question that was open still is.
                    if self.game.news.iter().any(|e| e.kind == q.kind) || self.asked.is_none() {
                        self.failures = 0;
                        self.ask(&q);
                    }
                    return;
                }
                Status::Over => {
                    let g = self.game.game.clone();
                    let how = self.game.text(&g, "getWinner");
                    self.tell("GAME_UPDATE");
                    return self.finish(&how);
                }
                Status::Deserted => return self.finish(DESERTED),
                Status::Late(e) => {
                    self.late = true;
                    s = Status::Failed(e);
                }
                Status::Failed(e) => {
                    if !lock(&self.room).replay.is_old() {
                        eprintln!("[engine] {}: {e}", self.name());
                    }
                    self.failures += 1;
                    let why = e.lines().next().unwrap_or("");
                    let text = format!("{FAILED}: {why}");
                    if let Some(d) = &self.desk {
                        lock(d).tell(Kind::KIND_ERROR, &text, None);
                    } else {
                        self.everyone().iter().for_each(|w| deliver(&self.room, &self.send, &w.user, "GAME_ERROR", quoted(&text)));
                    }
                    if self.failures >= TRIES {
                        return self.finish(&format!("{BROKEN}: {why}"));
                    }
                    if let Some(d) = &self.desk {
                        lock(d).takes_back();
                    }
                    s = self.timed(Game::retreat);
                    match &s {
                        Status::Asking(q) => {
                            let q = q.clone();
                            return self.ask(&q);
                        }
                        Status::Failed(_) | Status::Late(_) => return self.finish(BROKEN),
                        Status::Over | Status::Deserted => {}
                    }
                }
            }
        }
    }
    fn finish(&mut self, how: &str) {
        self.ended = Some(how.into());
        self.asked = None;
        if let Some(d) = self.desk.clone() {
            let players = self.game.players.clone();
            let won = self.aside(|vm, g| {
                let mut out = vec![];
                for p in players {
                    let it = vm.call_str(g, "getPlayer", &[V::Id(p)])?;
                    if vm.call_str(&it, "hasWon", &[])?.truthy() {
                        out.push(p);
                    }
                }
                Ok(out)
            });
            lock(&d).end(won.unwrap_or_default(), &crate::see::plain(how));
        }
        let all = self.everyone();
        self.tell_end(&all);
    }

    /// Puts a question to whoever has to answer it, and tells the others who is being waited for.
    fn ask(&mut self, q: &Question) {
        let all = self.everyone();
        let to = self.aside(|vm, g| {
            let p = vm.call_str(g, "getPlayer", &[V::Id(q.player)])?;
            // Someone else may be playing this turn for them.
            let V::Id(c) = vm.call_str(&p, "getTurnControlledBy", &[])? else { return Err(vm.npe("who is asked")) };
            Ok(c)
        }).unwrap_or_else(|e| {
            eprintln!("[engine] {}: {e}", self.name());
            q.player
        });
        let asked = all.iter().find(|w| w.player == Some(to)).map(|w| w.id);
        if self.desk.is_some() || lock(&self.room).replay.quiet {
            // Who may answer is all there is to know.
            self.asked = all.iter().find(|w| Some(w.id) == asked).map(|w| (w.user.clone(), "", q.text.clone())).or(self.asked.take());
            return;
        }
        let waiting = self.aside(|vm, g| {
            let who = vm.call_str(g, "getPlayer", &[V::Id(to)])?;
            let name = vm.call_str(&who, "getLogName", &[])?;
            let step = vm.call_str(g, "getTurnStepType", &[])?;
            let step = if step.is_null() { String::new() } else { format!("{} - ", vm.str(&step)?) };
            Ok(format!("{step}Waiting for {}", vm.str(&name)?))
        }).unwrap_or_else(|e| {
            eprintln!("[engine] {}: {e}", self.name());
            "Waiting".into()
        });
        let seen = self.views(&all, asked);
        for (w, seen) in all.iter().zip(&seen).filter(|w| Some(w.0.id) == asked) {
            let sent = self.aside(|vm, g| question(vm, g, q, to, seen));
            let (method, data) = sent.unwrap_or_else(|e| {
                eprintln!("[engine] {}: question {} {:?}: {e}", self.name(), q.kind, q.text);
                ("GAME_ASK", message(seen, Some(&q.text), ""))
            });
            self.asked = Some((w.user.clone(), method, q.text.clone()));
            (self.send)(&w.user, method, &data);
        }
        for (w, seen) in all.iter().zip(&seen).filter(|w| Some(w.0.id) != asked) {
            (self.send)(&w.user, "GAME_UPDATE_AND_INFORM", &message(seen, Some(&waiting), ""));
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::vm::program::Program;

    /// Leaves this game no time for anything.
    pub fn rush(l: &mut Live) {
        l.longest = Duration::ZERO;
    }

    /// A game with nothing of XMage in it. It tells its first player that it begins, and then asks them for
    /// a number, shows everyone the table and tells them which it was, over and over. At 0 it breaks, and
    /// at 9 as well, but by then the game has begun anew.
    pub struct Little(std::path::PathBuf, Arc<Program>);
    impl Little {
        pub fn new(name: &str) -> Little {
            let dir = std::env::temp_dir().join(format!("java-{name}-{}", std::process::id()));
            for (path, java) in [
                ("t/Kind", "package t; public enum Kind { INFO, UPDATE }"),
                ("t/Player", "package t; public class Player {
                    java.util.UUID id;
                    java.util.UUID by;
                    Player(java.util.UUID id, java.util.UUID by) { this.id = id; this.by = by; }
                    java.util.UUID getTurnControlledBy() { return by; }
                    String getLogName() { return \"somebody\"; }
                    boolean isInGame() { return true; }
                }"),
                ("t/Game", "package t; import java.util.UUID; public class Game {
                    UUID unseen;
                    String why;
                    int size;
                    int seen;
                    int more;
                    boolean slow;
                    boolean stuck;
                    Object kept;
                    String playable = \"what can be played\";
                    void ask() {}
                    int answer() { return 0; }
                    void inform(String text) {}
                    void update(Kind kind) {}
                    void start(Object options) {
                        inform(\"it begins\");
                        while (true) {
                            ask();
                            int n = answer();
                            if (n == 9) {
                                turn = 1;
                                next = first;
                                inform(\"begins anew\");
                            }
                            if (n == 8) return;
                            if (n == 0 || n == 9) throw new IllegalStateException(\"it broke\");
                            int left = more;
                            do {
                                update(Kind.UPDATE);
                            } while (left-- != 0);
                            inform(\"number \" + n);
                            for (int i = 0; i < 20000; i++) {}
                        }
                    }
                    void hides(UUID player, String why) { unseen = player; this.why = why; }
                    void takes(int size) { this.size = size; }
                    void says(String playable) { this.playable = playable; }
                    void repeats(int more) { this.more = more; }
                    void slows() { slow = true; }
                    void nap() {}
                    void sticks() { stuck = true; }
                    Game getState() {
                        while (stuck) {}
                        return this;
                    }
                    int turn = 1;
                    UUID active;
                    UUID next;
                    UUID first;
                    boolean extra;
                    UUID by;
                    UUID undone;

                    void plays(UUID by) { this.by = by; }
                    void undo(UUID player) { undone = player; }
                    UUID undone() { return undone; }
                    UUID gone;
                    void givesUp(UUID player) { gone = player; }
                    UUID gone() { return gone; }
                    void turns(int turn, UUID active, UUID next, boolean extra) {
                        if (turn == 1) first = next;
                        this.turn = turn;
                        this.active = active;
                        this.next = next;
                        this.extra = extra;
                    }
                    boolean isExtraTurn() { return extra; }
                    UUID getPlayerByOrderId() { return next; }
                    int getTurnNum() { return turn; }
                    UUID getActivePlayerId() { return active; }
                    Object getTurnStepType() { return null; }
                    Player getPlayer(UUID id) { return new Player(id, by == null ? id : by); }
                }"),
                ("mage/view/GameView", "package mage.view; import java.util.*; public class GameView {
                    public String what = \"the table\";
                    public int before;
                    public GameView(t.Game state, t.Game game, UUID player, UUID user) {
                        before = game.seen++;
                        if (game.slow) game.nap();
                        List<Object> all = new ArrayList<>();
                        for (int i = 0; i < game.size; i++) all.add(new Object());
                        game.kept = all;
                        // More than the 65,536 steps after which time and memory are looked at.
                        for (int i = 0; i < 70000; i++) {}
                        if (!player.equals(game.unseen)) return;
                        while (game.why.equals(\"too much\")) all.add(new Object());
                        while (game.why.equals(\"too long\")) {}
                        throw new IllegalStateException(\"nothing to be seen\");
                    }
                }"),
                ("mage/server/game/GameSessionPlayer", "package mage.server.game; import java.util.*; import mage.view.GameView; public class GameSessionPlayer {
                    public static GameView prepareGameView(t.Game game, UUID player, UUID user) {
                        GameView v = new GameView(game, game, player, user);
                        v.what = game.playable;
                        if (v.what.isEmpty()) throw new IllegalStateException(\"nobody knows\");
                        List<Object> all = new ArrayList<>();
                        while (v.what.equals(\"too much\")) all.add(new Object());
                        while (v.what.equals(\"too long\")) {}
                        return v;
                    }
                    public static void processControlledPlayers(t.Game game, t.Player player, GameView v) {}
                    public static void processWatchedHands(t.Game game, UUID user, GameView v) {}
                }"),
            ] {
                let path = dir.join(format!("{path}.java"));
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, java).unwrap();
            }
            let mut prog = Program::new(&[dir.clone()]);
            let mut native = |name: &str, f| Arc::get_mut(&mut prog).unwrap().natives.insert((crate::java::sym::intern("t.Game"), crate::java::sym::intern(name)), f);
            native("ask", |vm, _, _| vm.emit(crate::java::sym::intern("amount"), vec![V::Id(1), V::str("Which?"), V::Int(0), V::Int(9)]).map(|_| V::Null));
            native("inform", |vm, _, a| vm.emit(crate::java::sym::intern("informPlayer"), vec![V::Id(1), a[0].clone()]).map(|_| V::Null));
            native("update", |vm, _, a| vm.emit(crate::java::sym::intern("fireTableEvent"), vec![a[0].clone()]).map(|_| V::Null));
            native("nap", |_, _, _| {
                std::thread::sleep(Duration::from_millis(100));
                Ok(V::Null)
            });
            native("answer", |vm, this, _| loop {
                match vm.take_answer()? {
                    Answer::Int(n) => return Ok(V::Int(n)),
                    Answer::Act(who, _, _) => drop(vm.call_str(this, "undo", &[V::Id(who)])?),
                    Answer::Concede(who) => drop(vm.call_str(this, "givesUp", &[V::Id(who)])?),
                    _ => return Err(vm.fatal("not a number")),
                }
            });
            Little(dir, prog)
        }
        pub fn game(&self) -> Game {
            let mut vm = Vm::new(self.1.clone());
            let c = vm.prog.find_str("t.Game").unwrap();
            let game = vm.construct(c, &[]).unwrap_or_else(|e| panic!("{}", vm.describe(&e)));
            vm.roots.push(game.clone());
            Game { vm, game, players: vec![1, 2], names: vec!["ann".into(), "bob".into()], status: None, news: vec![] }
        }
    }
    impl Drop for Little {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    type Heard = Arc<Mutex<Vec<(String, String, serde_json::Value)>>>;
    fn hearing() -> (Send, Heard) {
        let heard = Heard::default();
        let to = heard.clone();
        (Arc::new(move |user, method, data| lock(&to).push((user.into(), method.into(), serde_json::from_str(data).unwrap()))), heard)
    }
    const TWO: fn() -> [Option<String>; 2] = || [Some("ann".into()), Some("bob".into())];

    #[test]
    fn a_view_that_cannot_be_made_is_missed_by_nobody_else() {
        let little = Little::new("views");
        let mut l = Live::new(little.game(), &TWO(), hearing().0);
        let (all, it) = (l.everyone(), l.game.game.clone());
        let whats = |l: &mut Live, asked: Option<u32>| l.views(&all, asked).iter().map(|v| serde_json::from_str::<serde_json::Value>(v).map_or(String::new(), |v| v["what"].as_str().unwrap().into())).collect::<Vec<_>>();
        let (ann, bob) = (Some(all[0].id), Some(all[1].id));
        let set = |l: &mut Live, what: &str, to: &[V]| l.game.call(&it, what, to).map(|_| ()).unwrap_or_else(|_| panic!());
        assert_eq!(whats(&mut l, ann), ["what can be played", "the table"]);
        // Together, with whoever is asked last, and nothing of that is left in the game.
        for (asked, before) in [(None, [0, 1]), (ann, [1, 0]), (bob, [0, 1])] {
            assert!(l.views(&all, asked).iter().map(|v| serde_json::from_str::<serde_json::Value>(v).unwrap()["before"].clone()).eq(before));
        }
        // Nobody can say what Ann could play, or it takes all the memory or the time there is.
        (l.game.vm.room, l.longest_look) = (50_000, Duration::from_millis(1500));
        for playable in ["", "too much", "too long"] {
            set(&mut l, "says", &[V::str(playable)]);
            assert_eq!(whats(&mut l, ann), ["the table", "the table"], "{playable}");
        }
        // The same goes for the view of one of them.
        set(&mut l, "says", &[V::str("a card")]);
        for (id, asked, seen) in [(1, None, ["", "the table"]), (1, ann, ["", "the table"]), (1, bob, ["", "a card"]), (2, None, ["the table", ""]), (2, ann, ["a card", ""])] {
            for why in ["", "too much", "too long"] {
                set(&mut l, "hides", &[V::Id(id), V::str(why)]);
                assert_eq!(whats(&mut l, asked), seen, "{id} {why}");
            }
        }
        // There is room for one of these views at a time.
        set(&mut l, "hides", &[V::Null, V::str("")]);
        set(&mut l, "takes", &[V::Int(30_000)]);
        for (asked, seen) in [(None, ["the table", "the table"]), (ann, ["a card", "the table"]), (bob, ["the table", "a card"])] {
            assert_eq!(whats(&mut l, asked), seen);
        }
        // What they have in common is only good as long as nothing happens.
        assert!(l.game.vm.moment.is_none());
    }

    /// Has what it is told of to look at.
    struct Notes(Arc<Mutex<Vec<(String, Move)>>>);
    impl Scribe for Notes {
        fn before(&self, user: &str, m: &Move, _: Option<&Lap>, _: u64) {
            lock(&self.0).push((user.into(), m.clone()));
        }
        fn after(&self, _: u32, _: bool, _: bool) {}
    }

    #[test]
    fn what_is_taken_back_for_somebody_is_so_as_well_when_that_is_made_again() {
        let little = Little::new("undoes");
        let begin = |mut l: Live| {
            let it = l.game.game.clone();
            // Bob plays Ann's turn, and so is asked what she is.
            l.game.call(&it, "plays", &[V::Id(2)]).unwrap_or_else(|_| panic!());
            l.start();
            assert_eq!((l.asked.as_ref().map(|a| a.0.as_str()), l.game.status.as_ref().map(|q| q.player)), (Some("bob"), Some(1)));
            l
        };
        let at_desk = || begin(Live::at_desk(little.game(), &TWO(), Arc::new(Mutex::new(Desk::new(false)))));
        let undone = |l: &mut Live| {
            let it = l.game.game.clone();
            let V::Id(id) = l.game.call(&it, "undone", &[]).unwrap_or_else(|_| panic!()) else { panic!("nothing is undone") };
            id
        };
        let mut l = at_desk();
        let notes: Arc<Mutex<Vec<(String, Move)>>> = Default::default();
        l.scribe = Some(Box::new(Notes(notes.clone())));
        l.run(Some(Do::Back), || {});
        assert_eq!(undone(&mut l), 1);
        let mut again = at_desk();
        let (user, m) = lock(&notes).remove(0);
        m.clone().make(&mut again, &user);
        assert_eq!((user.as_str(), undone(&mut again)), ("bob", 1));
        // By the old protocol it is about what they did themselves.
        let mut old = begin(Live::new(little.game(), &TWO(), hearing().0));
        m.make(&mut old, "bob");
        assert_eq!(undone(&mut old), 2);
    }

    #[test]
    fn a_host_gives_up_for_a_computer_also_when_that_is_made_again() {
        let little = Little::new("gives-up");
        let begin = || {
            let mut l = Live::at_desk(little.game(), &[Some("ann".into()), None], Arc::new(Mutex::new(Desk::new(false))));
            l.start();
            l
        };
        let gone = |l: &mut Live| {
            let it = l.game.game.clone();
            l.game.call(&it, "gone", &[]).unwrap_or_else(|_| panic!())
        };
        for (seat, player) in [(0, 1), (1, 2)] {
            let (mut l, notes): (_, Arc<Mutex<Vec<(String, Move)>>>) = (begin(), Default::default());
            l.scribe = Some(Box::new(Notes(notes.clone())));
            l.concede(seat, || {});
            let mut again = begin();
            let (user, m) = lock(&notes).remove(0);
            m.make(&mut again, &user);
            assert!([l, again].iter_mut().all(|l| matches!(gone(l), V::Id(p) if p == player)), "{user}");
        }
    }

    #[test]
    fn a_turn_counts_for_whoever_has_it_or_is_about_to() {
        let little = Little::new("turns");
        let mut g = little.game();
        let it = g.game.clone();
        let mut d = Desk::new(false);
        d.begin(&[1, 2, 3], &["ann".into(), "bob".into(), "eve".into()], 0);
        // Eve is asked something before her first turn, and Bob has an extra one after it.
        for (turn, active, next, extra, is) in [(1, 2, 2, false, (1, 1)), (2, 2, 3, false, (1, 2)), (2, 3, 3, false, (1, 2)), (3, 2, 3, true, (1, 1)), (4, 1, 1, false, (1, 3)), (5, 2, 2, false, (2, 1))] {
            g.call(&it, "turns", &[V::Int(turn), V::Id(active), V::Id(next), V::Bool(extra)]).unwrap_or_else(|_| panic!());
            d.tick(&mut g.vm, &it).unwrap_or_else(|_| panic!());
            assert_eq!(crate::desk::tests::round(&d), is);
        }
        // A move that breaks takes the turns in it back, even if a card has begun the game anew.
        let desk = Arc::new(Mutex::new(Desk::new(false)));
        let mut l = Live::at_desk(little.game(), &TWO(), desk.clone());
        l.start();
        let it = l.game.game.clone();
        for (turn, who, is) in [(1, 1, (1, 1)), (2, 2, (1, 2)), (3, 1, (2, 1)), (4, 2, (2, 2))] {
            l.game.call(&it, "turns", &[V::Int(turn), V::Id(who), V::Id(who), V::Bool(false)]).unwrap_or_else(|_| panic!());
            l.answer("ann", Answer::Int(5));
            assert_eq!(crate::desk::tests::round(&lock(&desk)), is);
        }
        l.answer("ann", Answer::Int(9));
        assert_eq!((l.failures, crate::desk::tests::round(&lock(&desk))), (1, (2, 2)));
    }

    #[test]
    fn every_event_has_its_turn_and_the_rounds_of_a_loop_are_not_shown() {
        let little = Little::new("events");
        let mut g = little.game();
        let it = g.game.clone();
        let kinds = g.vm.prog.find_str("t.Kind").unwrap();
        let desk = Mutex::new(Desk::new(false));
        lock(&desk).begin(&[1, 2], &["ann".into(), "bob".into()], 0);
        let mut turn = 0;
        // Whether that went well, and the round and place by then, in a turn that is new each time.
        let mut hears = |event: u16| {
            turn += 1;
            let who = V::Id(2 - turn as u32 % 2);
            g.call(&it, "turns", &[V::Int(turn), who.clone(), who, V::Bool(false)]).unwrap_or_else(|_| panic!());
            let r = show(&mut g.vm, &it, &desk, &[], crate::java::sym::intern("fireTableEvent"), &[V::Enum(kinds, event), V::str("a line")]);
            (r.is_ok(), crate::desk::tests::round(&lock(&desk)))
        };
        assert_eq!([0, 1].map(&mut hears), [(true, (1, 1)), (true, (1, 2))]);
        // This game cannot be shown to anybody, which nobody tries during a loop.
        let bob = crate::desk::tests::join(&mut lock(&desk), 1);
        lock(&desk).round("ann");
        assert_eq!([0, 1].map(&mut hears), [(true, (2, 1)), (true, (2, 2))]);
        lock(&desk).at_lap(None);
        assert_eq!([0, 1].map(&mut hears), [(true, (3, 1)), (false, (3, 2))]);
        // The lines are from every other turn. He gets them all, now that there is an update.
        let turns: Vec<_> = lock(&bob).iter().flat_map(|u| &u.events).map(|e| e.turn).collect();
        assert_eq!(turns, [1, 3, 5]);
    }

    #[test]
    fn no_word_waits_for_a_computer() {
        let little = Little::new("computer");
        for (ann, waits) in [(Some("ann".to_string()), 1), (None, 0)] {
            let desk = Arc::new(Mutex::new(Desk::new(false)));
            let mut l = Live::at_desk(little.game(), &[ann, Some("bob".into())], desk.clone());
            // As it begins, she is told something that nobody else is.
            l.start();
            assert_eq!(lock(&desk).owes(), waits);
        }
    }

    #[test]
    fn what_it_takes_to_show_a_move_is_not_the_moves_own_time() {
        let little = Little::new("shows");
        let (send, heard) = hearing();
        let mut l = Live::new(little.game(), &TWO(), send);
        l.start();
        // Ann's views never end, and all of Bob's together take longer than a move may.
        (l.longest, l.longest_look) = (Duration::from_millis(250), Duration::from_millis(2400));
        let it = l.game.game.clone();
        let set = |l: &mut Live, what: &str, to: &[V]| l.game.call(&it, what, to).map(|_| ()).unwrap_or_else(|_| panic!());
        set(&mut l, "hides", &[V::Id(1), V::str("too long")]);
        set(&mut l, "slows", &[]);
        set(&mut l, "repeats", &[V::Int(2)]);
        let answer = |l: &mut Live| {
            lock(&heard).clear();
            l.answer("ann", Answer::Int(5));
            let all = std::mem::take(&mut *lock(&heard));
            all.into_iter().map(|x| (x.0, x.1, x.2["what"].as_str().or(x.2["gameView"]["what"].as_str()).or(x.2.as_str()).unwrap_or("").to_string())).collect::<Vec<_>>()
        };
        // An update is nothing but the view, so she gets none. Bob gets them all, and waits for her once.
        for _ in 0..2 {
            let all = answer(&mut l);
            let all: Vec<_> = all.iter().map(|x| (x.0.as_str(), x.1.as_str(), x.2.as_str())).collect();
            assert!(all.len() == 6 && all[..3].iter().all(|x| *x == ("bob", "GAME_UPDATE", "the table")), "{all:?}");
            assert_eq!(all[3..], [("ann", "GAME_INFORM_PERSONAL", ""), ("ann", "GAME_GET_AMOUNT", ""), ("bob", "GAME_UPDATE_AND_INFORM", "the table")]);
        }
        // A move that shows the table over and over comes to an end for all that.
        l.longest_look = Duration::from_millis(1000);
        set(&mut l, "hides", &[V::Null, V::str("")]);
        set(&mut l, "repeats", &[V::Int(-1)]);
        let all = answer(&mut l);
        assert!(all.iter().any(|x| x.0 == "ann" && x.1 == "GAME_ERROR" && x.2.contains("out of time")), "{all:?}");
        // She can be shown it again, so she is.
        assert_eq!(all[0].0, "ann");
        // The same at a desk, which hangs here before it has anything to show.
        let mut l = Live::at_desk(little.game(), &TWO(), Arc::new(Mutex::new(Desk::new(false))));
        l.start();
        (l.longest, l.longest_look) = (Duration::from_millis(400), Duration::from_millis(300));
        set(&mut l, "sticks", &[]);
        for (more, failures) in [(0, 0), (-1, 1)] {
            set(&mut l, "repeats", &[V::Int(more)]);
            l.answer("ann", Answer::Int(5));
            assert_eq!(l.failures, failures);
        }
    }

    #[test]
    fn a_start_that_is_known_to_have_ended_takes_as_long_as_it_takes() {
        let little = Little::new("starts");
        for pace in [None, Some(Pace::InTime)] {
            let mut l = Live::new(little.game(), &TWO(), hearing().0);
            rush(&mut l);
            l.recalls(Recall { pace, told: ALL });
            assert_eq!(l.game.vm.sure, pace.is_some());
            l.start();
            assert_eq!(l.is_over(), pace.is_none());
        }
    }

    /// Has the past made again up to two moves that broke, and two that did not. The last of each, and maybe
    /// the start, may not have come to its end back then, or if so Ann had not been told what came of it for
    /// them alone. Eve watches and has left by the end.
    fn made_again(l: &mut Live, start: bool, ended: bool) {
        let recall = |told| if told || ended { Recall { pace: Some(Pace::InTime), told: if told { ALL } else { ALL & !1 } } } else { Recall::default() };
        l.quiet();
        l.recalls(recall(start));
        l.at(Some(1));
        l.start();
        l.watch("eve");
        for (told, n) in [(true, 5), (false, 6)] {
            l.recalls(recall(told));
            l.answer("ann", Answer::Int(0));
            l.answer("ann", Answer::Int(n));
        }
        l.leave("eve");
    }

    #[test]
    fn what_came_of_a_move_is_told_after_the_past_is_made_again_unless_it_was() {
        let little = Little::new("again");
        let broke = format!("{FAILED}: IllegalStateException: it broke");
        for start in [true, false] {
            let (send, heard) = hearing();
            let mut l = Live::new(little.game(), &TWO(), send);
            // By this protocol they are told at once, so whatever has ended was told.
            made_again(&mut l, start, false);
            // All that is ever sent meanwhile is the log.
            assert!(std::mem::take(&mut *lock(&heard)).iter().all(|x| x.1 == "CHATMESSAGE"));
            let mut news = vec![("ann", "GAME_INFORM_PERSONAL", "it begins"), ("ann", "GAME_ERROR", &broke), ("bob", "GAME_ERROR", &broke), ("ann", "GAME_INFORM_PERSONAL", "number 6")];
            news.drain(..start as usize);
            // They hear of it once.
            for news in [news, vec![]] {
                l.loud();
                assert!(lock(&l.room).replay.time() > 1);
                let all = std::mem::take(&mut *lock(&heard));
                let all: Vec<_> = all.iter().map(|x| (x.0.as_str(), x.1.as_str(), x.2.as_str().or(x.2["message"].as_str()).unwrap())).collect();
                assert_eq!(all, [&news[..], &[("ann", "GAME_GET_AMOUNT", "Which?"), ("bob", "GAME_UPDATE_AND_INFORM", "Waiting for somebody")]].concat());
            }
        }
    }

    #[test]
    fn whoever_comes_to_a_game_that_was_made_again_hears_what_they_may_not_have_been_told() {
        let little = Little::new("desk");
        let broke = format!("{FAILED}: IllegalStateException: it broke");
        for (start, ended) in [(true, true), (true, false), (false, true), (false, false)] {
            let desk = Arc::new(Mutex::new(Desk::new(false)));
            let mut l = Live::at_desk(little.game(), &TWO(), desk.clone());
            made_again(&mut l, start, ended);
            l.recalls(Recall::default());
            l.loud();
            assert!(lock(&desk).replay.time() > 1);
            // There is nothing in this game that could be shown, but what was said is.
            let heard = [0, 1].map(|eye| crate::desk::tests::join(&mut lock(&desk), eye));
            l.show();
            let said = heard.map(|h| lock(&h).iter().flat_map(|u| &u.events).map(crate::client::said).collect::<Vec<_>>());
            // The log has every error, and what was for Ann alone comes after it.
            let all = [&broke, &broke, "it begins", "number 6"];
            assert_eq!(said, [all.into_iter().filter(|x| !start || *x != "it begins").collect(), all[..2].to_vec()]);
        }
    }

    #[test]
    fn whoever_comes_while_there_is_more_to_do_sees_the_table_and_no_question() {
        let little = Little::new("more");
        for more in [false, true] {
            let desk = Arc::new(Mutex::new(Desk::new(false)));
            let mut l = Live::at_desk(little.game(), &TWO(), desk.clone());
            l.start();
            // Nothing in this game can be shown, so Ann is asked by hand.
            let ann = crate::desk::tests::join(&mut lock(&desk), 0);
            crate::desk::tests::ask(&mut lock(&desk), 0, l.number());
            assert!(lock(&ann)[0].ask.is_set());
            l.more = more;
            let bob = crate::desk::tests::join(&mut lock(&desk), 1);
            l.joined();
            // Whoever is shown the game hears what was said, if nothing else.
            assert!(!lock(&bob).is_empty());
            assert_eq!(lock(&desk).asked(0).is_none(), more, "her question stands only if it is for her to answer");
            l.carry_on();
            assert!(!l.has_more());
        }
    }

    #[test]
    fn a_question_that_was_answered_is_closed_while_there_is_more_to_do() {
        let little = Little::new("answered");
        for long in [false, true] {
            let desk = Arc::new(Mutex::new(Desk::new(false)));
            let mut l = Live::at_desk(little.game(), &TWO(), desk.clone());
            l.start();
            let ann = crate::desk::tests::join(&mut lock(&desk), 0);
            crate::desk::tests::ask(&mut lock(&desk), 0, l.number());
            lock(&ann).clear();
            (l.more, l.began) = (true, Some(Instant::now() - if long { 2 * SLICE } else { Duration::ZERO }));
            l.carry_on();
            let closed: Vec<_> = lock(&ann).iter().map(|u| u.no_ask).collect();
            assert_eq!((l.has_more(), closed.contains(&true), lock(&desk).asked(0).is_none()), (long, long, long));
            // The same goes for whoever comes from here on, and it is said once.
            let again = crate::desk::tests::join(&mut lock(&desk), 0);
            assert_eq!(lock(&again)[0].ask.is_set(), !long);
            lock(&ann).clear();
            l.carry_on();
            assert!(l.has_more() == long && lock(&ann).iter().all(|u| !u.no_ask));
        }
    }

    #[test]
    fn a_game_knows_that_something_went_wrong_in_it() {
        let little = Little::new("wrong");
        // By either protocol, also if that is old news, and if the game is begun anew.
        for (at_desk, quiet) in [(false, false), (false, true), (true, false), (true, true)] {
            let desk = Arc::new(Mutex::new(Desk::new(false)));
            let mut l = if at_desk { Live::at_desk(little.game(), &TWO(), desk.clone()) } else { Live::new(little.game(), &TWO(), hearing().0) };
            if quiet {
                l.quiet();
            }
            l.recalls(Recall { pace: Some(Pace::InTime), told: ALL });
            l.start();
            for (n, wrong) in [(5, false), (0, true), (6, true)] {
                l.answer("ann", Answer::Int(n));
                assert_eq!(l.went_wrong(), wrong, "{at_desk} {quiet} {n}");
            }
            lock(&desk).begin(&[1, 2], &["ann".into(), "bob".into()], 0);
            assert!(l.went_wrong());
        }
    }

    #[test]
    fn what_is_said_is_told_even_if_no_view_can_be_made() {
        // Nothing of XMage is there, so neither a view nor the turn is to be had.
        let dir = std::env::temp_dir().join(format!("java-heard-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("t")).unwrap();
        std::fs::write(dir.join("t/Kind.java"), "package t; public enum Kind { INFO, UPDATE }").unwrap();
        let mut vm = Vm::new(crate::vm::program::Program::new(&[dir.clone()]));
        let kinds = vm.prog.find_str("t.Kind").unwrap();
        let viewers = [("ann", Some(1)), ("bob", Some(2)), ("eve", None)].map(|(u, player)| Viewer { user: u.into(), id: 10, player });
        let room = Mutex::new(Room { name: "a game".into(), viewers: viewers.into(), ..Default::default() });
        let (send, heard) = hearing();
        let mut hears = |kind: &str, a: &[V]| {
            hear(&mut vm, &V::Null, &room, &send, crate::java::sym::intern(kind), a);
            std::mem::take(&mut *lock(&heard))
        };

        let all = hears("informPlayer", &[V::Id(2), V::str("a card")]);
        assert!(all.len() == 1 && (all[0].0.as_str(), all[0].1.as_str()) == ("bob", "GAME_INFORM_PERSONAL"), "{all:?}");
        assert!(all[0].2["message"] == "a card" && all[0].2["gameView"].is_null(), "{all:?}");
        let all = hears("fireTableEvent", &[V::Enum(kinds, 0), V::str("a line")]);
        assert!(all.iter().map(|x| x.0.as_str()).eq(["ann", "bob", "eve"]), "{all:?}");
        assert!(all.iter().all(|x| x.1 == "CHATMESSAGE" && x.2["message"] == "a line" && x.2.get("turnInfo").is_none()), "{all:?}");
        // This would be nothing but the view.
        let all = hears("fireTableEvent", &[V::Enum(kinds, 1)]);
        assert!(all.is_empty(), "{all:?}");
        // By the engine's own protocol it goes to the desk, for whoever comes there.
        let desk = Mutex::new(Desk::new(false));
        lock(&desk).begin(&[1, 2], &["ann".into(), "bob".into()], 0);
        assert!(show(&mut vm, &V::Null, &desk, &[], crate::java::sym::intern("fireTableEvent"), &[V::Enum(kinds, 0), V::str("a line")]).is_ok());
        let heard = crate::desk::tests::join(&mut lock(&desk), 0);
        lock(&desk).gone("broken");
        assert_eq!(lock(&heard)[0].events[0].words[0].text, "a line");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn messages_are_json() {
        let m = message("{\"turn\":1}", Some("Pay {1}?"), ",\"flag\":true,\"options\":{}");
        let v: serde_json::Value = serde_json::from_str(&m).unwrap();
        assert_eq!((v["gameView"]["turn"].as_i64(), v["flag"].as_bool(), v["max"].as_i64()), (Some(1), Some(true), Some(0)));
        let none: serde_json::Value = serde_json::from_str(&message("", Some("Pay {1}?"), "")).unwrap();
        assert!(none["gameView"].is_null() && none["message"] == "Pay {1}?");
        let picker = ["{}", "{\"choices\":{}}"].map(|of| ["", "{\"turn\":1}"].map(|view| serde_json::from_str::<serde_json::Value>(&with_view(of.into(), view)).unwrap()));
        let all = ["{\"gameView\":null}", "{\"gameView\":{\"turn\":1}}", "{\"choices\":{},\"gameView\":null}", "{\"choices\":{},\"gameView\":{\"turn\":1}}"];
        assert_eq!(picker.concat(), all.map(|x| serde_json::from_str::<serde_json::Value>(x).unwrap()));
        let c: serde_json::Value = serde_json::from_str(&chat("", "a \"b\"", "BLACK", "GAME", Some("T1.M1"), Some(1_766_620_800))).unwrap();
        assert_eq!((c["message"].as_str(), c["turnInfo"].as_str()), (Some("a \"b\""), Some("T1.M1")));
        assert_eq!(c["time"], "Dec 25, 2025 12:00:00 AM");
        assert_eq!([0, 951_782_400, 951_868_800, 4_102_444_799].map(day), [(1970, 1, 1), (2000, 2, 29), (2000, 3, 1), (2099, 12, 31)]);
    }
}
