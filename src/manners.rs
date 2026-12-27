//! What a connection may do and what it may not, by the new protocol: tried over the wire with the
//! server's key, with a seat's, with none, and by somebody who only sends noise.
use crate::caller::{table, Caller, Crowd, View};
use crate::crash::{address, Server};
use crate::desk::framed;
use crate::door::{self, MAGIC};
use crate::game::Seat;
use crate::proto::{self, ask::Kind, choice::Act, packet, reply, request::What, Always, Ask, Code, Pick, Step, Until, Zone};
use crate::vm::value::Heap;
use crate::wire::dial;
use buffa::Message;
use std::io::{Read, Write};
use std::time::{Duration, Instant};

type Res<T> = Result<T, String>;

/// Asks for something, and gives the code it is refused with.
fn code(c: &mut Caller, what: impl Into<What>) -> Res<Code> {
    let id = c.tell(what)?;
    let until = Instant::now() + Duration::from_secs(20);
    while let Some(p) = c.packet(until)? {
        match p {
            packet::What::Reply(r) if r.id == id => return Ok(r.error.code.as_known().unwrap_or_default()),
            packet::What::Reply(_) => {}
            packet::What::Update(u) => c.updates.push_back(*u),
        }
    }
    Err("no reply".into())
}
const FINE: Code = Code::CODE_UNSPECIFIED;

/// Sends this to somebody new. Gives how long it takes them to hang up, if they do, and what they
/// answer before that.
fn noise(at: &str, bytes: &[u8]) -> (Option<Duration>, Vec<proto::Reply>) {
    let Ok(mut s) = dial(at) else { return (None, vec![]) };
    let start = Instant::now();
    let _ = s.write_all(bytes);
    let _ = s.set_read_timeout(Some(Duration::from_secs(13)));
    let mut all = vec![];
    let mut b = [0; 4096];
    let closed = loop {
        match s.read(&mut b) {
            Ok(0) => break true,
            Ok(n) => all.extend(&b[..n]),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => break false,
            Err(_) => break true,
        }
    };
    let (mut said, mut rest) = (vec![], &all[..]);
    while let Ok(Some(b)) = door::read(&mut rest, all.len()) {
        if let Ok(proto::Packet { what: Some(packet::What::Reply(r)), .. }) = proto::Packet::decode_from_slice(&b) {
            said.push(*r);
        }
    }
    (closed.then(|| start.elapsed()), said)
}

fn request(what: impl Into<What>) -> Vec<u8> {
    proto::Request { id: 1, what: Some(what.into()), ..Default::default() }.encode_to_vec()
}

/// Tries it all against an engine started for it, and once more through a router.
pub fn run(seats: &[Seat], seed: u64) -> Vec<String> {
    let mut faults = vec![];
    let key = format!("{:x}{:x}", crate::ids::random(), crate::ids::random());
    // This one has no key, so it would not let in players beside its hosts.
    let bare = address().and_then(|a| Server::start(&a, &["serve", "--threads", "2"].map(String::from), None));
    // For the other servers started here.
    std::env::set_var("ENGINE_PLAYERS", "1");
    let start = || -> Res<(Server, Server)> {
        let mut engine = Server::start(&address()?, &["serve", "--name", "east", "--threads", "3"].map(String::from), Some(&key))?;
        engine.dial()?;
        let mut router = Server::start(&address()?, &["route".to_string(), engine.at.clone()], Some(&key))?;
        router.dial()?;
        Ok((engine, router))
    };
    let (engine, router) = match start() {
        Ok(s) => s,
        Err(e) => return vec![e],
    };
    let what = "a router with a key asks for it, also in front of an engine that has none";
    match bare.and_then(|e| keyless(e, &key)) {
        Ok(true) => println!("ok    {what}"),
        r => {
            println!("FAIL  {what}: {r:?}");
            faults.push(what.into());
        }
    }
    for (who, at) in [("the engine", &engine.at), ("the router", &router.at)] {
        println!("== {who}");
        let mut check = |ok: bool, what: &str| {
            println!("{}  {what}", if ok { "ok  " } else { "FAIL" });
            if !ok {
                faults.push(format!("{who}: {what}"));
            }
        };
        if let Err(e) = tour(at, &key, seats, seed, &mut check) {
            check(false, &format!("it stopped: {e}"));
        }
    }
    faults
}

/// Whether a router lets in those with its key and nobody else, if its engine would let in anybody.
fn keyless(mut engine: Server, key: &str) -> Res<bool> {
    engine.dial()?;
    let mut router = Server::start(&address()?, &["route".to_string(), engine.at.clone()], Some(key))?;
    router.dial()?;
    let gets_in = |key: &str| Caller::with(&router.at, key).is_ok_and(|c| c.welcome.host);
    Ok(gets_in(key) && !gets_in("") && !gets_in("nonsense") && Caller::with(&engine.at, "").is_ok())
}

fn tour(at: &str, key: &str, seats: &[Seat], seed: u64, check: &mut dyn FnMut(bool, &str)) -> Res<()> {
    // Those who do not get in.
    let first = |key: &str| proto::Hello { version: 1, key: key.into(), ..Default::default() };
    let hello = |key: &str| request(first(key));
    let new = |b: &[u8]| [&MAGIC[..], b].concat();
    let nameless = |what: What| framed(&proto::Request { what: Some(what), ..Default::default() }.encode_to_vec());
    let tries: Vec<(&str, Vec<u8>)> = vec![
        ("a wrong key", new(&framed(&hello("nonsense")))),
        ("a key that is nearly right", new(&framed(&hello(&key[..key.len() - 1])))),
        ("no hello", new(&framed(&request(proto::GetStatus::default())))),
        ("no version", new(&framed(&request(proto::Hello { key: key.into(), ..Default::default() })))),
        ("noise", new(&framed(&[0xFF; 90]))),
        ("a message that is said to be 4 GB long", new(&[0xFF; 4])),
        ("a very long hello", new(&framed(&request(proto::Hello { client: "x".repeat(5000), ..first(key) })))),
        ("a hello without an id", new(&nameless(first(key).into()))),
        ("something that only begins like this protocol", b"CVK1 and more".to_vec()),
        ("half a hello", new(&framed(&hello(key))[..9])),
    ];
    let shut: Vec<_> = std::thread::scope(|s| {
        let all: Vec<_> = tries.iter().map(|t| (t.0, s.spawn(|| noise(at, &t.1)))).collect();
        all.into_iter().map(|(n, t)| (n, t.join().unwrap())).collect()
    });
    for (what, (closed, said)) in shut {
        check(closed.is_some() && said.iter().all(|r| r.error.is_set()), &format!("{what} is shown the door"));
        if what.contains("4 GB") {
            // Nobody waits for the rest of it, which is given up after ten seconds.
            check(closed.is_some_and(|t| t < Duration::from_secs(5)), "and that at once");
        }
    }
    let (closed, said) = noise(at, &[new(&framed(&hello(key))), nameless(proto::GetStatus::default().into()).to_vec()].concat());
    let codes: Vec<_> = said.iter().map(|r| r.error.code.as_known().unwrap_or_default()).collect();
    check(closed.is_some() && codes == [FINE, Code::CODE_BAD_REQUEST], "nobody asks for anything without an id");

    // A host.
    let mut host = Caller::with(at, key)?;
    check(host.welcome.host && host.welcome.version == 1, "whoever has the key is a host");
    check(host.welcome.cards.len() == 40, &format!("they are told which cards there are: {}", host.welcome.cards));
    let mut deck = crate::caller::deck(&seats[0].deck);
    let good = code(&mut host, proto::Check { deck: deck.clone().into(), deck_type: "Variant Magic - Freeform Unlimited Commander".into(), ..Default::default() })?;
    deck.cards.push(proto::Line { count: 1, name: "Black Lotus Petal of Doom".into(), ..Default::default() });
    let bad = match host.ask(proto::Check { deck: deck.clone().into(), ..Default::default() })? {
        Some(reply::What::Checked(c)) => c.unknown.iter().map(|l| l.name.clone()).collect(),
        _ => vec![],
    };
    check(good == FINE && bad == ["Black Lotus Petal of Doom"], "a deck can be checked, and what is not a card is named");
    let fine = table(seats, "manners", false);
    let with = |f: &dyn Fn(&mut proto::Start)| {
        let mut x = fine.clone();
        f(&mut x);
        x
    };
    let wrong = [
        ("a card there is not", with(&|x| x.seats[1].deck = deck.clone().into()), Code::CODE_BAD_DECK),
        ("one player", with(&|x| x.seats.truncate(1)), Code::CODE_BAD_REQUEST),
        ("nobody", with(&|x| x.seats.clear()), Code::CODE_BAD_REQUEST),
        ("forty players", with(&|x| x.seats = (0..40).map(|i| proto::Seat { name: format!("n{i}"), ..x.seats[0].clone() }).collect()), Code::CODE_BAD_REQUEST),
        ("two of one name", with(&|x| x.seats[1].name = x.seats[0].name.clone()), Code::CODE_BAD_REQUEST),
        ("a name with markup in it", with(&|x| x.seats[1].name = "<b>x</b>".into()), Code::CODE_BAD_REQUEST),
        ("a kind of game there is not", with(&|x| x.game_type = "Chess".into()), Code::CODE_BAD_REQUEST),
        ("a kind of deck there is not", with(&|x| x.deck_type = "Tarot".into()), Code::CODE_BAD_REQUEST),
        ("nobody but the computer", with(&|x| x.seats.iter_mut().for_each(|s| s.computer = 1)), Code::CODE_BAD_REQUEST),
        ("four billion Forests", with(&|x| x.seats[0].deck.get_or_insert_default().cards.push(proto::Line { count: u32::MAX, name: "Forest".into(), ..Default::default() })), Code::CODE_BAD_REQUEST),
    ];
    for (what, x, want) in wrong {
        let got = code(&mut host, x)?;
        check(got == want, &format!("no game with {what}: {got:?}"));
    }
    // A host that never heard the answer asks again, perhaps on another connection.
    let named = with(&|x| x.token = format!("manners {seed}"));
    let Some(reply::What::Started(game)) = host.ask(named.clone())? else { return Err("no game".into()) };
    let id = game.game.clone();
    let again = match Caller::with(at, key)?.ask(named)? {
        Some(reply::What::Started(g)) => *g,
        _ => return Err("no game the second time".into()),
    };
    check(again == *game, "whoever asks for the same game again is given the one that has begun");
    let long = code(&mut host, with(&|x| x.token = "x".repeat(101)))?;
    check(long == Code::CODE_BAD_REQUEST, "a request is not called something very long");
    check(game.keys.len() == seats.len() && game.keys.iter().chain([&game.watch_key]).all(|k| k.len() == 32), "a game is started, with a key for every seat");

    // A player, who has nothing but the key of a seat.
    let mut player = Caller::with(at, "")?;
    check(!player.welcome.host, "whoever has no key is no host");
    let not = Code::CODE_NOT_ALLOWED;
    let all = [
        code(&mut player, proto::GetStatus::default())?,
        code(&mut player, proto::Check::default())?,
        code(&mut player, fine.clone())?,
        code(&mut player, proto::Stop { game: id.clone(), ..Default::default() })?,
        code(&mut player, proto::Follow { r#as: 1, game: id.clone(), seat: Some(1), ..Default::default() })?,
        code(&mut player, proto::Follow { r#as: 1, game: id.clone(), ..Default::default() })?,
        code(&mut player, proto::Follow { r#as: 1, game: id.clone(), key: "0".repeat(32), ..Default::default() })?,
    ];
    check(all.iter().all(|c| *c == not), &format!("they cannot start, stop, or look into a game without its key: {all:?}"));
    check(code(&mut player, proto::Follow { r#as: 1, game: "nonsense".into(), ..Default::default() })? == Code::CODE_NO_GAME, "a game there is not");
    check(code(&mut player, proto::Follow { game: id.clone(), key: game.keys[0].clone(), ..Default::default() })? == Code::CODE_BAD_REQUEST, "a game needs a number that is not 0");
    let follow = |n: u32, key: &str| proto::Follow { r#as: n, game: id.clone(), key: key.into(), ..Default::default() };
    for (i, k) in game.keys.iter().enumerate() {
        check(code(&mut player, follow(i as u32 + 1, k))? == FINE, &format!("they can follow it from seat {} with its key", i + 1));
    }
    check(code(&mut player, follow(90, &game.watch_key))? == FINE, "and watch it");
    check(code(&mut player, follow(90, "nonsense"))? == not, "and goes on watching it when another is not theirs to follow by that number");
    check(code(&mut player, proto::Answer { game: 90, q: 1, ..Default::default() })? == not && code(&mut player, proto::Concede { game: 90, ..Default::default() })? == not, "whoever watches cannot answer or give up");
    check(code(&mut player, proto::Answer { game: 77, q: 1, ..Default::default() })? == Code::CODE_NO_GAME, "nobody answers in a game they do not follow");
    let mut wish = |game: u32| -> Res<[Code; 2]> { Ok([code(&mut player, proto::Settings { game, ask_all: true, ..Default::default() })?, code(&mut player, proto::Attend { game, ..Default::default() })?]) };
    check((wish(90)?, wish(77)?) == ([not; 2], [Code::CODE_NO_GAME; 2]), "or says there how much they want to be asked");
    // Everybody is asked everything here, to see who is asked after whom.
    let all = (1..=seats.len() as u32).map(&mut wish).collect::<Res<Vec<_>>>()?;
    check(all.iter().all(|c| *c == [FINE; 2]), "but they do from a seat");

    // What they see.
    let mut views = Views::new();
    let asked = hear(&mut views, &mut player, 1500)?;
    let [(seat, ask)] = &asked[..] else { return Err(format!("{} are asked something", asked.len())) };
    let (seat, ask) = (*seat, ask.clone());
    let sat: Vec<&str> = views[&seat].state.players.iter().filter_map(|p| p.name.as_deref()).collect();
    let want: Vec<&str> = fine.seats.iter().map(|s| s.name.as_str()).collect();
    check(sat == want, &format!("everybody sits where they were listed: {sat:?}"));
    // Answers that are not.
    let other = (1..=seats.len() as u32).find(|n| *n != seat).unwrap();
    let pick = |n: u32| vec![Pick { choice: n, ..Default::default() }];
    check(code(&mut player, proto::Answer { game: other, q: ask.q, picks: pick(1), ..Default::default() })? == Code::CODE_TOO_LATE, "nobody answers for another seat");
    check(code(&mut player, proto::Answer { game: seat, q: ask.q + 1, picks: pick(1), ..Default::default() })? == Code::CODE_TOO_LATE, "or a question that was not asked");
    let stream = views[&seat].stream;
    check(code(&mut player, proto::Answer { game: seat, q: ask.q, picks: pick(1), stream: stream ^ 2, ..Default::default() })? == Code::CODE_TOO_LATE, "or one that was read before the ids were others");
    let odd = [vec![], pick(0), pick(99), pick(u32::MAX), [pick(1), pick(1)].concat(), vec![Pick { number: 7, text: "yes".into(), ..Default::default() }]];
    let codes = odd.into_iter().filter(|p| !p.is_empty() || !ask.may_pass).map(|p| code(&mut player, proto::Answer { game: seat, q: ask.q, picks: p, ..Default::default() })).collect::<Res<Vec<_>>>()?;
    check(codes.iter().all(|c| *c == Code::CODE_BAD_ANSWER), &format!("or with what was not offered: {codes:?}"));
    let still = hear(&mut views, &mut player, 300)?;
    check(still.iter().any(|x| x.0 == seat && x.1 == ask), "after all that the question is open as it was");
    check(code(&mut player, proto::Answer { game: seat, q: ask.q, picks: pick(1), stream, ..Default::default() })? == FINE, "and can be answered");
    check(code(&mut player, proto::Answer { game: seat, q: ask.q, picks: pick(1), ..Default::default() })? == Code::CODE_TOO_LATE, "once");

    // The first question comes before anybody has drawn.
    let hands = |v: &View| -> Vec<(u32, usize)> {
        let seen = |p: u32| v.state.objects.iter().filter(|o| o.zone.unwrap_or_default() == Zone::ZONE_HAND && o.owner == Some(p) && o.card.unwrap_or(0) != 0).count();
        v.state.players.iter().map(|p| (p.id, seen(p.id))).filter(|x| x.1 > 0).collect()
    };
    let until = Instant::now() + Duration::from_secs(20);
    while (1..=seats.len() as u32).any(|n| hands(&views[&n]).is_empty()) && Instant::now() < until {
        for (n, a) in hear(&mut views, &mut player, 200)? {
            let picks = if a.may_pass { vec![] } else { pick(1) };
            code(&mut player, proto::Answer { game: n, q: a.q, picks, ..Default::default() })?;
        }
    }
    let own: Vec<_> = (1..=seats.len() as u32).map(|n| hands(&views[&n])).collect();
    let whose: std::collections::BTreeSet<u32> = own.iter().flatten().map(|x| x.0).collect();
    check(own.iter().all(|h| h.len() == 1) && whose.len() == seats.len() && hands(&views[&90]).is_empty(), &format!("every seat sees its own hand and no other, and whoever watches sees none: {own:?}"));

    // Whose turn it is, once round the table, and who is asked after whom while all of them pass.
    let mut turns: Vec<(u32, u32)> = vec![];
    let mut passed: Vec<(u32, u32)> = vec![];
    let until = Instant::now() + Duration::from_secs(20);
    while turns.len() <= seats.len() && Instant::now() < until {
        for (n, a) in hear(&mut views, &mut player, 50)? {
            if a.may_pass {
                passed.push((views[&90].state.turn.number, n));
            }
            let picks = if a.may_pass { vec![] } else { pick(1) };
            code(&mut player, proto::Answer { game: n, q: a.q, picks, ..Default::default() })?;
        }
        let t = &views[&90].state.turn;
        if t.active != 0 && turns.last().is_none_or(|l| l.0 != t.number) {
            turns.push((t.number, t.active));
        }
    }
    let ids: Vec<u32> = views[&90].state.players.iter().map(|p| p.id).collect();
    let place = |id: u32| ids.iter().position(|i| *i == id).unwrap_or(usize::MAX);
    let next = |w: &[(u32, u32)]| w[1].0 == w[0].0 + 1 && place(w[1].1) == (place(w[0].1) + 1) % ids.len();
    check(turns.len() > seats.len() && turns.windows(2).all(next), &format!("turns pass to whoever sits next: {turns:?} of {ids:?}"));
    let same: Vec<_> = passed.windows(2).filter(|w| w[0].0 == w[1].0 && w[0].1 != w[1].1).map(|w| (w[0].1, w[1].1)).collect();
    check(same.len() > seats.len() && same.iter().all(|w| w.1 == w.0 % seats.len() as u32 + 1), &format!("and so does priority: {passed:?}"));

    // Too much of something.
    let codes = (0..40).map(|i| code(&mut player, follow(100 + i, &game.watch_key))).collect::<Res<Vec<_>>>()?;
    let fine_ones = codes.iter().filter(|c| **c == FINE).count();
    check(fine_ones == 32 - seats.len() - 1 && codes[39] == Code::CODE_FULL, &format!("a player follows 32 games at most: {fine_ones} more"));
    let mut b = Caller::with(at, "")?;
    let _ = b.tell(proto::Hello { client: "x".repeat(300_000), ..Default::default() });
    check(b.packet(Instant::now() + Duration::from_secs(5)).is_err(), "a player who sends 300 KB is cut off");
    let big = code(&mut host, proto::Check { deck_type: "x".repeat(300_000), ..Default::default() })?;
    check(big == Code::CODE_BAD_REQUEST, "a host is not");
    noise_from(at, key, &fine, &follow(1, &game.keys[0]), seed);
    check(code(&mut host, proto::GetStatus::default())? == FINE, "it is still there after a thousand messages of noise");

    // Giving up.
    for n in 1..seats.len() as u32 {
        code(&mut player, proto::Concede { game: n, ..Default::default() })?;
    }
    // The noise may have started games, and the server is busy with them.
    let began = Instant::now();
    while views.values().any(|v| v.over.is_none()) && began.elapsed() < Duration::from_secs(20) {
        hear(&mut views, &mut player, 100)?;
    }
    let last = seats.len() as u32;
    let over = |v: &View| v.over.as_ref().map(|o| o.winners.iter().map(|w| v.name(*w)).collect::<Vec<_>>());
    let (told, want) = (views.iter().map(|v| over(v.1)).collect::<Vec<_>>(), vec![format!("{} {last}", seats[last as usize - 1].name)]);
    check(told.iter().all(|t| t.as_ref() == Some(&want)), &format!("when all but one give up, everyone is told who won: {:?}", told.first()));
    let still = |v: &View| v.state.players.iter().filter(|p| p.out != Some(true)).map(|p| v.name(p.id)).collect::<Vec<_>>();
    check(views.iter().all(|v| still(v.1) == want), "and all but the winner are out");
    let mut late = Caller::with(at, "")?;
    code(&mut late, follow(5, &game.watch_key))?;
    let mut v = View::default();
    if let Some(packet::What::Update(u)) = late.packet(Instant::now() + Duration::from_secs(5))? {
        v.take(&u);
    }
    check(over(&v) == Some(want), "and so is whoever comes after that");
    check(code(&mut host, proto::Stop { game: id.clone(), ..Default::default() })? == FINE && code(&mut late, follow(6, &game.watch_key))? == Code::CODE_NO_GAME, "a game that was stopped is gone");

    paying(&mut host, check)?;
    wishes(&mut host, check)?;
    loops(&mut host, check)?;
    deadly(&mut host, check)?;
    gifts(&mut host, check)?;
    looks(&mut host, check)?;
    shuffles(&mut host, check)?;
    alone(at, key, &mut host, seats, seed, check)?;

    // The computer at a seat.
    let mut two = seats[..2].to_vec();
    two[1].skill = Some(1);
    let mut c = Crowd::sit(at, key, &[two], seed)?;
    let began = Instant::now();
    let did = ["plays", "casts"].map(|w| format!("{} 2 {w}", seats[1].name));
    // It can be some turns before it draws a land.
    let (turn, theirs) = loop {
        c.play(Duration::from_millis(200), true)?;
        let (turn, theirs) = c.views.get(&1).map_or((0, 0), |v| (v.state.turn.number, v.log.iter().filter(|l| did.iter().any(|d| l.contains(d))).count()));
        if turn >= 5 && theirs > 0 || turn > 20 || c.is_over() || began.elapsed() > Duration::from_secs(40) {
            break (turn, theirs);
        }
    };
    check(theirs > 0 && (turn >= 5 || c.is_over()), &format!("the computer plays a seat: turn {turn} after {:.0?}, {theirs} things done by it", began.elapsed()));
    check(c.report.errors.is_empty(), &format!("nothing went wrong in that {:?}", c.report.errors));
    for t in &c.tables {
        code(&mut host, proto::Stop { game: t.id.clone(), ..Default::default() })?;
    }
    Ok(())
}

/// One answer pays with the same thing several times: mana that is there, and an ability that uses up
/// nothing but life. And a land that makes any colour for a life offers that beside its {C}.
fn paying(host: &mut Caller, check: &mut dyn FnMut(bool, &str)) -> Res<()> {
    let line = |count: u32, name: &str| proto::Line { count, name: name.into(), ..Default::default() };
    let (ape, ogre, goblin, town) = ("Simian Spirit Guide", "Treasonous Ogre", "Goblin Piker", "Starting Town");
    let deck = proto::Deck { commanders: vec![line(1, "Norin the Wary")], cards: vec![line(30, ape), line(14, ogre), line(10, goblin), line(10, town)], ..Default::default() };
    let seat = |name: &str| proto::Seat { name: name.into(), deck: deck.clone().into(), ..Default::default() };
    let start = proto::Start { name: "paying".into(), seats: vec![seat("One"), seat("Two")], deck_type: "Variant Magic - Freeform Unlimited Commander".into(), ..Default::default() };
    let Some(reply::What::Started(game)) = host.ask(start)? else { return Err("no game to pay in".into()) };
    for (i, k) in game.keys.iter().enumerate() {
        code(host, proto::Follow { r#as: i as u32 + 1, game: game.game.clone(), key: k.clone(), ..Default::default() })?;
    }
    // What was paid with one answer, and what was still asked for after it.
    let mut paid: Vec<(String, i32, String)> = vec![];
    let kinds = |paid: &[(String, i32, String)]| paid.iter().map(|p| p.0.as_str()).collect::<std::collections::BTreeSet<_>>().len();
    // What the land offered, for which cost, and what was left of that once its colour was picked.
    let mut land: Option<(Vec<String>, String, String)> = None;
    let mut open: Option<(u32, u32, bool)> = None;
    let mut views = Views::new();
    let until = Instant::now() + Duration::from_secs(40);
    while (kinds(&paid) < 2 || land.is_none() || open.is_some()) && Instant::now() < until {
        for (n, a) in hear(&mut views, host, 30)? {
            if let Some((_, q, colour)) = open.filter(|o| o.0 == n) {
                if a.q == q {
                    continue;
                }
                open = None;
                if a.kind == Kind::KIND_PAY {
                    *if colour { &mut land.as_mut().unwrap().2 } else { &mut paid.last_mut().unwrap().2 } = a.cost.clone();
                }
            }
            let v = &views[&n];
            let find = |act: Act, name: &str| a.choices.iter().filter(|c| c.act == act && v.name(c.object) == name).map(|c| c.id).collect::<Vec<_>>();
            let red: u32 = v.state.players.iter().map(|p| p.mana.red).sum();
            let picks: Vec<u32> = if a.kind == Kind::KIND_PAY {
                let of = |c: &&proto::Choice| c.act == Act::ACT_MANA && (c.object == 0 || v.name(c.object) == ogre);
                let towns: Vec<_> = a.choices.iter().filter(|c| c.object != 0 && v.name(c.object) == town).collect();
                match a.choices.iter().filter(of).max_by_key(|c| c.max) {
                    _ if land.is_none() && !towns.is_empty() && a.cost.ends_with("}{R}") => {
                        let any = towns.iter().find(|c| c.text.contains("any color")).unwrap_or(&towns[0]);
                        land = Some((towns.iter().map(|c| c.text.clone()).collect(), a.cost.clone(), String::new()));
                        open = Some((n, a.q, true));
                        vec![any.id]
                    }
                    Some(c) if c.max > 1 => {
                        paid.push((if c.object == 0 { "mana that is there".into() } else { ogre.into() }, c.max, String::new()));
                        open = Some((n, a.q, false));
                        vec![c.id; c.max as usize]
                    }
                    _ => a.choices.iter().map(|c| c.id).collect(),
                }
            } else if a.kind == Kind::KIND_PRIORITY {
                let (big, small, mana) = (find(Act::ACT_CAST, ogre), find(Act::ACT_CAST, goblin), find(Act::ACT_MANA, ape));
                let owned = !find(Act::ACT_MANA, ogre).is_empty();
                if owned && !small.is_empty() {
                    small
                } else if !owned && !big.is_empty() && red >= 4 {
                    big
                } else if !owned && !big.is_empty() && red as usize + mana.len() >= 4 {
                    mana
                } else {
                    a.choices.iter().filter(|c| c.act == Act::ACT_PLAY_LAND).map(|c| c.id).collect()
                }
                .into_iter()
                .take(1)
                .collect()
            } else if let Some(no) = a.choices.iter().find(|c| c.act == Act::ACT_NO) {
                vec![no.id]
            } else if a.may_pass {
                vec![]
            } else {
                a.choices.iter().take(a.min.max(1) as usize).map(|c| c.id).collect()
            };
            let picks = picks.into_iter().map(|choice| Pick { choice, ..Default::default() }).collect();
            let said = code(host, proto::Answer { game: n, q: a.q, picks, ..Default::default() })?;
            if said != FINE && said != Code::CODE_TOO_LATE {
                return Err(format!("{:?} for {:?}", said, a.text));
            }
        }
    }
    code(host, proto::Stop { game: game.game.clone(), ..Default::default() })?;
    check(kinds(&paid) == 2 && paid.iter().all(|p| p.2.is_empty()), &format!("one answer pays with the same thing several times: {paid:?}"));
    let fine = land.as_ref().is_some_and(|l| ["any color", "Add {C}"].iter().all(|w| l.0.iter().any(|t| t.contains(w))) && !l.2.is_empty() && !l.2.contains("{R}"));
    check(fine, &format!("a land that makes {{C}}, or any colour for a life, offers both: {land:?}"));
    Ok(())
}

/// Two players with nothing but Forests and River Boas, for whom only what a check is about is done.
struct Duel<'a> {
    host: &'a mut Caller,
    game: String,
    views: Views,
    /// The question each has answered already.
    done: [u32; 4],
    /// Who was asked what when, since this was last looked at.
    seen: Vec<(u32, Kind, Step, u32, bool)>,
    /// Until when the server says that each passes, one after the other.
    passing: [Vec<Until>; 4],
    /// What each was told apart from the log, and how many updates came.
    notices: Vec<(u32, String)>,
    updates: usize,
    until: Instant,
}
const BOA: &str = "River Boa";
/// The commander of both, where it does not matter.
const DOG: &str = "Isamaru, Hound of Konda";
const LANDS: &[&str] = &["Forest", "Swamp", "Mana Confluence"];
impl<'a> Duel<'a> {
    fn begin(host: &'a mut Caller, name: &str, cards: &[(u32, &str)]) -> Res<Duel<'a>> {
        Duel::of(host, name, cards, &["One", "Two"])
    }
    fn of(host: &'a mut Caller, name: &str, cards: &[(u32, &str)], who: &[&str]) -> Res<Duel<'a>> {
        Duel::led(host, name, DOG, cards, who)
    }
    fn led(host: &'a mut Caller, name: &str, by: &str, cards: &[(u32, &str)], who: &[&str]) -> Res<Duel<'a>> {
        let line = |count: u32, name: &str| proto::Line { count, name: name.into(), ..Default::default() };
        let deck = proto::Deck { commanders: vec![line(1, by)], cards: cards.iter().map(|c| line(c.0, c.1)).collect(), ..Default::default() };
        let seat = |name: &str| proto::Seat { name: name.into(), deck: deck.clone().into(), ..Default::default() };
        let start = proto::Start { name: name.into(), seats: who.iter().map(|n| seat(n)).collect(), deck_type: "Variant Magic - Freeform Unlimited Commander".into(), ..Default::default() };
        let Some(reply::What::Started(game)) = host.ask(start)? else { return Err(format!("no game for {name}")) };
        for (i, k) in game.keys.iter().enumerate() {
            code(host, proto::Follow { r#as: i as u32 + 1, game: game.game.clone(), key: k.clone(), ..Default::default() })?;
        }
        Ok(Duel { host, game: game.game.clone(), views: Views::new(), done: [u32::MAX; 4], seen: vec![], passing: Default::default(), notices: vec![], updates: 0, until: Instant::now() + Duration::from_secs(60) })
    }
    /// The next question that is open.
    fn next(&mut self) -> Res<(u32, Ask)> {
        while Instant::now() < self.until {
            self.look();
            if let Some((n, a)) = self.views.iter().find_map(|(n, v)| Some((*n, v.ask.clone().filter(|a| a.q != self.done[*n as usize])?))) {
                let t = &self.views[&n].state.turn;
                let now = (n, a.kind.as_known().unwrap_or_default(), t.step.as_known().unwrap_or_default(), t.number, self.stack(n) == 0);
                self.seen.push(now);
                return Ok((n, a));
            }
            self.hear()?;
        }
        Err(format!("nothing more is asked: {:?}", self.seen))
    }
    /// Takes in what has come.
    fn look(&mut self) {
        while let Some(u) = self.host.updates.pop_front() {
            self.updates += 1;
            self.notices.extend(u.events.iter().filter(|e| e.kind == proto::event::Kind::KIND_NOTICE).map(|e| (u.game, crate::caller::said(e))));
            self.passing[u.game as usize].extend(u.passing.as_ref().map(|p| p.as_known().unwrap_or_default()));
            self.views.entry(u.game).or_default().take(&u);
        }
    }
    fn hear(&mut self) -> Res<()> {
        if let Some(packet::What::Update(u)) = self.host.packet(Instant::now() + Duration::from_millis(50))? {
            self.host.updates.push_back(*u);
        }
        Ok(())
    }
    /// Until everyone has been told this, without any answer to a question. One hears of it before the other.
    fn told(&mut self, is: impl Fn(&Duel) -> bool) -> Res<()> {
        while !is(self) {
            if Instant::now() > self.until {
                return Err("not everyone is told".into());
            }
            self.hear()?;
            self.look();
        }
        Ok(())
    }
    fn stack(&self, n: u32) -> usize {
        self.views[&n].state.objects.iter().filter(|o| o.zone.unwrap_or_default() == Zone::ZONE_STACK).count()
    }
    /// What is offered of this kind, for a thing of this name.
    fn find(&self, n: u32, a: &Ask, act: Act, name: &str) -> Vec<u32> {
        a.choices.iter().filter(|c| c.act == act && (name.is_empty() || self.views[&n].name(c.object) == name)).map(|c| c.id).collect()
    }
    fn say(&mut self, n: u32, a: &Ask, picks: &[u32], until: Until, always: Always) -> Res<()> {
        match self.answer(n, a, picks, until, always, 0)? {
            FINE => Ok(()),
            c => Err(format!("{c:?} for {:?}", a.text)),
        }
    }
    /// The same so many times, or letting it go by as often.
    fn times(&mut self, n: u32, a: &Ask, picks: &[u32], times: u32) -> Res<Code> {
        self.answer(n, a, picks, if picks.is_empty() { Until::UNTIL_UNSPECIFIED } else { Until::UNTIL_RESOLVED }, Always::ALWAYS_UNSPECIFIED, times)
    }
    fn answer(&mut self, n: u32, a: &Ask, picks: &[u32], until: Until, always: Always, times: u32) -> Res<Code> {
        let picks = picks.iter().map(|c| Pick { choice: *c, ..Default::default() }).collect();
        self.done[n as usize] = a.q;
        code(self.host, proto::Answer { game: n, q: a.q, picks, until: until.into(), always: always.into(), times, ..Default::default() })
    }
    /// Plays lands and pays, and passes otherwise.
    fn usual(&mut self, n: u32, a: &Ask) -> Res<()> {
        let (land, no) = (self.find(n, a, Act::ACT_PLAY_LAND, ""), self.find(n, a, Act::ACT_NO, ""));
        let picks: Vec<u32> = match a.kind.as_known().unwrap_or_default() {
            Kind::KIND_PAY => a.choices.iter().map(|c| c.id).collect(),
            _ if !land.is_empty() => land[..1].into(),
            _ if !no.is_empty() => no,
            // To pass where something has to be chosen is to take it all back.
            k if a.may_pass && (k != Kind::KIND_CHOOSE || a.min == 0) => vec![],
            _ => a.choices.iter().take(a.min.max(1) as usize).map(|c| c.id).collect(),
        };
        self.say(n, a, &picks, Until::UNTIL_UNSPECIFIED, Always::ALWAYS_UNSPECIFIED)
    }
    /// Goes on as usual until somebody is asked this.
    fn wait(&mut self, is: impl Fn(&Duel, u32, &Ask) -> bool) -> Res<(u32, Ask)> {
        loop {
            let (n, a) = self.next()?;
            if is(self, n, &a) {
                return Ok((n, a));
            }
            self.usual(n, &a)?;
        }
    }
    /// The same until a player can do this in their own main phase, with nothing on the stack and no
    /// land left to play.
    fn main(&mut self, who: u32, act: Act, more: usize) -> Res<Ask> {
        self.main_with(who, act, BOA, more)
    }
    fn main_with(&mut self, who: u32, act: Act, name: &str, more: usize) -> Res<Ask> {
        self.wait(|d, n, a| {
            d.is_main(who, n, a) && !d.find(n, a, act, name).is_empty() && d.lands(n) >= more
        }).map(|x| x.1)
    }
    /// Whether this is asked of a player in their own main phase, with nothing on the stack and no land
    /// left to play.
    fn is_main(&self, who: u32, n: u32, a: &Ask) -> bool {
        let main = n == who && a.kind == Kind::KIND_PRIORITY && self.views[&n].state.turn.step == Step::STEP_MAIN_1 && self.stack(n) == 0;
        main && self.is_own(n) && self.find(n, a, Act::ACT_PLAY_LAND, "").is_empty()
    }
    fn is_own(&self, n: u32) -> bool {
        let s = &self.views[&n].state;
        s.players.get(n as usize - 1).is_some_and(|p| p.id == s.turn.active)
    }
    /// How many of their lands are untapped.
    fn lands(&self, n: u32) -> usize {
        let v = &self.views[&n];
        let me = v.state.players[n as usize - 1].id;
        v.state.objects.iter().filter(|o| o.zone.unwrap_or_default() == Zone::ZONE_BATTLEFIELD && o.controller == Some(me) && o.tapped != Some(true) && LANDS.contains(&v.name(o.id).as_str())).count()
    }
    /// How many cards of this name they have in hand.
    fn held(&self, n: u32, name: &str) -> usize {
        let v = &self.views[&n];
        let me = Some(v.state.players[n as usize - 1].id);
        v.state.objects.iter().filter(|o| o.zone.unwrap_or_default() == Zone::ZONE_HAND && o.owner == me && v.name(o.id) == name).count()
    }
    fn wish(&mut self, n: u32, mine: Option<&[Step]>, theirs: Option<&[Step]>, ask_all: bool) -> Res<()> {
        let stops = |s: &[Step]| proto::Stops { steps: s.iter().map(|s| (*s).into()).collect(), ..Default::default() }.into();
        let s = proto::Settings { game: n, mine: mine.map_or(Default::default(), stops), theirs: theirs.map_or(Default::default(), stops), ask_all, ..Default::default() };
        code(self.host, s).map(|_| ())
    }
}

/// How much somebody wants to be asked: where the game stops for them, until when they pass, and that
/// they are not asked where there is one answer only. And that what was done can be taken back.
fn wishes(host: &mut Caller, check: &mut dyn FnMut(bool, &str)) -> Res<()> {
    let mut d = Duel::begin(host, "wishes", &[(56, "Forest"), (43, BOA)])?;
    let (once, never) = (Until::UNTIL_UNSPECIFIED, Always::ALWAYS_UNSPECIFIED);

    // Where there is one answer only. They play their lands and one Boa in the meantime.
    let mut idle = vec![];
    for _ in 0..2 {
        let a = d.wait(|d, n, a| {
            let none = a.kind == Kind::KIND_PRIORITY && a.choices.iter().all(|c| c.act == Act::ACT_MANA) && !(d.is_own(n) && d.stack(n) == 0);
            none || !d.find(n, a, Act::ACT_CAST, BOA).is_empty()
        })?;
        if d.find(a.0, &a.1, Act::ACT_CAST, BOA).is_empty() {
            idle.push(a.1.text.clone());
        } else {
            let cast = d.find(a.0, &a.1, Act::ACT_CAST, BOA);
            d.say(a.0, &a.1, &cast[..1], once, never)?;
        }
    }
    let a = d.main(1, Act::ACT_CAST, 3)?;
    let paid = d.seen.iter().filter(|s| s.1 == Kind::KIND_PAY).count();
    check(idle.is_empty() && paid == 0, &format!("nobody is asked who can only pass, or pay with one kind of land: {idle:?}, {paid} payments"));

    // Mana that was made is put back.
    let before = d.lands(1);
    let mana = d.find(1, &a, Act::ACT_MANA, "Forest");
    check(d.find(1, &a, Act::ACT_TAKE_BACK, "").is_empty(), "there is nothing to take back at first");
    d.say(1, &a, &mana[..1], once, never)?;
    let (_, a) = d.next()?;
    let (tapped, back) = (d.lands(1), d.find(1, &a, Act::ACT_TAKE_BACK, ""));
    d.say(1, &a, &back, once, never)?;
    let (_, a) = d.next()?;
    let green = d.views[&1].state.players[0].mana.green;
    check(tapped + 1 == before && back.len() == 1 && d.lands(1) == before && green == 0, &format!("making mana can be taken back: {before} lands, {tapped}, then {} and {green} mana", d.lands(1)));

    // A spell, with and without the priority after it.
    d.wish(1, None, None, true)?;
    d.passing = Default::default();
    let cast = d.find(1, &a, Act::ACT_CAST, BOA);
    d.say(1, &a, &cast[..1], once, never)?;
    let (n, a) = d.wait(|_, n, a| n == 1 && a.kind == Kind::KIND_PRIORITY)?;
    let kept = d.stack(n);
    d.usual(n, &a)?;
    let a = d.main(1, Act::ACT_CAST, 2)?;
    let (turn, cast) = (d.views[&1].state.turn.number, d.find(1, &a, Act::ACT_CAST, BOA));
    d.say(1, &a, &cast[..1], Until::UNTIL_RESOLVED, never)?;
    let (n, a) = d.wait(|_, n, a| n == 1 && a.kind == Kind::KIND_PRIORITY)?;
    let now = &d.views[&1].state.turn;
    let at = (d.stack(1), now.number == turn, now.step == Step::STEP_MAIN_1);
    check(kept == 1 && at == (0, true, true), &format!("who casts something keeps priority, or gets it back once that has resolved: {kept}, {at:?}"));
    check(d.passing[1] == [Until::UNTIL_RESOLVED, once], &format!("and is told so: {:?}", d.passing[1]));

    // The rest of the turn.
    d.seen.clear();
    d.say(n, &a, &[], Until::UNTIL_END_STEP, never)?;
    let (n, a) = d.wait(|_, n, _| n == 1)?;
    let mine: Vec<_> = d.seen.iter().filter(|s| s.0 == 1).cloned().collect();
    check(mine == [(1, Kind::KIND_PRIORITY, Step::STEP_END, turn, true)], &format!("whoever passes until the end step is asked there, and not whether they attack: {mine:?}"));
    d.seen.clear();
    d.usual(n, &a)?;
    d.wait(|d, n, _| n == 1 && d.views[&1].state.turn.number >= turn + 3)?;
    let ends = d.seen.iter().filter(|s| s.0 == 1 && s.2 == Step::STEP_END && s.4).count();
    check(ends == 0, &format!("and not in the turns after that: {:?}", d.seen));

    // Where the game stops for somebody.
    d.wish(1, Some(&[Step::STEP_END]), Some(&[Step::STEP_UPKEEP]), true)?;
    let turn = d.views[&1].state.turn.number;
    d.wait(|d, _, _| d.views[&1].state.turn.number > turn && d.is_own(1) || d.views[&1].state.turn.number > turn + 1)?;
    d.seen.clear();
    let turn = d.views[&1].state.turn.number;
    let last = d.next()?;
    d.usual(last.0, &last.1)?;
    d.wait(|d, _, _| d.views[&1].state.turn.number >= turn + 4)?;
    let mut stops: Vec<_> = d.seen.iter().filter(|s| s.0 == 1 && s.1 == Kind::KIND_PRIORITY && s.4 && s.3 > turn && s.3 < turn + 4).map(|s| (s.3 % 2 == turn % 2, s.2)).collect();
    stops.sort_by_key(|s| (s.0, s.1 as i32));
    stops.dedup();
    let want = [Step::STEP_UPKEEP, Step::STEP_END];
    check(stops.len() == 2 && want.iter().all(|w| stops.iter().any(|s| s.1 == *w)), &format!("the game stops for them where they want: {stops:?}"));

    // Until it is their turn again, unless they are attacked.
    d.wish(1, None, None, true)?;
    d.wish(2, None, None, true)?;
    let (_, a) = d.wait(|d, n, a| n == 2 && d.is_own(2) && a.kind == Kind::KIND_PRIORITY && d.stack(2) == 0)?;
    let turn = d.views[&2].state.turn.number;
    d.seen.clear();
    d.say(2, &a, &[], Until::UNTIL_MY_TURN, never)?;
    let (_, a) = d.wait(|_, n, a| n == 1 && a.kind == Kind::KIND_ATTACK && !a.choices.is_empty())?;
    d.say(1, &a, &[a.choices[0].id], once, never)?;
    d.wait(|d, n, _| n == 2 && d.is_own(2))?;
    let asked: Vec<_> = d.seen.iter().filter(|s| s.0 == 2 && s.1 == Kind::KIND_PRIORITY).map(|s| (s.3 - turn, s.2)).collect();
    let fight = [Step::STEP_ATTACKERS, Step::STEP_BLOCKERS];
    let (last, rest) = asked.split_last().unwrap();
    check(last.0 >= 2 && !rest.is_empty() && rest.iter().all(|s| fight.contains(&s.1)), &format!("whoever passes until their turn is asked when they are attacked, and then in their turn: {asked:?}"));

    // They want to be asked again.
    let (_, a) = d.wait(|d, n, a| n == 2 && d.is_own(2) && a.kind == Kind::KIND_PRIORITY && d.stack(2) == 0)?;
    let turn = d.views[&2].state.turn.number;
    d.say(2, &a, &[], Until::UNTIL_MY_TURN, never)?;
    let said = code(d.host, proto::Attend { game: 2, ..Default::default() })?;
    d.wait(|d, n, _| n == 2 && (d.is_own(2) && d.views[&2].state.turn.number > turn || d.views[&2].state.turn.number == turn + 1))?;
    let now = d.views[&2].state.turn.number;
    check(said == FINE && now == turn + 1, &format!("until they say that they want to be asked again: in turn {now} after {turn}"));

    // An ability they always let through.
    let mut asked = vec![];
    let mut a = d.main(1, Act::ACT_ACTIVATE, 2)?;
    for i in 0..2 {
        let act = d.find(1, &a, Act::ACT_ACTIVATE, BOA);
        d.seen.clear();
        d.say(1, &a, &act[..1], Until::UNTIL_RESOLVED, never)?;
        loop {
            let (n, b) = d.next()?;
            if n == 2 && d.stack(2) == 1 {
                asked.push(i);
                d.say(2, &b, &[], once, Always::ALWAYS_THIS_TURN)?;
            } else if n == 1 && b.kind == Kind::KIND_PRIORITY {
                a = b;
                break;
            } else {
                d.usual(n, &b)?;
            }
        }
    }
    check(asked == [0], &format!("and an ability that somebody always lets through asks them once: {asked:?}"));
    code(d.host, proto::Stop { game: d.game.clone(), ..Default::default() })?;
    Ok(())
}

/// Somebody goes round a loop once by hand and then says how often. Nobody is asked more than they have to
/// be, and whoever does something about it ends it.
fn loops(host: &mut Caller, check: &mut dyn FnMut(bool, &str)) -> Res<()> {
    let (wall, shuko) = ("Wall of Blood", "Shuko");
    let mut d = Duel::begin(host, "loops", &[(45, "Swamp"), (27, wall), (27, shuko)])?;
    d.wish(1, None, None, true)?;
    d.wish(2, None, None, true)?;
    for (who, what) in [(1, wall), (2, wall), (1, shuko)] {
        let a = d.main_with(who, Act::ACT_CAST, what, 0)?;
        let cast = d.find(who, &a, Act::ACT_CAST, what);
        d.times(who, &a, &cast[..1], 0)?;
    }
    let life = |d: &Duel| d.views[&1].state.players[0].life.unwrap_or(0);
    let round = |a: &Ask, id: u32| a.choices.iter().find(|c| c.id == id).map_or(0, |c| c.round);

    // Once by hand, and then twenty times.
    let a = d.main_with(1, Act::ACT_ACTIVATE, wall, 0)?;
    let (before, first) = (life(&d), d.find(1, &a, Act::ACT_ACTIVATE, wall)[0]);
    let early = d.times(1, &a, &[first], 20)?;
    let none = round(&a, first);
    d.times(1, &a, &[first], 0)?;
    let a = d.main_with(1, Act::ACT_ACTIVATE, wall, 0)?;
    let again = d.find(1, &a, Act::ACT_ACTIVATE, wall)[0];
    let much = d.times(1, &a, &[again], 1001)?;
    check((none, round(&a, again), early, much) == (0, 1, Code::CODE_BAD_ANSWER, Code::CODE_BAD_ANSWER), &format!("a loop can be repeated once it was gone round: {none}, {}, {early:?}, {much:?}", round(&a, again)));
    (d.updates, d.seen) = (0, vec![]);
    d.times(1, &a, &[again], 20)?;
    let mut asked = vec![];
    let a = loop {
        let (n, a) = d.next()?;
        if n == 1 {
            break a;
        }
        asked.push(a.repeats);
        d.times(n, &a, &[], if asked.len() == 1 { 5 } else { a.repeats })?;
    };
    let power = d.views[&1].state.objects.iter().filter_map(|o| o.power).max().unwrap_or(0);
    check((asked == [20, 15], before - life(&d), power) == (true, 21, 21), &format!("it is gone round as often as was said, and the others say how many go by: {asked:?}, {} life, a {power}/", before - life(&d)));
    // The round that is on when somebody is asked, or that comes last, is told in full.
    let told: Vec<_> = d.views[&1].log.iter().filter(|l| l.contains("One does that")).map(|l| l.split(" One ").last().unwrap_or("").to_string()).collect();
    check(d.updates < 20 && told == ["does that 4 more times", "does that 13 more times"], &format!("without showing each time: {} updates, {told:?}", d.updates));

    // Somebody has had enough of it.
    let (before, again) = (life(&d), d.find(1, &a, Act::ACT_ACTIVATE, wall)[0]);
    d.times(1, &a, &[again], 10)?;
    let (n, a) = d.next()?;
    d.times(n, &a, &[], 3)?;
    let (n, a) = d.next()?;
    let own = d.find(n, &a, Act::ACT_ACTIVATE, wall);
    let left = a.repeats;
    d.notices.clear();
    d.say(n, &a, &own[..1], Until::UNTIL_RESOLVED, Always::ALWAYS_UNSPECIFIED)?;
    let (_, a) = d.wait(|_, n, _| n == 1)?;
    check((n, left, before - life(&d)) == (2, 7, 4) && d.notices.iter().any(|n| n.0 == 1 && n.1.contains("round 4 of 10")), &format!("whoever does something about it ends it: {left} left, {} life, {:?}", before - life(&d), d.notices));
    d.usual(1, &a)?;

    // What changes nothing is a draw to XMage if nobody says otherwise. Here there is a number to it.
    for _ in 0..2 {
        let a = d.main_with(1, Act::ACT_ACTIVATE, shuko, 0)?;
        let equip = d.find(1, &a, Act::ACT_ACTIVATE, shuko)[0];
        d.seen.clear();
        d.times(1, &a, &[equip], if round(&a, equip) > 0 { 40 } else { 0 })?;
        if round(&a, equip) == 0 {
            let (n, a) = d.next()?;
            d.say(n, &a, &[a.choices[0].id], Until::UNTIL_UNSPECIFIED, Always::ALWAYS_UNSPECIFIED)?;
        }
    }
    let (n, a) = d.next()?;
    let left = a.repeats;
    d.times(n, &a, &[], left)?;
    let (n, a) = d.next()?;
    check((left, n, a.kind == Kind::KIND_PRIORITY, d.seen.len()) == (40, 1, true, 2), &format!("nobody is asked whether that is a draw: {:?}", d.seen));
    code(d.host, proto::Stop { game: d.game.clone(), ..Default::default() })?;
    Ok(())
}

/// A loop that kills whoever goes round it. The others let all of it go by, and are asked again.
fn deadly(host: &mut Caller, check: &mut dyn FnMut(bool, &str)) -> Res<()> {
    let wall = "Wall of Blood";
    let mut d = Duel::of(host, "deadly", &[(60, "Swamp"), (39, wall)], &["One", "Two", "Three"])?;
    (1..4).try_for_each(|n| d.wish(n, None, None, true))?;
    let a = d.main_with(1, Act::ACT_CAST, wall, 0)?;
    let cast = d.find(1, &a, Act::ACT_CAST, wall);
    d.times(1, &a, &cast[..1], 0)?;
    for times in [0, 100] {
        let a = d.main_with(1, Act::ACT_ACTIVATE, wall, 0)?;
        let pay = d.find(1, &a, Act::ACT_ACTIVATE, wall)[0];
        d.seen.clear();
        d.times(1, &a, &[pay], times)?;
    }
    let turn = d.views[&2].state.turn.number;
    let mut let_go = vec![];
    let a = loop {
        let (n, a) = d.next()?;
        if n == 1 || a.repeats == 0 {
            break a;
        }
        let_go.push(a.repeats);
        d.times(n, &a, &[], a.repeats)?;
    };
    let v = &d.views[&2].state;
    let out = v.players[0].out == Some(true);
    check(let_go == [100, 100] && out && (a.kind == Kind::KIND_PRIORITY, a.repeats, v.turn.number) == (true, 0, turn), &format!("whoever dies of a loop ends it, and the others are asked again in the same turn: {let_go:?}, out: {out}, {:?} on turn {} after {turn}", a.kind, v.turn.number));
    code(d.host, proto::Stop { game: d.game.clone(), ..Default::default() })?;
    Ok(())
}

/// A loop that gives somebody something, who is asked again when it does.
fn gifts(host: &mut Caller, check: &mut dyn FnMut(bool, &str)) -> Res<()> {
    let hippo = "Questing Phelddagrif";
    let mut d = Duel::begin(host, "gifts", &[(56, "Mana Confluence"), (43, hippo)])?;
    let a = d.main_with(1, Act::ACT_CAST, hippo, 4)?;
    let cast = d.find(1, &a, Act::ACT_CAST, hippo);
    d.times(1, &a, &cast[..1], 0)?;
    d.main_with(1, Act::ACT_ACTIVATE, hippo, 6)?;
    d.wish(2, None, None, true)?;
    // They give a Hippo, once by hand and then for the rest of the lands.
    let grow = |a: &Ask| a.choices.iter().find(|c| c.act == Act::ACT_ACTIVATE && c.text.contains("Hippo")).cloned();
    let mut asked = vec![];
    let mut a = d.main_with(1, Act::ACT_ACTIVATE, hippo, 6)?;
    let mut hand = 0;
    let made = |d: &Duel| d.views[&1].state.objects.iter().filter(|o| d.views[&1].name(o.id).starts_with("Hippo")).count();
    loop {
        let c = grow(&a).ok_or("no Hippo to be had")?;
        let times = if c.round > 0 { 5 } else { 0 };
        hand += (times == 0) as u32;
        d.times(1, &a, &[c.id], times)?;
        let (n, b) = d.wait(|_, n, a| a.kind == Kind::KIND_PRIORITY && (n == 1 || a.repeats > 0))?;
        a = b;
        if times == 0 {
            continue;
        }
        let mut n = n;
        while n == 2 {
            asked.push(a.repeats);
            d.times(2, &a, &[], a.repeats)?;
            (n, a) = d.next()?;
        }
        break;
    }
    check((hand, made(&d)) == (1, 6) && asked == [5, 4], &format!("whoever gets something out of a loop is asked again, once: {asked:?}, {} Hippos, {hand} by hand", made(&d)));
    code(d.host, proto::Stop { game: d.game.clone(), ..Default::default() })?;
    Ok(())
}

/// What was shuffled cannot be told by its number: which cards of a new hand were in the one before it, as
/// about half of them were, and which card of a graveyard it is that lies face down.
fn shuffles(host: &mut Caller, check: &mut dyn FnMut(bool, &str)) -> Res<()> {
    let (once, never) = (Until::UNTIL_UNSPECIFIED, Always::ALWAYS_UNSPECIFIED);
    let mut d = Duel::begin(host, "mulligans", &[(14, "Forest")])?;
    let mut hands: Vec<Vec<u32>> = vec![];
    while hands.len() < 3 {
        let (_, a) = d.wait(|_, n, a| n == 1 && a.text.contains("ulligan"))?;
        let s = &d.views[&1].state;
        hands.push(s.objects.iter().filter(|o| o.zone.unwrap_or_default() == Zone::ZONE_HAND && o.owner == Some(s.players[0].id)).map(|o| o.id).collect());
        let again = d.find(1, &a, Act::ACT_YES, "");
        d.say(1, &a, &again, once, never)?;
    }
    let known = hands.windows(2).flat_map(|h| h[1].iter().filter(|id| h[0].contains(id))).count();
    check(known == 0 && hands.iter().all(|h| h.len() > 4), &format!("a card that was shuffled away cannot be told in the next hand: {hands:?}"));
    code(d.host, proto::Stop { game: d.game.clone(), ..Default::default() })?;

    let (mill, raise) = ("Stitcher's Supplier", "Ghastly Conscription");
    let mut d = Duel::begin(host, "piles", &[(35, "Swamp"), (50, mill), (14, raise)])?;
    for lands in [1, 2] {
        let a = d.main_with(1, Act::ACT_CAST, mill, lands)?;
        let cast = d.find(1, &a, Act::ACT_CAST, mill);
        d.say(1, &a, &cast[..1], once, never)?;
    }
    let a = d.main_with(1, Act::ACT_CAST, raise, 7)?;
    let all = |d: &Duel, n: u32, zone: Zone, back: bool| {
        let s = &d.views[&n].state;
        let of = s.objects.iter().filter(|o| o.zone.unwrap_or_default() == zone && o.owner == Some(s.players[0].id) && o.face_down.unwrap_or(false) == back);
        of.map(|o| o.id).collect::<Vec<_>>()
    };
    let before = [1, 2].map(|n| all(&d, n, Zone::ZONE_GRAVEYARD, false));
    let cast = d.find(1, &a, Act::ACT_CAST, raise);
    d.say(1, &a, &cast[..1], once, never)?;
    let (_, a) = d.wait(|d, n, a| n == 1 && a.kind != Kind::KIND_PAY && a.choices.iter().any(|c| d.views[&n].name(c.object) == "One"))?;
    let one = a.choices.iter().find(|c| d.views[&1].name(c.object) == "One").unwrap().id;
    d.say(1, &a, &[one], once, never)?;
    let lie = |d: &Duel| [1, 2].map(|n| all(d, n, Zone::ZONE_BATTLEFIELD, true));
    d.wait(|d, _, _| lie(d).iter().all(|l| !l.is_empty()))?;
    let after = lie(&d);
    let known = after.iter().zip(&before).flat_map(|(a, b)| a.iter().filter(|id| b.contains(id))).count();
    check(known == 0 && before.iter().all(|b| !b.is_empty()), &format!("nor can one of the graveyard that lies face down now: {before:?}, {after:?}"));
    code(d.host, proto::Stop { game: d.game.clone(), ..Default::default() })?;

    hides(host, check, DOG)?;
    hides(host, check, "Elvish Visionary")?;
    leaves(host, check, "Swords to Plowshares", Zone::ZONE_COMMAND)?;
    leaves(host, check, "Cloudshift", Zone::ZONE_BATTLEFIELD)?;
    returns(host, check)
}

/// A creature goes back to a hand, which triggers something, and is discarded before that has resolved.
/// Nobody else can know that it was the same card.
fn returns(host: &mut Caller, check: &mut dyn FnMut(bool, &str)) -> Res<()> {
    let (once, never) = (Until::UNTIL_UNSPECIFIED, Always::ALWAYS_UNSPECIFIED);
    let (who, back, away) = ("Featherbrained Filcher", "Unsummon", "Thrill of Possibility");
    let mut d = Duel::begin(host, "returns", &[(51, "Mana Confluence"), (16, who), (16, back), (16, away)])?;
    // Whether one of the two is shown the first player's in this zone.
    let there = |d: &Duel, n: u32, zone: Zone| {
        let v = &d.views[&n];
        v.state.objects.iter().any(|o| o.zone.unwrap_or_default() == zone && o.owner == Some(v.state.players[0].id) && v.name(o.id) == who)
    };
    let a = d.wait(|d, n, a| d.is_main(1, n, a) && d.lands(1) >= 4 && [who, back, away].iter().all(|c| d.held(1, c) > 0))?.1;
    let cast = d.find(1, &a, Act::ACT_CAST, who);
    d.say(1, &a, &cast[..1], once, never)?;
    d.wish(1, None, None, true)?;
    let (_, a) = d.wait(|d, n, a| n == 1 && a.kind == Kind::KIND_PRIORITY && d.stack(1) == 0 && there(d, 1, Zone::ZONE_BATTLEFIELD))?;
    // At the only creature there is.
    let cast = d.find(1, &a, Act::ACT_CAST, back);
    d.say(1, &a, &cast[..1], once, never)?;
    // What the ability on the stack is from.
    let from = |d: &Duel, n: u32| d.views[&n].state.objects.iter().find(|o| o.zone.unwrap_or_default() == Zone::ZONE_STACK && d.views[&n].name(o.id) == who).map(|o| o.source.unwrap_or(0));
    let (_, a) = d.wait(|d, n, a| n == 1 && a.kind == Kind::KIND_PRIORITY && from(d, 1).is_some())?;
    d.told(|d| from(d, 2).is_some())?;
    let before = [1, 2].map(|n| from(&d, n).unwrap());
    let cast = d.find(1, &a, Act::ACT_CAST, away);
    d.say(1, &a, &cast[..1], once, never)?;
    let same = |a: &Ask| a.choices.iter().find(|c| c.object == before[0]).map(|c| c.id);
    let (_, a) = d.wait(|_, n, a| n == 1 && a.kind == Kind::KIND_CHOOSE && same(a).is_some())?;
    d.say(1, &a, &[same(&a).unwrap()], once, never)?;
    d.wait(|d, n, a| n == 1 && a.kind == Kind::KIND_PRIORITY && there(d, 1, Zone::ZONE_GRAVEYARD))?;
    d.told(|d| d.stack(2) == 2 && there(d, 2, Zone::ZONE_GRAVEYARD))?;
    let after = [1, 2].map(|n| from(&d, n));
    check(before[0] != 0 && before[1] == 0 && after == [Some(0); 2], &format!("nor that a card that is discarded is the creature that went back to the hand: {before:?}, {after:?}"));
    code(d.host, proto::Stop { game: d.game.clone(), ..Default::default() })?;
    Ok(())
}

/// A creature leaves with its own ability on the stack. A commander that goes to the command zone lies open
/// all the time, so the ability still says what it is from. If it has come back that is another one.
fn leaves(host: &mut Caller, check: &mut dyn FnMut(bool, &str), spell: &str, to: Zone) -> Res<()> {
    let (once, never) = (Until::UNTIL_UNSPECIFIED, Always::ALWAYS_UNSPECIFIED);
    let who = "Rosie Cotton of South Lane";
    let mut d = Duel::led(host, "leaves", who, &[(60, "Mana Confluence"), (39, spell)], &["One", "Two"])?;
    let a = d.wait(|d, n, a| d.is_main(1, n, a) && !d.find(1, a, Act::ACT_CAST, who).is_empty() && d.lands(1) >= 4 && d.held(1, spell) > 0)?.1;
    let cast = d.find(1, &a, Act::ACT_CAST, who);
    d.say(1, &a, &cast[..1], once, never)?;
    d.wish(1, None, None, true)?;
    // The first player's things of this name in this zone, as one of the two is told.
    let of = |d: &Duel, n: u32, zone: Zone, name: &str| {
        let v = &d.views[&n];
        let me = Some(v.state.players[0].id);
        v.state.objects.iter().filter(|o| o.zone.unwrap_or_default() == zone && o.controller.or(o.owner) == me && v.name(o.id) == name).cloned().collect::<Vec<_>>()
    };
    let (_, a) = d.wait(|d, n, a| n == 1 && d.stack(1) == 1 && !of(d, 1, Zone::ZONE_BATTLEFIELD, who).is_empty() && !d.find(1, a, Act::ACT_CAST, spell).is_empty())?;
    let cast = d.find(1, &a, Act::ACT_CAST, spell);
    d.say(1, &a, &cast[..1], once, never)?;
    let (_, a) = d.wait(|d, n, a| n == 1 && a.kind != Kind::KIND_PAY && !d.find(1, a, Act::ACT_UNSPECIFIED, who).is_empty())?;
    let it = d.find(1, &a, Act::ACT_UNSPECIFIED, who);
    d.say(1, &a, &it[..1], once, never)?;
    // It has an ability when it comes back, too.
    let back = to == Zone::ZONE_BATTLEFIELD;
    let done = |d: &Duel, n: u32| of(d, n, to, who).len() == 1 && of(d, n, Zone::ZONE_STACK, spell).is_empty() && d.stack(n) == 1 + back as usize;
    if !back {
        let (_, a) = d.wait(|d, n, a| n == 1 && !d.find(1, a, Act::ACT_YES, "").is_empty())?;
        let yes = d.find(1, &a, Act::ACT_YES, "");
        d.say(1, &a, &yes, once, never)?;
    }
    d.wait(|d, n, _| n == 1 && done(d, 1))?;
    d.told(|d| done(d, 2))?;
    let from = [1, 2].map(|n| {
        let mut all: Vec<_> = d.views[&n].state.objects.iter().filter(|o| o.zone.unwrap_or_default() == Zone::ZONE_STACK).map(|o| o.source.unwrap_or(0)).collect();
        all.sort();
        all
    });
    let right = [1, 2].map(|n| if back { vec![0] } else { vec![] }.into_iter().chain(of(&d, n, to, who).iter().map(|o| o.id)).collect::<Vec<_>>());
    let what = if back { "of a creature that has come back is from nothing that is there, and the new one's from that" } else { "of a commander that has gone to the command zone is still from it" };
    check(from == right, &format!("an ability {what}: {from:?}, {right:?}"));
    code(d.host, proto::Stop { game: d.game.clone(), ..Default::default() })?;
    Ok(())
}

/// A creature is hidden among two others while something on the stack is about it: a commander and what
/// aims at it, or one with an ability of its own. Nothing may tell which of the three it is. (Whether they
/// were in fact shuffled is more than one game can say.)
fn hides(host: &mut Caller, check: &mut dyn FnMut(bool, &str), who: &str) -> Res<()> {
    let (once, never, hide) = (Until::UNTIL_UNSPECIFIED, Always::ALWAYS_UNSPECIFIED, "Become Anonymous");
    let mut d = Duel::begin(host, "hidden", &[(50, "Mana Confluence"), (15, "Elvish Visionary"), (34, hide)])?;
    // With all that it takes in hand, and the lands for it.
    let (lands, hides) = if who == DOG { (9, 2) } else { (6, 1) };
    let a = d.wait(|d, n, a| d.is_main(1, n, a) && !d.find(1, a, Act::ACT_CAST, who).is_empty() && d.lands(1) >= lands && d.held(1, hide) >= hides)?.1;
    let cast = d.find(1, &a, Act::ACT_CAST, who);
    d.say(1, &a, &cast[..1], once, never)?;
    // What the things on the stack are about, as each of the two is told.
    let about = |d: &Duel| [1, 2].map(|n| {
        let all = d.views[&n].state.objects.iter().filter(|o| o.zone.unwrap_or_default() == Zone::ZONE_STACK);
        all.flat_map(|o| o.targets.all.iter().copied().chain(o.source)).filter(|id| *id != 0).collect::<Vec<_>>()
    });
    let aim = |d: &mut Duel, stack: usize| {
        let (_, a) = d.wait(|d, n, a| {
            let there = d.views[&1].state.objects.iter().any(|o| o.zone.unwrap_or_default() == Zone::ZONE_BATTLEFIELD && d.views[&1].name(o.id) == who);
            n == 1 && a.kind == Kind::KIND_PRIORITY && there && d.stack(1) == stack && !d.find(1, a, Act::ACT_CAST, hide).is_empty()
        })?;
        let cast = d.find(1, &a, Act::ACT_CAST, hide);
        d.say(1, &a, &cast[..1], once, never)?;
        d.wait(|d, n, a| n == 1 && a.kind != Kind::KIND_PAY && a.choices.iter().any(|c| d.views[&n].name(c.object) == who)).map(|x| x.1)
    };
    if who == DOG {
        let a = aim(&mut d, 0)?;
        let it = d.find(1, &a, Act::ACT_UNSPECIFIED, who);
        d.say(1, &a, &it[..1], once, never)?;
    }
    let a = aim(&mut d, 1)?;
    // By when each came, and its number.
    let there = |d: &Duel, back: bool| [1, 2].map(|n| {
        let all = d.views[&n].state.objects.iter().filter(|o| o.zone.unwrap_or_default() == Zone::ZONE_BATTLEFIELD && o.face_down.unwrap_or(false) == back);
        all.map(|o| (o.order.unwrap_or(0), o.id)).collect::<std::collections::BTreeSet<_>>()
    });
    let (before, stack) = (there(&d, false), about(&d));
    // They want to be asked also when they can only pass, or the rest would resolve before anybody looks.
    d.wish(1, None, None, true)?;
    let named = [1, 2].map(|n| stack[n as usize - 1].iter().any(|id| d.views[&n].name(*id) == who));
    let it = d.find(1, &a, Act::ACT_UNSPECIFIED, who);
    d.say(1, &a, &it[..1], once, never)?;
    d.wait(|d, n, _| n == 1 && there(d, true)[0].len() == 3)?;
    d.told(|d| there(d, true)[1].len() == 3)?;
    let after = there(&d, true);
    let new = after.iter().zip(&before).all(|(a, b)| a.iter().all(|x| b.iter().all(|y| x.0 > y.0 && x.1 != y.1)));
    check(new && before.iter().all(|b| !b.is_empty()), &format!("nor can {who} that lies face down among others now, by when it came: {before:?}, {after:?}"));
    let left = [1, 2].map(|n| d.stack(n));
    check(named == [true; 2] && about(&d) == [[0; 0]; 2] && left == [1; 2], &format!("nor by what is on the stack, {left:?} things: it was about {stack:?}, and now about {:?}", about(&d)));
    // Apart from that, what is said of each. Whoever may look at them sees which it is.
    let said = |n: u32| {
        let all = d.views[&n].state.objects.iter().filter(|o| o.face_down == Some(true));
        all.map(|o| proto::Object { id: 0, order: None, ..o.clone() }).collect::<Vec<_>>()
    };
    let (mine, theirs) = (said(1), said(2));
    let odd = theirs.iter().find(|o| **o != theirs[0]).map(|o| (o, &theirs[0]));
    check(odd.is_none(), &format!("nor by anything else that the others are told: {odd:?}"));
    // The other two can be of the same name, but no commanders.
    let is = |o: &&proto::Object| crate::state::card(&d.views[&1].state, o.card.unwrap_or(0)).is_some_and(|c| c.other.name == who);
    let marked = mine.iter().filter(|o| o.commander == Some(true)).count();
    check(mine.iter().any(|o| is(&o)) && marked == (who == DOG) as usize, "whoever may look at them sees which it is");
    let said: Vec<&String> = d.views[&2].log.iter().filter(|l| l.contains("from library to the exile zone")).collect();
    check(said.len() == 2 && said.iter().all(|l| l.contains("face down object")), &format!("and nobody is told what the others are: {said:?}"));
    code(d.host, proto::Stop { game: d.game.clone(), ..Default::default() })?;
    Ok(())
}

/// What a client is told apart from the names of things: which is somebody's commander, what the rest
/// of a card is, and for whom a question is decided.
fn looks(host: &mut Caller, check: &mut dyn FnMut(bool, &str)) -> Res<()> {
    let (dog, fire, monk, agent, wilds, fears) = (DOG, "Fire // Ice", "Budoka Gardener", "Opposition Agent", "Evolving Wilds", "Worst Fears");
    let (once, never) = (Until::UNTIL_UNSPECIFIED, Always::ALWAYS_UNSPECIFIED);
    let mut d = Duel::begin(host, "looks", &[(30, "Mana Confluence"), (9, "Forest"), (20, wilds), (14, agent), (13, fire), (13, monk)])?;
    let a = d.main_with(1, Act::ACT_CAST, dog, 1)?;
    // Else nobody might be asked anything while it is on the stack.
    (d.wish(1, None, None, true)?, d.wish(2, None, None, true)?);
    let cast = d.find(1, &a, Act::ACT_CAST, dog);
    d.say(1, &a, &cast[..1], once, never)?;
    let (n, a) = d.wait(|d, n, a| a.kind == Kind::KIND_PRIORITY && d.stack(n) == 1)?;
    let v = &d.views[&n];
    check(v.state.objects.iter().any(|o| o.zone.unwrap_or_default() == Zone::ZONE_STACK && v.name(o.id) == dog && o.commander == Some(true)), "a commander is one on the stack as well");
    d.usual(n, &a)?;
    (d.wish(1, None, None, false)?, d.wish(2, None, None, false)?);

    let held = |d: &Duel, name: &str| d.views.values().find_map(|v| {
        let o = v.state.objects.iter().find(|o| o.zone.unwrap_or_default() == Zone::ZONE_HAND && v.name(o.id) == name)?;
        crate::state::card(&v.state, o.card.unwrap_or(0)).cloned()
    });
    let (n, a) = d.wait(|d, _, _| held(d, fire).is_some() && held(d, monk).is_some())?;
    let (split, flip) = (held(&d, fire).unwrap(), held(&d, monk).unwrap());
    let part = |c: &proto::Card| (c.name.clone(), c.cost.clone(), c.rules.len());
    check((part(&split), part(&split.other)) == ((fire.into(), "{1}{R}".into(), 1), ("Ice".into(), "{1}{U}".into(), 1)), &format!("a split card has its halves: {:?}, {:?}", part(&split), part(&split.other)));
    check(flip.other.name == "Dokai, Weaver of Life", &format!("a flip card says what it can become: {:?}", flip.other.name));
    d.usual(n, &a)?;

    // Whoever has an Opposition Agent looks through the library for whoever wants something from it.
    let a = d.main_with(1, Act::ACT_CAST, agent, 3)?;
    let cast = d.find(1, &a, Act::ACT_CAST, agent);
    d.say(1, &a, &cast[..1], once, never)?;
    let a = d.main_with(2, Act::ACT_ACTIVATE, wilds, 0)?;
    let own = a.player;
    let search = d.find(2, &a, Act::ACT_ACTIVATE, wilds);
    d.say(2, &a, &search[..1], once, never)?;
    // XMage gives them time to look around first.
    let (_, a) = d.wait(|_, n, a| n == 1 && a.text.starts_with("You got control of Two"))?;
    let on = d.find(1, &a, Act::ACT_YES, "");
    d.say(1, &a, &on, once, never)?;
    let (n, a) = d.wait(|d, n, a| n == 1 && a.choices.iter().any(|c| d.views[&n].name(c.object) == "Forest" && c.act == Act::ACT_UNSPECIFIED))?;
    check(own == 0 && d.views[&n].name(a.player) == "Two", &format!("whoever searches for somebody else is told so: for {:?}, {}", d.views[&n].name(a.player), a.text));
    code(d.host, proto::Stop { game: d.game.clone(), ..Default::default() })?;

    // A hand that is shown says what is in it, and not in which order that was drawn.
    let duress = "Duress";
    let things = ["Ankh of Mishra", "Black Vise", "Copper Tablet", "Dingus Egg", "Howling Mine", "Icy Manipulator", "Jade Monolith", "Mana Vault", "Rod of Ruin", "Zuran Orb"].map(|n| (6, n));
    let mut d = Duel::begin(host, "duress", &[&[(20, "Swamp"), (19, duress)], &things[..]].concat())?;
    let a = d.main_with(1, Act::ACT_CAST, duress, 1)?;
    let cast = d.find(1, &a, Act::ACT_CAST, duress);
    d.say(1, &a, &cast[..1], once, never)?;
    let (_, a) = d.wait(|d, n, a| n == 1 && a.kind == Kind::KIND_CHOOSE && a.choices.iter().any(|c| {
        let s = &d.views[&n].state;
        s.objects.iter().any(|o| o.id == c.object && o.zone.unwrap_or_default() == Zone::ZONE_HAND && o.owner.is_some_and(|p| p != s.players[0].id))
    }))?;
    let v = &d.views[&1];
    let names = |ids: &mut dyn Iterator<Item = u32>| ids.map(|id| v.name(id)).collect::<Vec<_>>();
    let told = v.log.iter().rev().find_map(|l| l.split(" reveals ").nth(1)).unwrap_or("").replace(&format!(" ({duress})"), "");
    let mut numbers: Vec<u32> = a.choices.iter().map(|c| c.object).collect();
    numbers.sort();
    let mut shown = vec![names(&mut a.choices.iter().map(|c| c.object)), names(&mut numbers.into_iter()), told.split(", ").map(String::from).collect()];
    shown.extend(v.state.piles.all.iter().map(|p| names(&mut p.objects.iter().copied())));
    check(shown.len() > 3 && shown.iter().all(|s| s.len() > 1 && s.is_sorted()), &format!("a hand that is shown goes by name in the question, by number, in the log and in each pile: {shown:?}"));
    code(d.host, proto::Stop { game: d.game.clone(), ..Default::default() })?;

    let mut d = Duel::begin(host, "fears", &[(56, "Swamp"), (43, fears)])?;
    let a = d.main_with(1, Act::ACT_CAST, fears, 8)?;
    let cast = d.find(1, &a, Act::ACT_CAST, fears);
    d.say(1, &a, &cast[..1], once, never)?;
    let (_, a) = d.wait(|d, n, a| n == 1 && a.kind != Kind::KIND_PAY && a.choices.iter().any(|c| d.views[&n].name(c.object) == "Two"))?;
    let two = a.choices.iter().find(|c| d.views[&1].name(c.object) == "Two").unwrap().id;
    d.say(1, &a, &[two], once, never)?;
    // They are asked in every main phase, as whoever has the turn is, though there may be nothing to do.
    let (n, a) = d.wait(|d, _, a| d.is_own(2) && a.kind == Kind::KIND_PRIORITY)?;
    let turn = &d.views[&n].state.turn;
    check((n, d.views[&n].name(a.player).as_str()) == (1, "Two") && turn.step == Step::STEP_MAIN_1, &format!("and so is whoever plays somebody else's turn: {n} for {:?} in {:?}", d.views[&n].name(a.player), turn.step));
    code(d.host, proto::Stop { game: d.game.clone(), ..Default::default() })?;
    Ok(())
}

/// One person among computers: the table can be come to while they are thinking, and the game ends once
/// the person has left.
fn alone(at: &str, key: &str, host: &mut Caller, seats: &[Seat], seed: u64, check: &mut dyn FnMut(bool, &str)) -> Res<()> {
    let mut all = seats.to_vec();
    all[1..].iter_mut().for_each(|s| s.skill = Some(6));
    let mut c = Crowd::sit(at, key, &[all], seed)?;
    let (game, watch) = (c.tables[0].id.clone(), c.tables[0].keys.last().cloned().ok_or("no key to watch with")?);
    let began = Instant::now();
    let (mut tries, mut slowest) = (0, Duration::ZERO);
    while tries < 6 && !c.is_over() && began.elapsed() < Duration::from_secs(40) {
        c.play(Duration::from_millis(150), true)?;
        let v = &c.views[&1];
        if v.ask.is_some() || v.state.turn.number < 2 || v.state.turn.active == v.state.players[0].id {
            continue;
        }
        let asked = Instant::now();
        code(host, proto::Follow { r#as: 20, game: game.clone(), key: watch.clone(), ..Default::default() })?;
        while host.updates.is_empty() && asked.elapsed() < Duration::from_secs(10) {
            if let Some(packet::What::Update(u)) = host.packet(Instant::now() + Duration::from_millis(50))? {
                host.updates.push_back(*u);
            }
        }
        slowest = slowest.max(asked.elapsed());
        code(host, proto::Unfollow { game: 20, ..Default::default() })?;
        host.updates.clear();
        tries += 1;
    }
    check(tries > 0 && slowest < Duration::from_millis(200), &format!("whoever comes while the computers are at it is shown the table: {tries} times, {slowest:.1?} at the most"));
    code(&mut c.wire, proto::Concede { game: 1, ..Default::default() })?;
    let left = Instant::now();
    while !c.is_over() && left.elapsed() < Duration::from_secs(20) {
        while let Some(u) = c.wire.updates.pop_front() {
            c.views.get_mut(&1).unwrap().take(&u);
        }
        if c.views[&1].over.is_some() {
            break;
        }
        c.play(Duration::from_millis(100), false)?;
    }
    let over = c.views[&1].over.clone();
    check(over.as_ref().is_some_and(|o| o.winners.is_empty() && o.text.contains("Only computers")), &format!("without people the game is over, after {:.1?}: {:?}", left.elapsed(), over.map(|o| o.text)));
    code(host, proto::Stop { game, ..Default::default() })?;
    Ok(())
}

type Views = std::collections::BTreeMap<u32, View>;
/// Takes in what comes for so long, and gives who is asked something then.
fn hear(views: &mut Views, c: &mut Caller, long: u64) -> Res<Vec<(u32, proto::Ask)>> {
    let until = Instant::now() + Duration::from_millis(long);
    loop {
        while let Some(u) = c.updates.pop_front() {
            views.entry(u.game).or_default().take(&u);
        }
        match c.packet(until)? {
            Some(packet::What::Update(u)) => c.updates.push_back(*u),
            Some(_) => {}
            None if Instant::now() > until => break,
            None => {}
        }
    }
    Ok(views.iter().filter_map(|v| Some((*v.0, v.1.ask.clone()?))).collect())
}

/// Valid messages with some bytes changed, from a host and from a player.
fn noise_from(at: &str, key: &str, start: &proto::Start, follow: &proto::Follow, seed: u64) {
    let mut rng = Heap::default();
    rng.rng = seed | 1;
    let mut small = start.clone();
    small.seats.iter_mut().for_each(|s| s.deck.get_or_insert_default().cards.truncate(3));
    let whole = [
        request(small), request(follow.clone()), request(proto::GetStatus::default()), request(proto::Unfollow { game: 1, ..Default::default() }),
        request(proto::Answer { game: 1, q: 2, picks: vec![Pick { choice: 1, to: 2, number: 3, text: "word".into(), ..Default::default() }], ..Default::default() }),
        request(proto::Check { deck: start.seats[0].deck.clone(), ..Default::default() }), request(proto::Attend { game: 1, ..Default::default() }),
        request(proto::Settings { game: 1, mine: proto::Stops { steps: vec![Step::STEP_END.into()], ..Default::default() }.into(), ask_all: true, ..Default::default() }),
    ];
    for i in 0..60 {
        let Ok(mut s) = dial(at) else { continue };
        let hello = request(proto::Hello { version: 1, key: if i % 2 == 0 { key.into() } else { String::new() }, ..Default::default() });
        let _ = s.write_all(&[&MAGIC[..], &framed(&hello)].concat());
        for _ in 0..20 {
            let mut below = |n: usize| (rng.random() >> 8) as usize % n.max(1);
            let mut b = whole[below(whole.len())].clone();
            for _ in 0..below(4) {
                let at = below(b.len());
                b[at] = below(256) as u8;
            }
            if below(12) == 0 {
                b.truncate(below(b.len()));
            }
            if s.write_all(&framed(&b)).is_err() {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
