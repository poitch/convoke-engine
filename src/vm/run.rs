//! The machine: frames and values in vectors, objects in the heap.
use super::compile::{self, Code, Label, Op, Quick, Site};
use super::jdk::{self, c as jc};
use super::program::{BaseKind, Class, Ct, Method, Program};
use super::value::*;
use crate::java::sym::{intern, s, Sym};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use std::cmp::Ordering;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub enum Exc {
    Throw(V),
    /// A player has to answer before this can go on.
    Ask,
    /// The machine itself cannot continue.
    Fatal(String),
    /// It took longer than `deadline`, or there was no `room` for it. Another time that might not be so.
    Late(String),
    /// Nobody is left in the game who could answer anything.
    Deserted,
}
pub type R<T> = Result<T, Exc>;

#[derive(Clone, Copy)]
pub struct Frame {
    code: &'static Code,
    pc: u32,
    base: u32,
    /// The caller wants no result (constructors, initialisers).
    drop: bool,
}

pub enum Out {
    Done(V),
    /// Waiting for an answer. The question is the last of `Vm::news` that is one.
    Ask,
    Fail(Exc),
}

pub struct Vm {
    pub prog: Arc<Program>,
    pub heap: Heap,
    pub stack: Vec<V>,
    pub frames: Vec<Frame>,
    nest: usize,
    /// How many of those were started by library code that holds nothing the collector cannot see.
    safe: usize,
    /// Whatever is done now will be taken back, so there is no need to work on a copy.
    pub trying: bool,
    /// The game itself is running, rather than the host asking it something.
    inside: bool,
    /// The state at the last question that stopped the machine cleanly, and the answers since.
    clean: Option<(Vec<V>, Vec<Frame>)>,
    answers: Vec<Answer>,
    used: usize,
    /// The last stop left the machine as it was, so nothing has to be run again.
    was_clean: bool,
    /// What the game has told the outside since the last clean stop.
    events: Vec<Event>,
    delivered: usize,
    /// Hears each event as it happens, with the game as it is at that moment.
    pub tap: Option<Tap>,
    /// The player's method that asked the last question, and what it was called with.
    pub asker: Option<(Sym, Vec<V>)>,
    /// The next answer is there already, so there is no wait to be made small for.
    pub hurry: bool,
    /// Scrambles the ids players see, so that they say nothing about what they name. Zero leaves them plain.
    pub secret: u64,
    looking: bool,
    looks: u32,
    /// While several people's views are made of the same moment, what they have in common.
    pub moment: Option<super::ours::Moment>,
    /// Values the host holds on to between calls.
    pub roots: Vec<V>,
    pub ops: u64,
    /// Methods to print the calls and results of, for finding mistakes: WATCH=canPlay,pay.
    watch: Vec<Sym>,
    /// Stops a runaway script. Counts operations since the last answer.
    pub budget: u64,
    /// The most objects one game may hold. A game is some 100,000.
    pub room: usize,
    /// What is being done came to an end before. What it leaves behind on the way depends on what was there
    /// already, so it may take four times the room. Not all there is: it could go another way this time.
    pub sure: bool,
    /// When to stop, whatever has been done.
    pub deadline: Option<std::time::Instant>,
    /// How much longer may be spent `besides` the move that is being made.
    pub besides_left: std::time::Duration,
    /// Set every millisecond while profiling, so that the next call is counted.
    tick: Arc<AtomicBool>,
    profile: FxHashMap<&'static str, (u32, u32)>,
    /// How much a computer player may work out for one decision, in steps of the machine; nothing for
    /// no end. Steps and not seconds, so that a game run again goes the same way.
    pub think: u64,
    /// What a card takes for the current hour (UTC): the one in which the game was dealt, so that a game
    /// run again goes the same way.
    pub hour: i32,
    /// What there is to know of the one thinking now: when they have to stop, and what to put back then.
    thought: Option<Thought>,
    profiling: bool,
    found: Found,
    /// Runs the Java of whatever is done natively as well, and compares.
    checking: bool,
    stress: usize,
    #[cfg(feature = "count")]
    pub counts: FxHashMap<String, u64>,
    /// The operation at which to see again whether to stop.
    look_up: u64,
}

/// How far a computer player has come with thinking. A game that is played again from its diary has
/// other garbage lying around, and still has to stop them at the same thought. So the first sweep
/// comes as soon as they begin, and nothing goes by what was there before it.
struct Thought {
    /// The step at which it is enough.
    ops: u64,
    /// How many objects there were to begin with, once that is known.
    base: Option<usize>,
    /// The static fields of every class to begin with. The real game shares them with those that are thought
    /// through.
    kept: Vec<Statics>,
    /// Whether something was thrown at it out of nowhere, be it in an initializer or in a `finally`.
    cut: bool,
}

/// What a player sends back.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Id(u32),
    Bool(bool),
    Int(i32),
    /// Nothing at all is an answer to some choices.
    Text(Option<String>),
    /// Mana of a colour (`WHITE`, …) floating in a player's pool.
    Mana(Sym, u32),
    /// This player concedes, whoever was asked.
    Concede(u32),
    /// A player does something besides answering: one of XMage's `PlayerAction`s.
    Act(u32, Sym, Option<String>),
}

pub type Tap = Arc<dyn Fn(&mut Vm, Sym, &[V]) -> R<()> + Send + Sync>;

#[derive(Clone, Debug)]
pub struct Event {
    pub kind: Sym,
    pub args: Vec<V>,
}
impl Event {
    /// Whether one of this kind asks a player something. The others only tell of something.
    pub fn asks(kind: Sym) -> bool {
        !matches!(kind.str(), "fireTableEvent" | "log" | "informPlayer" | "shuffled")
    }
}

pub type Args = SmallVec<[V; 6]>;

type Found = Box<[(Cls, *const Site, Option<&'static Method>)]>;
const FOUND: usize = 4096;
thread_local! {
    /// What was found is as true for the next game, so a thread keeps it while no game of its runs.
    static SPARE: std::cell::Cell<Option<Found>> = const { std::cell::Cell::new(None) };
}
fn found_at(c: Cls, st: &'static Site) -> usize {
    ((st as *const Site as usize >> 5) ^ (c as usize).wrapping_mul(0x9E37)) % FOUND
}
// The one raw pointer is only compared.
unsafe impl Send for Vm {}

/// How much a waiting game may have made since it was last swept.
const REST: usize = 25_000;

impl Vm {
    pub fn new(prog: Arc<Program>) -> Vm {
        let trials = crate::flags::trials().unwrap_or_default();
        Vm {
            prog, heap: Heap::default(), stack: vec![], frames: vec![], nest: 0, safe: 0, trying: false, inside: false, clean: None, answers: vec![], used: 0, was_clean: true,
            events: vec![], delivered: 0, tap: None, asker: None, hurry: false, secret: 0, looking: false, looks: 0, moment: None, roots: vec![], ops: 0, watch: vec![], budget: u64::MAX, room: 6_000_000, sure: false, deadline: None, besides_left: Default::default(), tick: Default::default(), profile: Default::default(), think: 0, hour: 0, thought: None, profiling: false, found: Default::default(), checking: trials.check, stress: trials.stress, #[cfg(feature = "count")] counts: Default::default(), look_up: 0,
        }
    }

    // stopping and resuming

    /// Call a method and let it run until it ends or needs an answer.
    pub fn start(&mut self, recv: &V, name: Sym, args: &[V]) -> Out {
        if let Some(w) = std::env::var_os("WATCH") {
            self.watch = w.to_string_lossy().split(',').map(intern).collect();
        }
        self.stack.clear();
        self.frames.clear();
        self.push(recv.clone());
        args.iter().for_each(|a| self.push(a.clone()));
        self.clean = None;
        self.heap.release(0);
        self.answers.clear();
        self.was_clean = true;
        match self.virt(name, args.len(), &[], None) {
            Ok(()) => self.go(),
            Err(e) => Out::Fail(e),
        }
    }
    pub fn answer(&mut self, a: Answer) -> Out {
        self.take(a);
        self.go()
    }
    /// As if this answer had come and what it led to had been given up.
    pub fn late(&mut self, a: Answer) -> Out {
        self.take(a);
        Out::Fail(Exc::Late("it was given up before".into()))
    }
    fn take(&mut self, a: Answer) {
        self.events.clear();
        if self.was_clean {
            self.answers.clear();
            self.delivered = 0;
            self.heap.release(0);
            self.heap.mark();
            self.clean = Some((self.stack.clone(), self.frames.clone()));
        } else if let Some((stack, frames)) = &self.clean {
            // Library code was part-way through a callback, so go back and answer it all again.
            self.stack.clone_from(stack);
            self.frames.clone_from(frames);
            self.heap.undo(0);
        }
        self.answers.push(a);
    }
    /// Lets go of what a game that waits has no use for: the way back to the question before, and
    /// what was made on the way to this one and is no longer held. `keep` is what the caller holds,
    /// and stays where it is.
    pub fn rest(&mut self, game: &V, keep: &[V]) {
        if !self.was_clean {
            return;
        }
        self.heap.release(0);
        self.clean = None;
        self.answers.clear();
        self.events = vec![];
        self.delivered = 0;
        if !self.found.is_empty() {
            SPARE.set(Some(std::mem::take(&mut self.found)));
        }
        self.stack.shrink_to(64);
        self.frames.shrink_to(16);
        self.heap.lend();
        // Copies of the whole game soon outweigh it, however big it is by now.
        let cold = self.earlier(game);
        // Someone in a hurry sweeps less often, as long as there is room for what that leaves.
        let times = if self.hurry && self.heap.len() < self.room / 4 { 8 } else { 1 };
        if self.stress > 0 || self.heap.allocs > times * REST.max(self.heap.live_after_gc / 4) || cold.len() > times * 8 {
            self.squeeze(keep, &cold);
        }
        if self.stress > 0 {
            self.heap.sleep();
            self.heap.wake();
        }
    }
    /// Writes a game that has rested down as bytes. It is not there until `wake`.
    pub fn sleep(&mut self, game: &V, keep: &[V]) {
        if !self.was_clean || self.heap.marked() || self.heap.sleeps() {
            return;
        }
        if self.heap.allocs > 0 {
            let cold = self.earlier(game);
            self.squeeze(keep, &cold);
        }
        self.heap.sleep();
        self.stack.shrink_to_fit();
        self.frames.shrink_to_fit();
    }
    pub fn wake(&mut self) {
        self.heap.wake();
    }
    /// What a game could still be taken back to, except for what is already written small: the last
    /// turns, and the moments before what was done in this one. XMage keeps one of those for nearly
    /// everything a player does, so a long turn has hundreds, each a whole copy of the game.
    fn earlier(&self, game: &V) -> Vec<H> {
        let held = |of: &V, name: Sym| -> Option<V> {
            let V::Obj(h) = of else { return None };
            let o = self.heap.get(*h);
            self.class(o.cls).slot.get(&name).map(|i| o.f.at(*i as usize))
        };
        let base = |v: Option<V>| if let Some(V::Obj(h)) = v { Some(&self.heap.get(h).base) } else { None };
        let mut out: Vec<V> = vec![];
        if let Some(Base::Map(m, _)) = base(held(game, s::gameStatesRollBack)) {
            out.extend(m.values().map(|x| x.1.clone()));
        }
        if let Some(Base::List(l)) = base(held(game, s::bookmarkStates).and_then(|g| held(&g, s::states))) {
            // The newest are the ones that get used, when somebody cannot pay after all.
            out.extend(l.iter().take(l.len().saturating_sub(2)).cloned());
        }
        out.iter().filter_map(|v| if let V::Obj(h) = v { Some(*h) } else { None }).filter(|h| !self.heap.is_frozen(*h)).collect()
    }
    /// Whether enough has been made since the last sweep for another: twice what was left then, or
    /// less where the room would run out first.
    fn due(&self) -> bool {
        let (made, left) = (self.heap.allocs, self.heap.live_after_gc);
        match &self.thought {
            Some(t) => t.base.is_none() || made > self.room / 8,
            None => made > 200_000 && (made > left * 2 || self.heap.len() > self.room / 4 * 3 && made > self.room / 8),
        }
    }
    fn squeeze(&mut self, keep: &[V], cold: &[H]) {
        let fixed: Vec<V> = self.roots.iter().chain(keep).cloned().collect();
        let mut held: Vec<&mut V> = self.stack.iter_mut().chain(self.events.iter_mut().flat_map(|e| e.args.iter_mut())).collect();
        self.heap.squeeze(&mut held, &fixed, cold);
    }
    /// With STRESS=n, does what is otherwise done to a waiting game after every n new objects, to
    /// check that it makes no difference.
    #[cold]
    fn squeeze_now(&mut self) {
        let mut games: Vec<(H, Cls)> = self.heap.all().map(|(h, o)| (h, o.cls)).collect();
        games.retain(|g| self.class(g.1).slot.contains_key(&s::gameStatesRollBack));
        let mut cold: Vec<H> = games.iter().flat_map(|g| self.earlier(&V::Obj(g.0))).collect();
        cold.sort();
        cold.dedup();
        self.squeeze(&[], &cold);
        self.heap.sleep();
        self.heap.wake();
    }
    /// Goes back to the last question, as if its answer had never come. For when the machine could not go on.
    pub fn retreat(&mut self) -> Out {
        if self.answers.pop().is_none() || self.clean.is_none() {
            return Out::Fail(self.fatal("nothing to go back to"));
        }
        let (stack, frames) = self.clean.as_ref().unwrap();
        self.stack.clone_from(stack);
        self.frames.clone_from(frames);
        self.heap.undo(0);
        if self.answers.is_empty() {
            self.was_clean = true;
            return Out::Ask;
        }
        self.events.clear();
        let out = self.go();
        // All of that was told when it was first asked, and nothing of what comes next was.
        self.delivered = self.events.len();
        out
    }
    fn go(&mut self) -> Out {
        self.nest = 0;
        self.safe = 0;
        self.trying = false;
        self.ops = 0;
        self.look_up = 0;
        self.used = 0;
        self.inside = true;
        let r = self.run(0);
        self.inside = false;
        match r {
            Ok(v) => Out::Done(v),
            Err(Exc::Ask) => Out::Ask,
            Err(e) => Out::Fail(e),
        }
    }
    /// The next answer, or stop here until there is one.
    pub fn take_answer(&mut self) -> R<Answer> {
        if let Some(a) = self.answers.get(self.used) {
            self.used += 1;
            return Ok(a.clone());
        }
        if !self.inside {
            return Err(self.fatal("asked a question while being looked at"));
        }
        self.was_clean = self.nest <= 1;
        Err(Exc::Ask)
    }
    /// What has happened since this was last called.
    pub fn news(&mut self) -> Vec<Event> {
        let v = self.events.get(self.delivered..).unwrap_or_default().to_vec();
        self.delivered = self.delivered.max(self.events.len());
        v
    }

    /// Counts which Java methods time is spent in.
    pub fn start_profile(&mut self) {
        self.profiling = true;
        self.look_up = 0;
        let tick = Arc::downgrade(&self.tick);
        std::thread::spawn(move || {
            while let Some(t) = tick.upgrade() {
                t.store(true, Relaxed);
                drop(t);
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        });
    }
    #[cold]
    fn sample(&mut self) {
        self.tick.store(false, Relaxed);
        let mut seen: Vec<&'static str> = vec![];
        for (i, f) in self.frames.iter().rev().enumerate() {
            let n = f.code.name.as_str();
            let e = self.profile.entry(n).or_default();
            e.0 += (i == 0) as u32;
            if !seen.contains(&n) {
                seen.push(n);
                e.1 += 1;
            }
        }
    }
    pub fn profile_text(&self) -> String {
        let total: u32 = self.profile.values().map(|x| x.0).sum();
        if total == 0 {
            return String::new();
        }
        let mut v: Vec<_> = self.profile.iter().collect();
        let mut out = String::new();
        for (title, by_self) in [("alone", true), ("with what it calls", false)] {
            v.sort_by_key(|x| std::cmp::Reverse(if by_self { x.1 .0 } else { x.1 .1 }));
            out += &format!("time by method, {title}:\n");
            for (n, (a, b)) in v.iter().take(if by_self { 25 } else { 70 }) {
                out += &format!("  {:5.1}%  {n}\n", if by_self { *a } else { *b } as f64 * 100.0 / total as f64);
            }
        }
        out
    }

    /// What the heap holds, by class.
    pub fn live_text(&self) -> String {
        let mut by: FxHashMap<Cls, (usize, usize)> = Default::default();
        for o in self.heap.objects() {
            let e = by.entry(o.cls).or_default();
            e.0 += 1;
            e.1 += o.size();
        }
        let mut v: Vec<_> = by.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1 .1));
        let mut out = format!("{} objects alive, {} KB:\n", self.heap.len(), v.iter().map(|x| x.1 .1).sum::<usize>() / 1024);
        for (c, (n, b)) in v.iter().take(40) {
            out += &format!("{n:9} {:7} KB  {}\n", b / 1024, self.prog.name(*c));
        }
        out
    }

    pub fn emit(&mut self, kind: Sym, args: Vec<V>) -> R<()> {
        self.events.push(Event { kind, args: args.clone() });
        // What is only being tried out, or was heard before the last answer, is not news.
        if self.inside && !self.trying && self.events.len() > self.delivered {
            if Event::asks(kind) {
                self.asker = self.frames.iter().rev().find_map(|f| {
                    let name = f.code.name.strip_prefix("mage.player.human.HumanPlayer.")?;
                    let (base, n) = (f.base as usize, f.code.nparams);
                    Some((intern(name), self.stack.get(base..base + n)?.to_vec()))
                });
            }
            // Whatever is reported while this is being told is not told.
            if let Some(t) = self.tap.take() {
                let r = self.look(|vm| t(vm, kind, &args).map(|_| V::Null));
                self.tap = Some(t);
                r?;
                // What was told may have run past the next point where this is looked at, each time.
                return self.limits();
            }
        }
        Ok(())
    }

    /// An id as players see it.
    pub fn id_text(&self, n: u32) -> String {
        id_text(n, self.secret)
    }
    /// What an id from a player names, if it is one of this game's.
    pub fn id_parse(&self, s: &str) -> Option<u32> {
        id_parse(s, self.secret)
    }

    // values

    #[inline]
    pub fn push(&mut self, v: V) {
        self.stack.push(v);
    }
    #[inline]
    fn pop(&mut self) -> V {
        self.stack.pop().unwrap_or(V::Null)
    }
    pub fn alloc(&mut self, cls: Cls, f: Vec<V>, base: Base) -> V {
        V::Obj(self.heap.alloc(Obj::new(cls, f, base)))
    }
    pub fn list(&mut self, v: Vec<V>) -> V {
        self.alloc(jc::ArrayList, vec![], Base::List(v.into()))
    }
    pub fn array(&mut self, v: Vec<V>) -> V {
        self.alloc(jc::Array, vec![], Base::List(v.into()))
    }
    pub fn class(&self, c: Cls) -> &'static Class {
        self.prog.class(c)
    }
    pub fn uuid(&mut self) -> V {
        if self.looking {
            self.looks = (self.looks + 1) % LOOK_BIT;
            return V::Id(LOOK_BIT | self.looks);
        }
        self.heap.next_id += 1;
        V::Id(self.heap.next_id)
    }

    /// Where an enum constant keeps its fields.
    fn enum_obj(&mut self, c: Cls, i: u16) -> R<H> {
        self.ensure(c)?;
        match &self.heap.statics_at(self.prog.class(c).place)[i as usize] {
            V::Obj(h) => Ok(*h),
            _ => Err(self.fatal(format!("{} used before it exists", self.prog.name(c)))),
        }
    }
    pub fn class_of(&mut self, v: &V) -> R<Cls> {
        Ok(match v {
            V::Obj(h) => self.heap.get(*h).cls,
            V::Enum(c, i) => {
                let h = self.enum_obj(*c, *i)?;
                self.heap.get(h).cls
            }
            V::Str(_) => jc::String,
            V::Id(_) => jc::UUID,
            V::Int(_) => jc::Integer,
            V::Bool(_) => jc::Boolean,
            V::Long(_) => jc::Long,
            V::Dbl(_) => jc::Double,
            V::Char(_) => jc::Character,
            V::Class(_) => jc::Class,
            V::Fun(f) => f.iface,
            V::Null => return Err(self.npe("of null")),
        })
    }
    pub fn is_a(&mut self, v: &V, c: Cls) -> R<bool> {
        if let V::Null = v {
            return Ok(false);
        }
        if let V::Fun(f) = v {
            return Ok(f.iface == c || (f.iface == 0 && self.class(c).kind == crate::java::ast::Kind::Interface));
        }
        let k = self.class_of(v)?;
        Ok(k == c || self.prog.is_a(k, c))
    }

    pub fn throw(&mut self, class: Cls, msg: impl Into<String>) -> Exc {
        let trace = self.trace(12);
        let v = self.alloc(class, vec![V::str(msg), V::Null, V::str(trace)], Base::None);
        Exc::Throw(v)
    }
    pub fn npe(&mut self, what: &str) -> Exc {
        self.throw(jc::NullPointerException, format!("null: {what}"))
    }
    pub fn fatal(&self, m: impl Into<String>) -> Exc {
        Exc::Fatal(format!("{}\n{}", m.into(), self.trace(14)))
    }
    pub fn trace(&self, n: usize) -> String {
        let mut out = String::new();
        for f in self.frames.iter().rev().take(n) {
            let i = (f.pc as usize).saturating_sub(1).min(f.code.lines.len().saturating_sub(1));
            out += &format!("    at {} ({}:{})\n", f.code.name, f.code.file, f.code.lines.get(i).unwrap_or(&0));
        }
        out
    }
    pub fn describe(&mut self, e: &Exc) -> String {
        match e {
            Exc::Throw(V::Obj(h)) => {
                let o = self.heap.get(*h).clone();
                let g = |i: usize| match o.f.get(i) {
                    Some(V::Str(s)) => s.to_string(),
                    _ => String::new(),
                };
                let cause = match o.f.get(1) {
                    Some(c @ V::Obj(_)) => format!("  caused by {}", self.describe(&Exc::Throw(c))),
                    _ => String::new(),
                };
                format!("{}: {}\n{}{cause}", self.prog.name(o.cls), g(0), g(2))
            }
            Exc::Throw(v) => format!("{v:?}"),
            Exc::Ask => "waiting for an answer".into(),
            Exc::Fatal(m) | Exc::Late(m) => m.clone(),
            Exc::Deserted => crate::live::DESERTED.into(),
        }
    }

    /// What a value holds, briefly, without running any Java.
    pub fn glance(&self, v: &V, deep: usize) -> String {
        let few = |l: &mut dyn Iterator<Item = &V>| -> String {
            let mut out: Vec<String> = l.take(9).map(|v| self.glance(v, deep.saturating_sub(1))).collect();
            if out.len() == 9 {
                out[8] = "…".into();
            }
            out.join(", ")
        };
        match v {
            V::Obj(h) => {
                let o = self.heap.get(*h);
                let k = self.class(o.cls);
                let name = k.name.str();
                if deep == 0 {
                    return name.into();
                }
                match &o.base {
                    Base::List(l) => format!("{name}[{}]", few(&mut l.iter())),
                    Base::Set(m, _) => format!("{name}{{{}}}", few(&mut m.values().map(|x| &x.0))),
                    Base::Map(m, _) => format!("{name}{{{}}}", m.values().take(8).map(|(a, b)| format!("{}: {}", self.glance(a, 1), self.glance(b, deep - 1))).collect::<Vec<_>>().join(", ")),
                    _ => {
                        let plain = |v: &V| !matches!(v, V::Obj(_) | V::Null | V::Fun(_) | V::Bool(false) | V::Int(0));
                        let f: Vec<String> = k.fields.iter().zip(o.f.iter()).filter(|(_, v)| plain(v)).take(8).map(|((n, _), v)| format!("{n}={}", self.glance(&v, 0))).collect();
                        format!("{name}({})", f.join(" "))
                    }
                }
            }
            V::Enum(c, i) => self.class(*c).consts.get(*i as usize).map_or("?".into(), |n| n.to_string()),
            V::Str(t) => format!("{t:?}"),
            V::Class(c) => self.prog.name(*c).to_string(),
            V::Fun(_) => "a function".into(),
            v => format!("{v:?}"),
        }
    }

    // classes

    #[inline]
    pub fn ensure(&mut self, c: Cls) -> R<()> {
        if matches!(self.heap.statics.get(self.prog.class(c).place as usize), Some(Some(_))) {
            return Ok(());
        }
        self.initialise(c)
    }
    fn initialise(&mut self, c: Cls) -> R<()> {
        let k = self.class(c);
        self.heap.set_statics(k.place, k.static_defaults.clone());
        if k.decl.is_none() {
            return Ok(());
        }
        if let Some(sup) = k.sup {
            self.ensure(sup)?;
        }
        if k.static_defaults.is_empty() && !k.decl.as_ref().unwrap().inits.iter().any(|i| matches!(i, crate::java::ast::Init::Block { is_static: true, .. })) {
            return Ok(());
        }
        if let Some(n) = self.prog.natives.get(&(k.full, intern("<clinit>"))).copied() {
            return n(self, &V::Null, &[]).map(|_| ());
        }
        let p = self.prog.clone();
        let code = *k.clinit.get_or_init(|| p.locked(|| compile::class_init(&p, k)));
        self.enter(code, self.stack.len(), true);
        let d = self.frames.len() - 1;
        self.run(d).map(|_| ())
    }
    pub fn get_static(&mut self, c: Cls, i: u16) -> R<V> {
        self.ensure(c)?;
        Ok(self.heap.statics_at(self.prog.class(c).place)[i as usize].clone())
    }
    pub fn set_static(&mut self, c: Cls, i: u16, v: V) -> R<()> {
        self.ensure(c)?;
        self.heap.set_static(self.prog.class(c).place, i, v);
        Ok(())
    }

    /// The object holding a value's fields.
    pub fn obj(&mut self, v: &V) -> R<H> {
        match v {
            V::Obj(h) => Ok(*h),
            V::Enum(c, i) => self.enum_obj(*c, *i),
            V::Null => Err(self.npe("field access")),
            v => Err(self.fatal(format!("no fields on {v:?}"))),
        }
    }
    pub fn field(&mut self, v: &V, n: Sym) -> R<V> {
        let h = self.obj(v)?;
        let o = self.heap.get(h);
        match self.prog.class(o.cls).slot.get(&n) {
            Some(&i) => Ok(o.f.at(i as usize)),
            None => match self.constant_of(o.cls, n) {
                Some((c, i, true)) => Ok(V::Enum(c, i)),
                Some((c, i, false)) => self.get_static(c, i),
                None => Err(self.fatal(format!("{} has no field {n}", self.prog.name(o.cls)))),
            },
        }
    }
    /// `player.TARGET_SKIP` or `outcome.Benefit`: a constant named through an object, and whether it is
    /// one of an enum.
    fn constant_of(&self, c: Cls, n: Sym) -> Option<(Cls, u16, bool)> {
        let k = self.prog.class(c);
        if let Some(i) = k.consts.iter().position(|x| *x == n) {
            return Some((c, i as u16, true));
        }
        k.statics.get(&n).map(|x| (c, x.0, false)).or_else(|| k.sup.iter().chain(&k.ifaces).find_map(|a| self.constant_of(*a, n)))
    }
    pub fn field_str(&mut self, v: &V, n: &str) -> R<V> {
        self.field(v, intern(n))
    }
    pub fn set_field(&mut self, v: &V, n: Sym, x: V) -> R<()> {
        let h = self.obj(v)?;
        let c = self.heap.get(h).cls;
        match self.prog.class(c).slot.get(&n) {
            Some(&i) => {
                self.heap.get_mut(h).f.set(i as usize, x);
                Ok(())
            }
            None => Err(self.fatal(format!("{} has no field {n}", self.prog.name(c)))),
        }
    }

    // calls from Rust

    /// What comes of a call that has been made, or could not be. Nothing of it is left on the stack.
    fn finish(&mut self, made: R<()>, depth: usize, sp: usize) -> R<V> {
        let r = match made {
            Ok(()) if self.frames.len() > depth => self.run(depth),
            Ok(()) => Ok(self.pop()),
            Err(e) => Err(e),
        };
        if r.is_err() && !matches!(r, Err(Exc::Ask)) {
            self.stack.truncate(sp);
        }
        r
    }
    pub fn call(&mut self, recv: &V, name: Sym, args: &[V]) -> R<V> {
        let (d, sp) = (self.frames.len(), self.stack.len());
        self.push(recv.clone());
        args.iter().for_each(|a| self.push(a.clone()));
        let r = self.virt(name, args.len(), &[], None);
        self.finish(r, d, sp)
    }
    /// Runs the Java body of a method that a native stands in for.
    pub fn original(&mut self, class: &str, name: &str, this: &V, args: &[V]) -> R<V> {
        let k = self.prog.find_str(class).map(|c| self.prog.class(c));
        let mut ms: Vec<&'static Method> = k.and_then(|k| Some(k.vt.get(&intern(name))?.iter().filter(|m| m.cls == k.id && m.params.len() == args.len()).copied().collect())).unwrap_or_default();
        if ms.len() > 1 {
            let types = args.iter().map(|a| self.ct_of(a)).collect::<R<Vec<_>>>()?;
            ms.sort_by_cached_key(|m| self.cost(m, &types).unwrap_or(u32::MAX));
        }
        match ms.first() {
            Some(m) => self.java(m, this, args),
            None => Err(self.fatal(format!("no {class}.{name} with {} arguments", args.len()))),
        }
    }
    /// Runs a method's own Java, whatever stands in for it.
    fn java(&mut self, m: &'static Method, this: &V, args: &[V]) -> R<V> {
        let p = self.prog.clone();
        let code = *m.code.get_or_init(|| p.locked(|| compile::method(&p, m)));
        let (d, sp) = (self.frames.len(), self.stack.len());
        if !m.is_static {
            self.push(this.clone());
        }
        args.iter().for_each(|a| self.push(a.clone()));
        self.enter(code, sp, false);
        self.finish(Ok(()), d, sp)
    }
    /// Calls Java from library code that keeps nothing in its own hands, so that the collector can
    /// run meanwhile. What the library code was called with is on the stack and is seen there.
    pub fn safely(&mut self, f: impl FnOnce(&mut Vm) -> R<V>) -> R<V> {
        self.safe += 1;
        let r = f(self);
        self.safe = self.safe.saturating_sub(1);
        r
    }
    /// Lets a computer player think, and says whether they were stopped. They look in on
    /// `thought_enough` themselves; if they do not, they are stopped where they are. That can be anywhere,
    /// so the static fields of every class are then what they were before. Not so what was changed inside an
    /// object that one of them holds, such as a map: that stays, so it should be whole after every step. The
    /// only ones known not to be are the lists that a set makes its boosters from.
    pub fn thinking(&mut self, f: impl FnOnce(&mut Vm) -> R<V>) -> (R<V>, bool) {
        if self.think == 0 || self.thought.is_some() {
            return (f(self), false);
        }
        // Every position looked at is a copy of the game.
        self.thought = Some(Thought { ops: self.ops + self.think, base: None, kept: self.heap.statics.clone(), cut: false });
        // From here on it is looked at every so many steps.
        self.look_up = self.ops;
        let r = f(self);
        let late = self.thought_enough();
        if let Some(t) = self.thought.take() {
            if t.cut {
                self.heap.restore_statics(t.kept);
            }
            // Next to nothing of it is needed any more.
            if let Some(base) = t.base {
                self.heap.recount(base);
            }
        }
        match r {
            Err(Exc::Throw(_)) if late => (Ok(V::Null), true),
            // The whole move ends here, and nothing may go on as if they had just thought enough.
            Err(e) if !matches!(e, Exc::Throw(_)) => (Err(e), false),
            r => (r, late),
        }
    }
    pub fn thought_enough(&self) -> bool {
        self.thought.as_ref().is_some_and(|t| self.ops > t.ops || t.base.is_some_and(|b| self.heap.len() > b + self.room / 2))
    }
    /// Looks at the game for someone outside it. What is made on the way is taken back, and its ids
    /// are not the game's, so that who looks and how often makes no difference to how it goes.
    pub fn look(&mut self, f: impl FnOnce(&mut Vm) -> R<V>) -> R<V> {
        let was = std::mem::replace(&mut self.looking, true);
        let r = self.aside(f);
        self.looking = was;
        r
    }
    /// The same, for as long as this if there is a limit. What is left of the one for the last move says
    /// nothing about it.
    pub fn look_for(&mut self, limit: Option<std::time::Duration>, f: impl FnOnce(&mut Vm) -> R<V>) -> R<V> {
        let was = std::mem::replace(&mut self.deadline, limit.map(|l| std::time::Instant::now() + l));
        let r = self.look(f);
        self.deadline = was;
        r
    }
    /// Does something that is not part of the move that is being made, such as showing it. It has half of
    /// what is left for that, and so much does not count as the move's own time.
    pub fn besides<T>(&mut self, f: impl FnOnce(&mut Vm) -> T) -> T {
        let (start, end) = (std::time::Instant::now(), self.deadline);
        self.deadline = end.map(|_| start + self.besides_left / 2);
        let out = f(self);
        let took = start.elapsed().min(self.besides_left);
        self.besides_left -= took;
        self.deadline = end.map(|d| d + took);
        out
    }
    pub fn is_looking(&self) -> bool {
        self.looking
    }
    /// Makes something for a view with ids that follow from this one, so that they are the same in
    /// the next view.
    pub fn numbered(&mut self, from: &V, f: impl FnOnce(&mut Vm) -> R<V>) -> R<V> {
        let V::Id(n) = from else { return f(self) };
        let was = std::mem::replace(&mut self.looks, n.wrapping_mul(64) % LOOK_BIT);
        let r = f(self);
        self.looks = was;
        r
    }
    /// Does something to the game and then takes it all back, except for the result.
    pub fn aside(&mut self, f: impl FnOnce(&mut Vm) -> R<V>) -> R<V> {
        let (m, told) = (self.heap.mark(), self.events.len());
        let (frames, stack, nest, safe) = (self.frames.len(), self.stack.len(), self.nest, self.safe);
        let r = f(self);
        let r = match r {
            Ok(v) => Ok(self.heap.undo_keeping(m, &v)),
            Err(Exc::Throw(v)) => Err(Exc::Throw(self.heap.undo_keeping(m, &v))),
            Err(Exc::Ask) => return Err(Exc::Ask),
            Err(e) => {
                self.heap.undo(m);
                Err(e)
            }
        };
        // Whatever went wrong, those who were interrupted find everything where they left it.
        self.frames.truncate(frames);
        self.stack.truncate(stack);
        (self.nest, self.safe) = (nest, safe);
        self.events.truncate(told);
        r
    }
    pub fn call_str(&mut self, recv: &V, name: &str, args: &[V]) -> R<V> {
        self.call(recv, intern(name), args)
    }
    pub fn call_static(&mut self, c: Cls, name: Sym, args: &[V]) -> R<V> {
        let (d, sp) = (self.frames.len(), self.stack.len());
        args.iter().for_each(|a| self.push(a.clone()));
        let r = self.stat(c, name, args.len(), &[], None);
        self.finish(r, d, sp)
    }
    pub fn construct(&mut self, c: Cls, args: &[V]) -> R<V> {
        let k = self.class(c);
        if k.decl.is_none() {
            return jdk::construct(self, c, args);
        }
        self.ensure(c)?;
        let v = V::Obj(self.new_obj(k));
        let (d, sp) = (self.frames.len(), self.stack.len());
        self.push(v.clone());
        args.iter().for_each(|a| self.push(a.clone()));
        self.ctor(c, args.len(), &[], None)?;
        if self.frames.len() > d {
            if let Err(e) = self.run(d) {
                if !matches!(e, Exc::Ask) {
                    self.stack.truncate(sp);
                }
                return Err(e);
            }
        }
        Ok(v)
    }
    fn new_obj(&mut self, k: &'static Class) -> H {
        self.heap.alloc(Obj::new(k.id, k.defaults.clone(), jdk::new_base(k.base)))
    }

    // choosing a method

    fn ct_of(&mut self, v: &V) -> R<Ct> {
        Ok(match v {
            V::Null => Ct::Null,
            V::Bool(_) => Ct::Bool,
            V::Int(_) => Ct::Int,
            V::Long(_) => Ct::Long,
            V::Dbl(_) => Ct::Dbl,
            V::Char(_) => Ct::Char,
            V::Fun(f) if f.iface == 0 => Ct::Fun(match &f.k {
                FunK::Lambda(c, _) => c.nparams as u8 - 1,
                _ => u8::MAX,
            }),
            v => match self.class_of(v)? {
                jc::Array => Ct::Arr,
                c => Ct::Cls(c),
            },
        })
    }
    /// How far an argument is from a parameter; `None` if it cannot be passed.
    fn fit(&self, a: Ct, p: Ct) -> Option<u32> {
        if a == p {
            return Some(0);
        }
        Some(match (a, p) {
            (_, Ct::Any) => 60,
            (Ct::Any, _) => 70,
            (Ct::Null, Ct::Int | Ct::Bool | Ct::Long | Ct::Dbl | Ct::Char) => 30,
            (Ct::Null, _) => 10,
            (Ct::Int | Ct::Char, Ct::Long) => 2,
            (Ct::Int | Ct::Char, Ct::Dbl) => 3,
            (Ct::Char, Ct::Int) => 1,
            (Ct::Long, Ct::Dbl) => 2,
            (Ct::Int | Ct::Long | Ct::Dbl, Ct::Cls(jc::Number | jc::Serializable | jc::Comparable)) => 20,
            (Ct::Bool | Ct::Char, Ct::Cls(jc::Serializable | jc::Comparable)) => 20,
            (Ct::Fun(n), Ct::Cls(c)) => match self.class(c).functional? {
                // A filter's `add` takes a `Predicate`, or an `ObjectSourcePlayerPredicate`, which extends that one but is
                // handed something else. Java goes by what the method behind `Watcher::check` takes. That is not looked at
                // here: the plain one is right for each of XMage's. One that wants the other would need a cast.
                k if k == n || n == u8::MAX => 5 + u32::from(self.class(c).ifaces.iter().any(|i| self.class(*i).functional.is_some())),
                _ => return None,
            },
            (Ct::Cls(a), Ct::Cls(p)) => *self.class(a).anc.get(&p)? as u32,
            _ => return None,
        })
    }

    fn select(&mut self, ms: &[&'static Method], n: usize, hints: &[Ct], at: usize, strict: bool) -> R<Option<(&'static Method, bool)>> {
        let mut only = None;
        let mut count = 0;
        for m in ms {
            if (m.params.len() == n || (m.varargs && n + 1 >= m.params.len())) && !m.is_abstract {
                count += 1;
                only.get_or_insert(*m);
            }
        }
        if count == 0 || (count == 1 && !strict) {
            return Ok(only.map(|m| (m, true)));
        }
        let mut fixed = hints.len() == n;
        let mut types: SmallVec<[Ct; 8]> = SmallVec::new();
        for i in 0..n {
            let h = hints.get(i).copied().unwrap_or(Ct::Any);
            types.push(if h == Ct::Any {
                fixed = false;
                let v = self.stack[at + i].clone();
                self.ct_of(&v)?
            } else {
                h
            });
        }
        for round in 0..2 {
            let mut best: Option<(u32, &'static Method)> = None;
            for m in ms.iter().filter(|m| !m.is_abstract) {
                if let Some(c) = self.cost(m, &types) {
                    if best.is_none_or(|b| c < b.0) {
                        best = Some((c, m));
                    }
                }
            }
            if let Some((_, m)) = best {
                return Ok(Some((m, fixed)));
            }
            if round == 0 {
                fixed = false;
                for i in 0..n {
                    let v = self.stack[at + i].clone();
                    types[i] = self.ct_of(&v)?;
                }
            }
        }
        Ok(None)
    }
    /// Whether the collection a class extends has the better method, when its own takes any number.
    fn library_takes(&self, name: Sym, at: usize, k: &Class) -> bool {
        let coll = |v: &V| matches!(v, V::Obj(h) if !matches!(self.heap.get(*h).base, Base::None | Base::Sb(_)) && self.heap.get(*h).cls != jc::Array);
        let hit = match name {
            s::add => !matches!(&self.stack[at], V::Obj(h) if self.heap.get(*h).cls == jc::Array),
            s::addAll | s::removeAll | s::retainAll | s::containsAll => coll(&self.stack[at]),
            _ => false,
        };
        hit && k.vt.get(&name).is_some_and(|ms| ms.iter().all(|m| m.varargs || m.params.len() != 1))
    }
    fn cost(&self, m: &Method, types: &[Ct]) -> Option<u32> {
        let (n, k) = (types.len(), m.params.len());
        if k == n && !(m.varargs && !matches!(types.last(), Some(Ct::Arr | Ct::Null))) {
            // `this(true, item)` never means a `T` that is a boolean.
            let odd = |i: usize| m.open >> i & 1 == 1 && matches!(types[i], Ct::Bool | Ct::Int | Ct::Long | Ct::Dbl | Ct::Char);
            let odd: u32 = (0..n).filter(|i| m.open != 0 && odd(*i)).map(|_| 600).sum();
            return types.iter().zip(&m.params).map(|(a, p)| self.fit(*a, *p)).sum::<Option<u32>>().map(|c| c + odd);
        }
        if !m.varargs || n + 1 < k {
            return None;
        }
        let head: Option<u32> = types.iter().zip(&m.params[..k - 1]).map(|(a, p)| self.fit(*a, *p)).sum();
        let rest: Option<u32> = types[k - 1..].iter().map(|a| self.fit(*a, m.elem)).sum();
        Some(head? + rest? + 500)
    }

    fn unpack(&self, packed: u64) -> &'static Method {
        unsafe { &*(((packed & ((1 << 46) - 1)) << 4) as *const Method) }
    }

    /// Calls a method on the value under `n` arguments. Leaves the result, or a frame that will.
    fn virt(&mut self, name: Sym, n: usize, hints: &[Ct], site: Option<&'static Site>) -> R<()> {
        let at = self.stack.len() - n - 1;
        if let (V::Obj(h), Some(st)) = (&self.stack[at], site) {
            let (h, x) = (*h, st.cache.load(Relaxed));
            let c = self.heap.get(h).cls;
            let m = if x >> 46 == c as u64 {
                Some(self.unpack(x))
            } else {
                // Where objects of several classes come by, what was last found for each.
                if self.found.is_empty() {
                    self.found = SPARE.take().unwrap_or_else(|| vec![(0, std::ptr::null(), None); FOUND].into());
                }
                let e = &self.found[found_at(c, st)];
                if e.0 == c && std::ptr::eq(e.1, st) { e.2 } else { None }
            };
            if let Some(m) = m {
                if m.plain && !st.fun && self.watch.is_empty() {
                    if let Some(code) = m.code.get() {
                        self.begin(code, at);
                        return Ok(());
                    }
                }
                return self.invoke(m, n, hints, at);
            }
        }
        let recv = self.stack[at].clone();
        if let V::Fun(f) = &recv {
            // What every object has, rather than the function itself. Printing goes nowhere.
            let r = match name {
                s::getClass if n == 0 => Some(V::Class(f.iface)),
                _ if matches!(&f.k, FunK::Lib(x, _) if x.str() == "PrintStream") => Some(V::Null),
                _ => None,
            };
            if let Some(r) = r {
                self.stack.truncate(at);
                self.push(r);
                return Ok(());
            }
            return self.call_closure(f.clone(), name, n);
        }
        let c = match &recv {
            V::Obj(h) => self.heap.get(*h).cls,
            V::Null => return Err(self.npe(&format!("calling {name}"))),
            v => self.class_of(v)?,
        };
        if let Some(st) = site {
            let x = st.cache.load(Relaxed);
            if x >> 46 == c as u64 {
                let m = self.unpack(x);
                return self.invoke(m, n, hints, at);
            }
        }
        let k = self.class(c);
        let lib = k.base != BaseKind::None && n == 1 && self.library_takes(name, at + 1, k);
        if let Some(ms) = k.vt.get(&name).filter(|_| !lib) {
            if let Some((m, fixed)) = self.select(ms, n, hints, at + 1, k.base != BaseKind::None)? {
                if let Some(st) = site.filter(|_| fixed) {
                    st.cache.store((c as u64) << 46 | (m as *const Method as u64) >> 4, Relaxed);
                    // Not there yet if nothing but constants were asked anything so far.
                    if let Some(e) = self.found.get_mut(found_at(c, st)) {
                        *e = (c, st, Some(m));
                    }
                }
                return self.invoke(m, n, hints, at);
            }
        }
        let args: Args = self.stack[at + 1..].iter().cloned().collect();
        let r = jdk::call(self, &recv, name, &args)?;
        self.stack.truncate(at);
        self.push(r);
        Ok(())
    }

    fn stat(&mut self, c: Cls, name: Sym, n: usize, hints: &[Ct], site: Option<&'static Site>) -> R<()> {
        let at = self.stack.len() - n;
        if let Some(st) = site {
            let x = st.cache.load(Relaxed);
            if x != u64::MAX {
                self.ensure(c)?;
                let m = self.unpack(x);
                return self.invoke(m, n, hints, at);
            }
        }
        let mut k = self.class(c);
        if k.decl.is_none() {
            let args: Args = self.stack[at..].iter().cloned().collect();
            let r = if name == s::new { jdk::construct(self, c, &args)? } else { jdk::call_static(self, c, name, &args)? };
            self.stack.truncate(at);
            self.push(r);
            return Ok(());
        }
        self.ensure(c)?;
        loop {
            if let Some(ms) = k.vt.get(&name) {
                if let Some((m, fixed)) = self.select(ms, n, hints, at, false)? {
                    if let Some(st) = site.filter(|_| fixed) {
                        st.cache.store((m as *const Method as u64) >> 4, Relaxed);
                    }
                    return self.invoke(m, n, hints, at);
                }
            }
            match k.outer {
                Some(o) => k = self.class(o),
                None => break,
            }
        }
        let args: Args = self.stack[at..].iter().cloned().collect();
        let r = jdk::enum_static(self, c, name, &args)?;
        self.stack.truncate(at);
        self.push(r);
        Ok(())
    }

    fn ctor(&mut self, c: Cls, n: usize, hints: &[Ct], site: Option<&'static Site>) -> R<()> {
        let at = self.stack.len() - n - 1;
        let k = self.class(c);
        if let Some(st) = site {
            let x = st.cache.load(Relaxed);
            if x != u64::MAX {
                let m = self.unpack(x);
                return self.build(m, n, hints, at);
            }
        }
        if k.ctors.is_empty() {
            let Some(plain) = k.plain.get_or_init(Default::default).get(n) else { return Err(self.fatal(format!("{} has no constructor for {n} arguments", k.full))) };
            let code = match plain.get() {
                Some(c) => c,
                None => self.prog.locked(|| plain.get_or_init(|| compile::default_ctor(&self.prog, k, n))),
            };
            self.enter(code, at, true);
            return Ok(());
        }
        match self.select(&k.ctors, n, hints, at + 1, false)? {
            Some((m, fixed)) => {
                if let Some(st) = site.filter(|_| fixed) {
                    st.cache.store((m as *const Method as u64) >> 4, Relaxed);
                }
                self.build(m, n, hints, at)
            }
            None => {
                let have: Vec<String> = self.stack[at + 1..].iter().map(|v| format!("{v:?}")).collect();
                Err(self.fatal(format!("no constructor of {} takes ({})", k.full, have.join(", "))))
            }
        }
    }

    /// Runs a constructor, which leaves nothing behind.
    fn build(&mut self, m: &'static Method, n: usize, hints: &[Ct], at: usize) -> R<()> {
        self.invoke(m, n, hints, at)?;
        if m.native.is_some() {
            self.stack.truncate(at);
        } else {
            self.frames.last_mut().unwrap().drop = true;
        }
        Ok(())
    }

    fn call_closure(&mut self, f: Arc<Fun>, name: Sym, n: usize) -> R<()> {
        let at = self.stack.len() - n - 1;
        if name != s::call {
            if f.iface != 0 {
                if let Some(ms) = self.class(f.iface).vt.get(&name) {
                    if let Some(m) = ms.iter().find(|m| !m.is_abstract && m.params.len() == n) {
                        return self.invoke(m, n, &[], at);
                    }
                }
            }
            let args: Args = self.stack[at + 1..].iter().cloned().collect();
            if let Some(r) = jdk::fun_method(self, &f, name, &args)? {
                self.stack.truncate(at);
                self.push(r);
                return Ok(());
            }
        }
        match &f.k {
            FunK::Lambda(code, _) => {
                if code.nparams != n + 1 {
                    return Err(self.fatal(format!("{} takes {} arguments, given {n} ({name})", code.name, code.nparams - 1)));
                }
                self.enter(code, at, false);
                Ok(())
            }
            FunK::Bound(t, m) => {
                self.stack[at] = t.clone();
                self.virt(*m, n, &[], None)
            }
            FunK::Ref(c, m) => {
                let args: Args = self.stack[at + 1..].iter().cloned().collect();
                if *m == s::new {
                    self.stack.truncate(at);
                    let v = if *c == jc::Array {
                        let V::Int(n) = args[0] else { return Err(self.fatal("array size")) };
                        self.array(vec![V::Null; n as usize])
                    } else {
                        self.construct(*c, &args)?
                    };
                    self.push(v);
                    return Ok(());
                }
                let k = self.class(*c);
                let is_static = if k.decl.is_some() {
                    match k.vt.get(m) {
                        Some(ms) => ms.iter().any(|x| x.is_static && (x.params.len() == n || x.varargs)),
                        None => matches!(m.str(), "valueOf"),
                    }
                } else {
                    jdk::is_static(*c, *m, n)
                };
                self.stack.remove(at);
                if is_static {
                    self.stat(*c, *m, n, &[], None)
                } else {
                    self.virt(*m, n - 1, &[], None)
                }
            }
            FunK::Lib(k, held) => {
                let args: Args = self.stack[at + 1..].iter().cloned().collect();
                let held = held.clone();
                let r = jdk::call_lib(self, *k, &held, &args)?;
                self.stack.truncate(at);
                self.push(r);
                Ok(())
            }
        }
    }

    fn enter(&mut self, code: &'static Code, base: usize, drop: bool) {
        self.stack.resize(base + code.nlocals.max(code.nparams), V::Null);
        self.frames.push(Frame { code, pc: 0, base: base as u32, drop });
    }

    /// `at` is where the receiver is (or the first argument, for a static method).
    fn invoke(&mut self, m: &'static Method, n: usize, hints: &[Ct], at: usize) -> R<()> {
        let has_recv = self.stack.len() - n > at;
        let first = at + has_recv as usize;
        if m.varargs {
            let k = m.params.len();
            let direct = n == k
                && match self.stack.last().unwrap() {
                    V::Obj(h) => self.heap.get(*h).cls == jc::Array,
                    V::Null => hints.last() != Some(&Ct::Any),
                    _ => false,
                };
            if !direct {
                let rest = self.stack.split_off(first + k - 1);
                let a = self.array(rest);
                self.push(a);
            }
        }
        if m.widen {
            for (i, p) in m.params.iter().enumerate() {
                if let (Ct::Long | Ct::Dbl, V::Int(x)) = (p, &self.stack[first + i]) {
                    self.stack[first + i] = if *p == Ct::Long { V::Long(*x as i64) } else { V::Dbl(*x as f64) };
                } else if let (Ct::Dbl, V::Long(x)) = (p, &self.stack[first + i]) {
                    self.stack[first + i] = V::Dbl(*x as f64);
                }
            }
        }
        if hints.iter().any(|h| matches!(h, Ct::Fun(_))) {
            for (i, p) in m.params.iter().enumerate() {
                if let (Ct::Cls(c), V::Fun(f)) = (p, &self.stack[first + i]) {
                    if f.iface == 0 && self.prog.class(*c).decl.is_some() {
                        self.stack[first + i] = V::Fun(Arc::new(Fun { k: f.k.clone(), iface: *c }));
                    }
                }
            }
        }
        let watched = !self.watch.is_empty() && self.watch.contains(&m.name);
        if watched {
            let args: Vec<String> = self.stack[at..].iter().map(|v| self.glance(v, 2)).collect();
            eprintln!("{:w$}{}.{}({})", "", self.prog.name(m.cls), m.name, args.join(", "), w = self.frames.len());
        }
        if let Some(f) = m.native {
            let this = if has_recv { self.stack[at].clone() } else { V::Null };
            let args: Args = self.stack[first..].iter().cloned().collect();
            let r = f(self, &this, &args)?;
            if self.checking && m.fast {
                let class = self.prog.name(m.cls).str();
                let was = self.java(m, &this, &args)?;
                if !self.agree(&r, &was) {
                    let shown: Vec<String> = [&r, &was].into_iter().chain(&args).map(|v| self.glance(v, 2)).collect();
                    return Err(self.fatal(format!("{class}.{} differs from its Java: {}", m.name, shown.join(" | "))));
                }
            }
            if watched {
                eprintln!("{:w$}{} -> {}", "", m.name, self.glance(&r, 3), w = self.frames.len());
            }
            self.stack.truncate(at);
            self.push(r);
            return Ok(());
        }
        if m.is_static && has_recv {
            self.stack.remove(at);
        } else if !m.is_static && !has_recv {
            return Err(self.fatal(format!("{}.{} needs an object", self.prog.name(m.cls), m.name)));
        }
        let code = match m.code.get() {
            Some(c) => *c,
            None => {
                let p = self.prog.clone();
                m.code.get_or_init(|| p.locked(|| compile::method(&p, m)))
            }
        };
        if m.is_static {
            self.enter(code, at, false);
        } else {
            self.begin(code, at);
        }
        Ok(())
    }
    /// Starts a method on the object at `at`, or answers for it.
    #[inline]
    fn begin(&mut self, code: &'static Code, at: usize) {
        let v = match (code.quick, &self.stack[at]) {
            (Quick::Field(i), V::Obj(h)) => self.heap.get(*h).f.at(i as usize),
            (Quick::Same(op), _) => match op {
                Op::True => V::Bool(true),
                Op::False => V::Bool(false),
                Op::Int(n) => V::Int(n),
                Op::Enum(c, i) => V::Enum(c, i),
                _ => V::Null,
            },
            _ => return self.enter(code, at, false),
        };
        self.stack.truncate(at);
        self.push(v);
    }

    // the loop

    /// Counts a call or a turn round a loop, and stops a game that takes too much of anything.
    #[inline]
    fn step(&mut self) -> R<()> {
        self.ops += 1;
        // Far deeper than any game goes, and about where Java gives up.
        if self.frames.len() > 6000 {
            return Err(self.cut(jc::StackOverflowError));
        }
        if self.ops < self.look_up {
            return Ok(());
        }
        self.check()
    }
    #[cold]
    fn check(&mut self) -> R<()> {
        if self.tick.load(Relaxed) {
            self.sample();
        }
        if self.ops > self.budget {
            return Err(self.fatal("this is taking too long"));
        }
        // Every call is looked at while they are being counted.
        self.look_up = self.ops + if self.profiling { 1 } else { 1024 };
        if self.thought.as_ref().is_some_and(|t| self.ops > t.ops + self.think / 2 || t.base.is_some_and(|b| self.heap.len() > b + self.room / 4 * 3)) {
            return Err(self.cut(jc::InterruptedException));
        }
        if self.ops & 0xFFFF < 1024 { self.limits() } else { Ok(()) }
    }
    /// Throws something at whatever Java is running, wherever that is.
    #[cold]
    fn cut(&mut self, what: Cls) -> Exc {
        if let Some(t) = &mut self.thought {
            t.cut = true;
        }
        self.throw(what, "")
    }
    /// Whether there are memory and time left.
    fn limits(&self) -> R<()> {
        let room = self.room * if self.sure { 4 } else { 1 };
        if self.heap.len() > room || self.heap.logged() > room * 4 {
            let (now, kept, undo) = (self.heap.len(), self.heap.live_after_gc, self.heap.logged());
            return Err(Exc::Late(format!("out of memory: {now} objects, {kept} of them after the last clean-up, and {undo} changes to undo\n{}", self.trace(14))));
        }
        if self.deadline.is_some_and(|d| std::time::Instant::now() > d) {
            return Err(Exc::Late(format!("out of time\n{}", self.trace(14))));
        }
        Ok(())
    }

    /// Runs until only `stop` frames are left.
    pub fn run(&mut self, stop: usize) -> R<V> {
        self.nest += 1;
        if self.nest > 400 {
            self.nest -= 1;
            return Err(self.fatal("nested too deeply"));
        }
        let r = loop {
            match self.exec(stop) {
                Err(Exc::Throw(v)) => {
                    match self.unwind(&v, stop) {
                        Ok(true) => {}
                        Ok(false) => break Err(Exc::Throw(v)),
                        Err(e) => break Err(e),
                    }
                }
                r => break r,
            }
        };
        self.nest = self.nest.saturating_sub(1);
        r
    }

    fn unwind(&mut self, v: &V, stop: usize) -> R<bool> {
        while self.frames.len() > stop {
            let f = *self.frames.last().unwrap();
            let pc = f.pc.saturating_sub(1);
            for t in &f.code.tries {
                if t.from <= pc && pc < t.to {
                    let mut hit = t.types.is_empty();
                    for c in &t.types {
                        hit |= self.is_a(v, *c)?;
                    }
                    if hit {
                        self.stack.truncate(f.base as usize + f.code.nlocals);
                        self.push(v.clone());
                        self.frames.last_mut().unwrap().pc = t.target;
                        return Ok(true);
                    }
                }
            }
            self.frames.pop();
            self.stack.truncate(f.base as usize);
        }
        Ok(false)
    }

    fn exec(&mut self, stop: usize) -> R<V> {
        let mut f = *self.frames.last().unwrap();
        let mut pc = f.pc as usize;
        let mut ops: &'static [Op] = &f.code.ops;
        macro_rules! save {
            () => {
                self.frames.last_mut().unwrap().pc = pc as u32
            };
        }
        macro_rules! tri {
            ($e:expr) => {
                match $e {
                    Ok(v) => v,
                    Err(e) => {
                        if let Exc::Ask = e {
                            // Run this operation again once there is an answer.
                            if self.nest <= 1 {
                                self.frames.last_mut().unwrap().pc = pc as u32 - 1;
                            }
                        }
                        return Err(e);
                    }
                }
            };
        }
        macro_rules! reload {
            () => {{
                f = *self.frames.last().unwrap();
                pc = f.pc as usize;
                ops = &f.code.ops;
            }};
        }
        // The outcome of a test, which is nearly always for the jump that follows.
        macro_rules! test {
            ($e:expr) => {{
                let b: bool = $e;
                match ops[pc] {
                    Op::JmpF(t) => pc = if b { pc + 1 } else { t as usize },
                    Op::JmpT(t) => pc = if b { t as usize } else { pc + 1 },
                    _ => self.push(V::Bool(b)),
                }
            }};
        }
        loop {
            let op = ops[pc];
            pc += 1;
            #[cfg(feature = "count")]
            {
                let name = format!("{op:?}");
                *self.counts.entry(name.split('(').next().unwrap().to_string()).or_default() += 1;
                if let Op::Call(i) | Op::CallStatic(i) | Op::Ctor(i) | Op::CallSuper(i) = op {
                    let st = &f.code.sites[i as usize];
                    let to = match self.stack.get(self.stack.len().wrapping_sub(st.argc as usize + 1)) {
                        Some(V::Obj(h)) if matches!(op, Op::Call(_)) => self.prog.name(self.heap.get(*h).cls).to_string(),
                        _ => self.prog.name(st.cls).to_string(),
                    };
                    *self.counts.entry(format!("> {}.{}", to.rsplit('.').next().unwrap(), st.name)).or_default() += 1;
                }
            }
            match op {
                Op::Null => self.push(V::Null),
                Op::True => self.push(V::Bool(true)),
                Op::False => self.push(V::Bool(false)),
                Op::Int(n) => self.push(V::Int(n)),
                Op::Const(i) => self.push(f.code.consts[i as usize].clone()),
                Op::Enum(c, i) => self.push(V::Enum(c, i)),
                Op::Class(c) => self.push(V::Class(c)),
                Op::Load(i) => {
                    let v = self.stack[f.base as usize + i as usize].clone();
                    self.push(v);
                }
                Op::LoadF(i, k) => {
                    let v = match &self.stack[f.base as usize + i as usize] {
                        V::Obj(h) => self.heap.get(*h).f.at(k as usize),
                        o => {
                            // Left to the field read that follows.
                            let o = o.clone();
                            self.push(o);
                            continue;
                        }
                    };
                    pc += 1;
                    self.push(v);
                }
                Op::CopyF(i) => {
                    let (l, run) = &f.code.copies[i as usize];
                    let base = f.base as usize;
                    match (&self.stack[base], &self.stack[base + *l as usize]) {
                        (&V::Obj(to), &V::Obj(from)) if to != from => {
                            let mut v = std::mem::take(&mut self.heap.get_mut(to).f);
                            let o = self.heap.get(from);
                            for &(a, b) in run {
                                v.copy(b as usize, &o.f, a as usize);
                            }
                            self.heap.get_mut(to).f = v;
                            pc += run.len() * 4 - 1;
                        }
                        // Left to the assignments that follow, one by one.
                        (this, _) => {
                            let v = this.clone();
                            self.push(v);
                        }
                    }
                }
                Op::Store(i) => {
                    let v = self.pop();
                    self.stack[f.base as usize + i as usize] = v;
                }
                Op::Cap(i) => {
                    let V::Fun(x) = &self.stack[f.base as usize] else { unreachable!() };
                    let FunK::Lambda(_, caps) = &x.k else { unreachable!() };
                    let v = caps[i as usize].clone();
                    self.push(v);
                }
                Op::Dup => {
                    let v = self.stack.last().unwrap().clone();
                    self.push(v);
                }
                Op::Dup2 => {
                    let n = self.stack.len();
                    let (a, b) = (self.stack[n - 2].clone(), self.stack[n - 1].clone());
                    self.push(a);
                    self.push(b);
                }
                Op::DupX(k) => {
                    let v = self.stack.last().unwrap().clone();
                    let at = self.stack.len() - 1 - k as usize;
                    self.stack.insert(at, v);
                }
                Op::Pop => {
                    self.stack.pop();
                }
                Op::GetF(i) => {
                    let o = self.pop();
                    let v = if let V::Obj(h) = o {
                        self.heap.get(h).f.at(i as usize)
                    } else {
                        save!();
                        let h = tri!(self.obj(&o));
                        self.heap.get(h).f.at(i as usize)
                    };
                    self.push(v);
                }
                Op::PutF(i) => {
                    let v = self.pop();
                    let o = self.pop();
                    save!();
                    let h = tri!(self.obj(&o));
                    self.heap.get_mut(h).f.set(i as usize, v);
                }
                Op::SetF(i) => {
                    let v = self.pop();
                    let Some(V::Obj(h)) = self.stack.last() else { unreachable!() };
                    let h = *h;
                    self.heap.get_mut(h).f.set(i as usize, v);
                }
                Op::GetDyn(n) => {
                    let o = self.pop();
                    save!();
                    let v = tri!(self.field(&o, n));
                    self.push(v);
                }
                Op::PutDyn(n) => {
                    let v = self.pop();
                    let o = self.pop();
                    save!();
                    tri!(self.set_field(&o, n, v));
                }
                Op::GetS(i) => {
                    save!();
                    let (c, i) = f.code.statics[i as usize];
                    let v = tri!(self.get_static(c, i));
                    self.push(v);
                }
                Op::PutS(i) => {
                    save!();
                    let (c, i) = f.code.statics[i as usize];
                    let v = self.pop();
                    tri!(self.set_static(c, i, v));
                }
                Op::ArrLen => {
                    let a = self.pop();
                    save!();
                    let n = tri!(self.list_len(&a));
                    self.push(V::Int(n as i32));
                }
                Op::ALoad => {
                    save!();
                    let i = self.pop();
                    let a = self.pop();
                    let v = tri!(self.at(&a, &i));
                    self.push(v);
                }
                Op::AStore => {
                    save!();
                    let v = self.pop();
                    let i = self.pop();
                    let a = self.pop();
                    tri!(self.at(&a, &i));
                    let (V::Obj(h), V::Int(i)) = (a, i) else { unreachable!() };
                    let Base::List(l) = &mut self.heap.get_mut(h).base else { unreachable!() };
                    l[i as usize] = v;
                }
                Op::NewArr(dims, z) => {
                    let mut sizes = vec![];
                    for _ in 0..dims {
                        if let V::Int(n) = self.pop() {
                            sizes.push(n as usize);
                        }
                    }
                    sizes.reverse();
                    let z = f.code.consts[z as usize].clone();
                    let v = self.new_array(&sizes, z);
                    self.push(v);
                }
                Op::ArrLit(n) => {
                    let at = self.stack.len() - n as usize;
                    let v = self.stack.split_off(at);
                    let a = self.array(v);
                    self.push(a);
                }
                Op::New(c) => {
                    save!();
                    tri!(self.ensure(c));
                    let h = self.new_obj(self.prog.class(c));
                    self.push(V::Obj(h));
                }
                Op::EnumNew(i, of) => {
                    let c = {
                        let k = self.prog.class(of);
                        if k.kind == crate::java::ast::Kind::Enum {
                            of
                        } else {
                            k.sup.unwrap()
                        }
                    };
                    let h = self.new_obj(self.prog.class(of));
                    self.heap.set_static(self.prog.class(c).place, i, V::Obj(h));
                    self.push(V::Enum(c, i));
                }
                Op::Call(i) => {
                    save!();
                    if self.stress > 0 && self.heap.allocs > self.stress && self.nest <= 1 && self.inside && !self.heap.marked() {
                        self.squeeze_now();
                    }
                    if self.nest <= 1 + self.safe && self.inside && self.due() {
                        self.gc();
                    }
                    let st = &f.code.sites[i as usize];
                    tri!(self.virt(st.name, st.argc as usize, &st.hints, Some(st)));
                    self.step()?;
                    reload!();
                }
                Op::CallSuper(i) => {
                    save!();
                    let st = &f.code.sites[i as usize];
                    let n = st.argc as usize;
                    let at = self.stack.len() - n - 1;
                    let k = self.prog.class(st.cls);
                    let m = match k.vt.get(&st.name) {
                        Some(ms) => tri!(self.select(ms, n, &st.hints, at + 1, k.base != BaseKind::None)),
                        None => None,
                    };
                    match m {
                        Some((m, _)) => tri!(self.invoke(m, n, &st.hints, at)),
                        None => {
                            let args: Args = self.stack[at + 1..].iter().cloned().collect();
                            let this = self.stack[at].clone();
                            let r = tri!(jdk::call(self, &this, st.name, &args));
                            self.stack.truncate(at);
                            self.push(r);
                        }
                    }
                    reload!();
                }
                Op::CallStatic(i) => {
                    save!();
                    let st = &f.code.sites[i as usize];
                    tri!(self.stat(st.cls, st.name, st.argc as usize, &st.hints, Some(st)));
                    self.step()?;
                    reload!();
                }
                Op::Ctor(i) => {
                    save!();
                    let st = &f.code.sites[i as usize];
                    tri!(self.ctor(st.cls, st.argc as usize, &st.hints, Some(st)));
                    reload!();
                }
                Op::JdkInit(n) => {
                    save!();
                    let at = self.stack.len() - n as usize - 1;
                    let args: Args = self.stack.drain(at + 1..).collect();
                    let this = self.pop();
                    tri!(jdk::super_init(self, &this, &args));
                }
                Op::Init(c) => {
                    let k = self.prog.class(c);
                    let code = match k.init.get() {
                        Some(c) => *c,
                        None => {
                            let p = self.prog.clone();
                            k.init.get_or_init(|| p.locked(|| compile::instance_init(&p, k)))
                        }
                    };
                    if code.ops.len() > 1 {
                        save!();
                        let this = self.stack[f.base as usize].clone();
                        let at = self.stack.len();
                        self.push(this);
                        self.enter(code, at, true);
                        reload!();
                    }
                }
                Op::Lambda(i) => {
                    let (code, n) = f.code.lambdas[i as usize];
                    let at = self.stack.len() - n;
                    let caps: Box<[V]> = self.stack.drain(at..).collect();
                    self.push(V::Fun(Arc::new(Fun { k: FunK::Lambda(code, caps), iface: 0 })));
                }
                Op::RefBound(n) => {
                    let t = self.pop();
                    self.push(V::Fun(Arc::new(Fun { k: FunK::Bound(t, n), iface: 0 })));
                }
                Op::AsIface(c) => {
                    if let Some(V::Fun(f)) = self.stack.last_mut() {
                        *f = Arc::new(Fun { k: f.k.clone(), iface: c });
                    }
                }
                Op::RefCls(c, n) => self.push(V::Fun(Arc::new(Fun { k: FunK::Ref(c, n), iface: 0 }))),
                Op::Add => {
                    let b = self.pop();
                    let a = self.pop();
                    let v = if let (V::Int(a), V::Int(b)) = (&a, &b) {
                        V::Int(a.wrapping_add(*b))
                    } else if matches!(a, V::Str(_)) || matches!(b, V::Str(_)) || !(num(&a) && num(&b)) {
                        save!();
                        let mut x = tri!(self.str(&a));
                        x += &tri!(self.str(&b));
                        V::str(x)
                    } else {
                        tri!(self.arith(op, a, b))
                    };
                    self.push(v);
                }
                Op::Sub | Op::Mul | Op::Div | Op::Rem | Op::Shl | Op::Shr | Op::Ushr | Op::And | Op::Or | Op::Xor => {
                    let b = self.pop();
                    let a = self.pop();
                    save!();
                    let v = tri!(self.arith(op, a, b));
                    self.push(v);
                }
                Op::Neg => {
                    let v = match self.pop() {
                        V::Int(n) => V::Int(n.wrapping_neg()),
                        V::Long(n) => V::Long(n.wrapping_neg()),
                        V::Dbl(n) => V::Dbl(-n),
                        _ => {
                            save!();
                            return Err(self.npe("negating"));
                        }
                    };
                    self.push(v);
                }
                Op::Not => {
                    let v = self.pop();
                    save!();
                    let b = tri!(self.bool(&v));
                    test!(!b);
                }
                Op::Inv => {
                    let v = match self.pop() {
                        V::Long(n) => V::Long(!n),
                        V::Int(n) => V::Int(!n),
                        v => v,
                    };
                    self.push(v);
                }
                Op::Lt | Op::Le | Op::Gt | Op::Ge => {
                    let b = self.pop();
                    let a = self.pop();
                    let o = if let (V::Int(a), V::Int(b)) = (&a, &b) {
                        Some(a.cmp(b))
                    } else {
                        save!();
                        let (x, y) = (tri!(self.dbl(&a)), tri!(self.dbl(&b)));
                        x.partial_cmp(&y)
                    };
                    let r = match (op, o) {
                        (_, None) => false,
                        (Op::Lt, Some(o)) => o == Ordering::Less,
                        (Op::Le, Some(o)) => o != Ordering::Greater,
                        (Op::Gt, Some(o)) => o == Ordering::Greater,
                        (_, Some(o)) => o != Ordering::Less,
                    };
                    test!(r);
                }
                Op::Eq | Op::Ne => {
                    let b = self.pop();
                    let a = self.pop();
                    test!(same(&a, &b) == matches!(op, Op::Eq));
                }
                Op::Inc(i, d) => {
                    let v = &mut self.stack[f.base as usize + i as usize];
                    match v {
                        V::Int(n) => *n = n.wrapping_add(d as i32),
                        V::Long(n) => *n = n.wrapping_add(d as i64),
                        V::Dbl(n) => *n += d as f64,
                        _ => {
                            save!();
                            return Err(self.npe("counting"));
                        }
                    }
                }
                Op::ToInt | Op::ToShort | Op::ToByte => {
                    let n = match self.pop() {
                        V::Int(n) => n,
                        V::Long(n) => n as i32,
                        V::Dbl(n) => n as i32,
                        V::Char(c) => c as i32,
                        v => {
                            // An `Integer` cast of something that is one, or null.
                            self.push(v);
                            continue;
                        }
                    };
                    self.push(V::Int(match op {
                        Op::ToShort => n as i16 as i32,
                        Op::ToByte => n as i8 as i32,
                        _ => n,
                    }));
                }
                Op::ToLong => {
                    let v = match self.pop() {
                        V::Int(n) => V::Long(n as i64),
                        V::Dbl(n) => V::Long(n as i64),
                        V::Char(c) => V::Long(c as i64),
                        v => v,
                    };
                    self.push(v);
                }
                Op::ToDbl => {
                    let v = match self.pop() {
                        V::Int(n) => V::Dbl(n as f64),
                        V::Long(n) => V::Dbl(n as f64),
                        V::Char(c) => V::Dbl(c as u32 as f64),
                        v => v,
                    };
                    self.push(v);
                }
                Op::ToChar => {
                    let v = match self.pop() {
                        V::Int(n) => V::Char(char::from_u32(n as u32).unwrap_or('\0')),
                        v => v,
                    };
                    self.push(v);
                }
                Op::Inst(c) => {
                    let v = self.pop();
                    save!();
                    let b = tri!(self.is_a(&v, c));
                    test!(b);
                }
                Op::InstArr => {
                    let v = self.pop();
                    let b = matches!(v, V::Obj(h) if self.heap.get(h).cls == jc::Array);
                    self.push(V::Bool(b));
                }
                Op::Jmp(t) => {
                    if (t as usize) < pc {
                        save!();
                        self.step()?;
                    }
                    pc = t as usize;
                }
                Op::JmpF(t) | Op::JmpT(t) => {
                    let v = self.pop();
                    let b = if let V::Bool(b) = v {
                        b
                    } else {
                        save!();
                        tri!(self.bool(&v))
                    };
                    if b == matches!(op, Op::JmpT(_)) {
                        pc = t as usize;
                    }
                }
                Op::Iter(i) => {
                    let v = self.pop();
                    save!();
                    let v = tri!(self.iterable(v));
                    self.stack[f.base as usize + i as usize] = v;
                    self.stack[f.base as usize + i as usize + 1] = V::Int(0);
                }
                Op::Next(i, end) => {
                    let at = f.base as usize + i as usize;
                    let (V::Obj(h), V::Int(k)) = (&self.stack[at], &self.stack[at + 1]) else { unreachable!() };
                    let (h, k) = (*h, *k);
                    let v = match &self.heap.get(h).base {
                        Base::List(l) => l.get(k as usize).cloned(),
                        Base::Set(m, _) => m.at(k as usize).map(|(_, (k, _))| k.clone()),
                        _ => None,
                    };
                    match v {
                        Some(v) => {
                            self.stack[at + 1] = V::Int(k + 1);
                            self.push(v);
                        }
                        None => pc = end as usize,
                    }
                }
                Op::Switch(t) => {
                    let v = self.pop();
                    let (map, default) = &f.code.switches[t as usize];
                    let key = match v {
                        V::Enum(c, i) => Label::Name(self.prog.class(c).consts[i as usize]),
                        V::Int(n) => Label::Int(n),
                        V::Str(x) => Label::Str(x),
                        V::Char(c) => Label::Char(c),
                        _ => {
                            save!();
                            return Err(self.npe("switch"));
                        }
                    };
                    pc = *map.get(&key).unwrap_or(default) as usize;
                }
                Op::Throw => {
                    save!();
                    let v = self.pop();
                    if let V::Str(m) = &v {
                        return Err(self.fatal(m.to_string()));
                    }
                    return Err(Exc::Throw(v));
                }
                Op::Ret | Op::RetV => {
                    let v = if let Op::RetV = op { self.pop() } else { V::Null };
                    if !self.watch.is_empty() && self.watch.iter().any(|w| f.code.name.rsplit('.').next() == Some(w.str())) {
                        let at = f.base as usize;
                        let left: Vec<String> = self.stack[at..(at + 8).min(self.stack.len())].iter().map(|v| self.glance(v, 2)).collect();
                        eprintln!("{:w$}{} -> {}   leaving {}", "", f.code.name, self.glance(&v, 3), left.join(", "), w = self.frames.len() - 1);
                    }
                    self.stack.truncate(f.base as usize);
                    self.frames.pop();
                    if self.frames.len() == stop {
                        return Ok(v);
                    }
                    if !f.drop {
                        self.push(v);
                    }
                    reload!();
                }
            }
        }
    }

    pub fn gc(&mut self) {
        let stack = std::mem::take(&mut self.stack);
        let ev: Vec<V> = self.events.iter().flat_map(|e| e.args.iter().cloned()).chain(self.roots.iter().cloned()).collect();
        let kept = self.thought.iter().flat_map(|t| t.kept.iter().flatten().flat_map(|s| s.iter()));
        self.heap.collect(stack.iter().chain(&ev).chain(kept));
        if let Some(t) = &mut self.thought {
            t.base.get_or_insert(self.heap.live_after_gc);
        }
        self.stack = stack;
    }

    fn new_array(&mut self, sizes: &[usize], z: V) -> V {
        if sizes.len() == 1 {
            return self.array(vec![z; sizes[0]]);
        }
        let v = (0..sizes[0]).map(|_| self.new_array(&sizes[1..], z.clone())).collect();
        self.array(v)
    }
    fn list_len(&mut self, a: &V) -> R<usize> {
        match a {
            V::Obj(h) => match &self.heap.get(*h).base {
                Base::List(l) => Ok(l.len()),
                _ => Err(self.fatal("length of something that is not an array")),
            },
            _ => Err(self.npe("array length")),
        }
    }
    fn at(&mut self, a: &V, i: &V) -> R<V> {
        let (V::Obj(h), V::Int(i)) = (a, i) else { return Err(self.npe("array")) };
        if let Base::List(l) = &self.heap.get(*h).base {
            if let Some(v) = l.get(*i as usize) {
                return Ok(v.clone());
            }
        }
        Err(self.throw(jc::IndexOutOfBoundsException, format!("index {i}")))
    }
    /// Something a for-each loop can walk by position.
    fn iterable(&mut self, v: V) -> R<V> {
        if let V::Obj(h) = v {
            let o = self.heap.get(h);
            let own = self.prog.class(o.cls).vt.get(&s::iterator).is_some_and(|m| m.iter().any(|m| !m.is_abstract));
            if !own && matches!(o.base, Base::List(_) | Base::Set(_, false)) {
                jdk::settle(self, h);
                return Ok(v);
            }
            let items = jdk::items(self, &V::Obj(h))?;
            return Ok(self.list(items));
        }
        Err(self.npe("for-each"))
    }

    // plain values

    pub fn bool(&mut self, v: &V) -> R<bool> {
        match v {
            V::Bool(b) => Ok(*b),
            V::Null => Err(self.npe("condition")),
            v => Err(self.fatal(format!("{v:?} is not true or false"))),
        }
    }
    pub fn int(&mut self, v: &V) -> R<i32> {
        match v {
            V::Int(n) => Ok(*n),
            V::Long(n) => Ok(*n as i32),
            V::Dbl(n) => Ok(*n as i32),
            V::Char(c) => Ok(*c as i32),
            V::Null => Err(self.npe("number")),
            v => Err(self.fatal(format!("{v:?} is not a number"))),
        }
    }
    fn dbl(&mut self, v: &V) -> R<f64> {
        match v {
            V::Int(n) => Ok(*n as f64),
            V::Long(n) => Ok(*n as f64),
            V::Dbl(n) => Ok(*n),
            V::Char(c) => Ok(*c as u32 as f64),
            V::Null => Err(self.npe("number")),
            v => Err(self.fatal(format!("{v:?} is not a number"))),
        }
    }
    fn arith(&mut self, op: Op, a: V, b: V) -> R<V> {
        if let (V::Bool(x), V::Bool(y)) = (&a, &b) {
            return Ok(V::Bool(match op {
                Op::And => x & y,
                Op::Or => x | y,
                _ => x ^ y,
            }));
        }
        if matches!(a, V::Dbl(_)) || matches!(b, V::Dbl(_)) {
            let (x, y) = (self.dbl(&a)?, self.dbl(&b)?);
            return Ok(V::Dbl(match op {
                Op::Add => x + y,
                Op::Sub => x - y,
                Op::Mul => x * y,
                Op::Div => x / y,
                _ => x % y,
            }));
        }
        let long = matches!(a, V::Long(_)) || (matches!(b, V::Long(_)) && !matches!(op, Op::Shl | Op::Shr | Op::Ushr));
        let wide = |v: &V| match v {
            V::Int(n) => Some(*n as i64),
            V::Long(n) => Some(*n),
            V::Char(c) => Some(*c as i64),
            _ => None,
        };
        let (Some(x), Some(y)) = (wide(&a), wide(&b)) else { return Err(self.npe("arithmetic")) };
        if y == 0 && matches!(op, Op::Div | Op::Rem) {
            return Err(self.throw(jc::ArithmeticException, "/ by zero"));
        }
        if long {
            return Ok(V::Long(match op {
                Op::Add => x.wrapping_add(y),
                Op::Sub => x.wrapping_sub(y),
                Op::Mul => x.wrapping_mul(y),
                Op::Div => x.wrapping_div(y),
                Op::Rem => x.wrapping_rem(y),
                Op::Shl => x.wrapping_shl(y as u32),
                Op::Shr => x.wrapping_shr(y as u32),
                Op::Ushr => ((x as u64).wrapping_shr(y as u32)) as i64,
                Op::And => x & y,
                Op::Or => x | y,
                _ => x ^ y,
            }));
        }
        let (x, y) = (x as i32, y as i32);
        Ok(V::Int(match op {
            Op::Add => x.wrapping_add(y),
            Op::Sub => x.wrapping_sub(y),
            Op::Mul => x.wrapping_mul(y),
            Op::Div => x.wrapping_div(y),
            Op::Rem => x.wrapping_rem(y),
            Op::Shl => x.wrapping_shl(y as u32),
            Op::Shr => x.wrapping_shr(y as u32),
            Op::Ushr => ((x as u32).wrapping_shr(y as u32)) as i32,
            Op::And => x & y,
            Op::Or => x | y,
            _ => x ^ y,
        }))
    }

    /// `a.equals(b)`, or both null.
    pub fn eq(&mut self, a: &V, b: &V) -> R<bool> {
        if same(a, b) {
            return Ok(true);
        }
        let V::Obj(h) = a else { return Ok(false) };
        let o = self.heap.get(*h);
        if self.prog.class(o.cls).by_value {
            return self.call(a, s::equals, &[b.clone()]).map(|v| v.truthy());
        }
        if matches!(o.base, Base::None | Base::Sb(_) | Base::Iter(_)) && !matches!(o.cls, jc::Optional | jc::Entry | jc::SimpleEntry | jc::SimpleImmutableEntry) {
            return Ok(false);
        }
        Ok(self.key(a)? == self.key(b)?)
    }

    /// What a value is as a key in a map or set.
    pub fn key(&mut self, v: &V) -> R<K> {
        Ok(match v {
            V::Null => K::Null,
            V::Bool(b) => K::Bool(*b),
            V::Int(n) => K::Int(*n as i64),
            V::Long(n) => K::Int(*n),
            V::Dbl(n) => K::Int(n.to_bits() as i64),
            V::Char(c) => K::Int(*c as i64),
            V::Str(x) => K::Str(x.clone()),
            V::Id(n) => K::Id(*n),
            V::Enum(c, i) => K::Enum(*c, *i),
            V::Class(c) => K::Cls(*c),
            V::Fun(f) => K::Int(Arc::as_ptr(f) as i64),
            V::Obj(h) => {
                let o = self.heap.get(*h);
                let k = self.prog.class(o.cls);
                if k.by_value && self.prog.is_a(o.cls, self.prog.player()) {
                    // The one kind of thing whose `equals` looks at an id instead of what it holds.
                    let id = self.call_str(v, "getId", &[])?;
                    return Ok(K::Struct([K::Cls(k.id), self.key(&id)?].into()));
                }
                if k.by_value {
                    // Lazily computed or derived fields are left out: only plain ones identify it.
                    let f = o.f.to_vec();
                    let mut out = vec![K::Cls(o.cls)];
                    for x in f.iter() {
                        out.push(match x {
                            V::Obj(h) => {
                                let c = self.heap.get(*h).cls;
                                if self.prog.class(c).by_value || self.prog.class(c).decl.is_none() {
                                    self.key(x)?
                                } else {
                                    K::Null
                                }
                            }
                            V::Fun(_) => K::Null,
                            x => self.key(x)?,
                        });
                    }
                    return Ok(K::Struct(out.into()));
                }
                match &o.base {
                    Base::List(l) if o.cls != jc::Array => {
                        let l = l.to_vec();
                        let mut out = vec![];
                        for x in &l {
                            out.push(self.key(x)?);
                        }
                        K::Struct(out.into())
                    }
                    Base::Set(m, _) => {
                        let mut out: Vec<K> = m.keys().cloned().collect();
                        out.sort();
                        K::Struct(out.into())
                    }
                    Base::Map(m, _) => {
                        let vs: Vec<(K, V)> = m.iter().map(|(k, v)| (k.clone(), v.1.clone())).collect();
                        let mut out = vec![];
                        for (k, v) in vs {
                            out.push(K::Struct([k, self.key(&v)?].into()));
                        }
                        out.sort();
                        K::Struct(out.into())
                    }
                    Base::None if matches!(o.cls, jc::Optional | jc::Entry | jc::SimpleEntry | jc::SimpleImmutableEntry) => {
                        let f = o.f.to_vec();
                        let mut out = vec![];
                        for x in f.iter().take(2) {
                            out.push(self.key(x)?);
                        }
                        K::Struct(out.into())
                    }
                    _ => K::Obj(h.0),
                }
            }
        })
    }

    /// `String.valueOf(v)`
    pub fn str(&mut self, v: &V) -> R<String> {
        Ok(match v {
            V::Null => "null".into(),
            V::Bool(b) => b.to_string(),
            V::Int(n) => n.to_string(),
            V::Long(n) => n.to_string(),
            V::Dbl(n) if n.fract() == 0.0 && n.abs() < 1e7 => format!("{n:.1}"),
            V::Dbl(n) => n.to_string(),
            V::Char(c) => c.to_string(),
            V::Str(x) => x.to_string(),
            V::Id(n) => self.id_text(*n),
            V::Class(c) => format!("class {}", self.prog.name(*c)),
            V::Fun(_) => "lambda".into(),
            v => match self.call(v, s::toString, &[])? {
                V::Str(x) => x.to_string(),
                V::Null => "null".into(),
                v => format!("{v:?}"),
            },
        })
    }

    /// Natural order, as `Comparable` gives it.
    pub fn cmp(&mut self, a: &V, b: &V) -> R<Ordering> {
        Ok(match (a, b) {
            (V::Str(a), V::Str(b)) => a.cmp(b),
            (V::Bool(a), V::Bool(b)) => a.cmp(b),
            (V::Id(a), V::Id(b)) => a.cmp(b),
            (V::Char(a), V::Char(b)) => a.cmp(b),
            (V::Enum(_, a), V::Enum(_, b)) => a.cmp(b),
            (V::Int(a), V::Int(b)) => a.cmp(b),
            (V::Obj(_), _) => {
                let v = self.call(a, s::compareTo, &[b.clone()])?;
                self.int(&v)?.cmp(&0)
            }
            (V::Null, _) | (_, V::Null) => return Err(self.npe("comparing")),
            _ => self.dbl(a)?.partial_cmp(&self.dbl(b)?).unwrap_or(Ordering::Equal),
        })
    }
}

/// Ids written out in the source, which are not ours to number.
static FIXED: std::sync::RwLock<Vec<String>> = std::sync::RwLock::new(vec![]);
const FIXED_BIT: u32 = 1 << 31;
/// Ids made from text rather than handed out.
const NAMED_BIT: u32 = 1 << 30;

/// Ids of what is made for a view, which the game itself never sees.
const LOOK_BIT: u32 = 1 << 29;
/// A stable text form for an id that lives only within one game.
pub fn uuid_text(n: u32) -> String {
    if n & FIXED_BIT != 0 {
        return FIXED.read().unwrap()[(n & !FIXED_BIT) as usize].clone();
    }
    format!("{:08x}{TAIL}", n.wrapping_mul(SPREAD))
}
/// Spreads counted ids out, since XMage's log names objects by their first three digits.
const SPREAD: u32 = 0x9E37_79B1;
const UNSPREAD: u32 = {
    let mut x = SPREAD;
    let mut i = 0;
    while i < 5 {
        x = x.wrapping_mul(2u32.wrapping_sub(SPREAD.wrapping_mul(x)));
        i += 1;
    }
    x
};
const TAIL: &str = "-c0de-4000-8000-000000000000";
pub fn uuid_parse(s: &str) -> Option<u32> {
    if let Some(n) = s.strip_suffix(TAIL) {
        return u32::from_str_radix(n, 16).ok().map(|n| n.wrapping_mul(UNSPREAD));
    }
    if s.len() != 36 || s.bytes().filter(|b| *b == b'-').count() != 4 {
        return None;
    }
    let mut t = FIXED.write().unwrap();
    let i = t.iter().position(|x| x == s).unwrap_or_else(|| {
        t.push(s.to_string());
        t.len() - 1
    });
    Some(i as u32 | FIXED_BIT)
}
pub fn uuid_named(bytes: &[u8]) -> u32 {
    use std::hash::BuildHasher;
    rustc_hash::FxBuildHasher.hash_one(bytes) as u32 & (NAMED_BIT - 1) | NAMED_BIT
}

/// An id as those outside a game see it, and back.
pub fn id_text(n: u32, secret: u64) -> String {
    if secret == 0 { uuid_text(n) } else { hide(n, secret) }
}
pub fn id_parse(s: &str, secret: u64) -> Option<u32> {
    if secret == 0 { uuid_parse(s) } else { unhide(s, secret) }
}

/// The two halves of an id mixed with a secret, four times over, each half 61 bits.
fn mix(secret: u64, round: u8, half: u64) -> u64 {
    use std::hash::Hasher;
    let mut h = std::hash::DefaultHasher::new();
    h.write_u64(secret);
    h.write_u8(round);
    h.write_u64(half);
    h.finish() & HALF
}
const HALF: u64 = (1 << 61) - 1;
fn hide(n: u32, secret: u64) -> String {
    let (mut a, mut b) = (0u64, n as u64);
    for i in 0..4 {
        (a, b) = (b, a ^ mix(secret, i, b));
    }
    let x = (a as u128) << 61 | b as u128;
    // The usual shape of a random UUID: version 4, variant 1.
    let cut = |from: u32, bits: u32| (x >> from) as u64 & ((1u64 << bits) - 1);
    format!("{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}", cut(90, 32), cut(74, 16), cut(62, 12), cut(48, 14) | 0x8000, cut(0, 48))
}
fn unhide(s: &str, secret: u64) -> Option<u32> {
    let p: Vec<&str> = s.split('-').collect();
    if s.len() != 36 || p.len() != 5 || !p[2].starts_with('4') {
        return None;
    }
    let hex = |s: &str| u64::from_str_radix(s, 16).ok();
    let x = (hex(p[0])? as u128) << 90 | (hex(p[1])? as u128) << 74 | (hex(&p[2][1..])? as u128) << 62 | ((hex(p[3])? & 0x3FFF) as u128) << 48 | hex(p[4])? as u128;
    let (mut a, mut b) = ((x >> 61) as u64 & HALF, x as u64 & HALF);
    for i in (0..4).rev() {
        (a, b) = (b ^ mix(secret, i, a), a);
    }
    if a == 0 { u32::try_from(b).ok() } else { None }
}

fn num(v: &V) -> bool {
    matches!(v, V::Int(_) | V::Long(_) | V::Dbl(_) | V::Char(_))
}

/// `a == b`. Strings and ids compare by content, which is what code comparing them means.
pub fn same(a: &V, b: &V) -> bool {
    match (a, b) {
        (V::Null, V::Null) => true,
        (V::Bool(a), V::Bool(b)) => a == b,
        (V::Int(a), V::Int(b)) => a == b,
        (V::Str(a), V::Str(b)) => a == b,
        (V::Id(a), V::Id(b)) => a == b,
        (V::Enum(a, i), V::Enum(b, j)) => a == b && i == j,
        (V::Obj(a), V::Obj(b)) => a == b,
        (V::Class(a), V::Class(b)) => a == b,
        (V::Char(a), V::Char(b)) => a == b,
        (V::Fun(a), V::Fun(b)) => Arc::ptr_eq(a, b),
        _ if num(a) && num(b) => {
            let f = |v: &V| match v {
                V::Int(n) => *n as f64,
                V::Long(n) => *n as f64,
                V::Dbl(n) => *n,
                V::Char(c) => *c as u32 as f64,
                _ => 0.0,
            };
            f(a) == f(b)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_read_back() {
        for n in [1, 2, 77, 4096, 123_456, NAMED_BIT | 5] {
            assert_eq!(uuid_parse(&uuid_text(n)), Some(n));
        }
        let fixed = "12345678-1234-1234-1234-123456789abc";
        assert_eq!(uuid_text(uuid_parse(fixed).unwrap()), fixed);
        assert_ne!(uuid_text(1)[..3], uuid_text(2)[..3]);
        assert_eq!(uuid_parse("not an id"), None);
    }

    #[test]
    fn a_move_that_was_taken_back_does_not_swallow_what_the_next_one_tells() {
        let dir = std::env::temp_dir().join(format!("java-Asks-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("t")).unwrap();
        let java = "package t;
            import java.util.*;
            public class Asks {
                void tell(String kind, String text) {}
                int answer() { return 0; }
                int ask(String text) { tell(\"ask\", text); return answer(); }
                int go() {
                    ask(\"first\");
                    Arrays.asList(\"one\", \"two\").forEach(x -> {
                        int n = ask(x);
                        tell(\"log\", x + \" is \" + n);
                        if (n < 0) {
                            tell(\"log\", \"which\");
                            tell(\"log\", \"cannot be\");
                            throw new IllegalStateException(\"no\");
                        }
                    });
                    return 7;
                }
            }";
        std::fs::write(dir.join("t/Asks.java"), java).unwrap();
        let mut prog = Program::new(&[dir.clone()]);
        let natives = &mut Arc::get_mut(&mut prog).unwrap().natives;
        natives.insert((intern("t.Asks"), intern("tell")), |vm, _, a| {
            let kind = intern(&vm.str(&a[0])?);
            vm.emit(kind, vec![a[1].clone()]).map(|_| V::Null)
        });
        natives.insert((intern("t.Asks"), intern("answer")), |vm, _, _| match vm.take_answer()? {
            Answer::Int(n) => Ok(V::Int(n)),
            _ => Err(vm.fatal("not a number")),
        });
        let mut vm = Vm::new(prog);
        let c = vm.prog.find_str("t.Asks").unwrap();
        let it = vm.construct(c, &[]).unwrap_or_else(|e| panic!("{}", vm.describe(&e)));
        vm.roots.push(it.clone());
        let news = |vm: &mut Vm| vm.news().into_iter().map(|e| vm.str(&e.args[0]).unwrap().to_string()).collect::<Vec<_>>();
        assert!(matches!(vm.start(&it, intern("go"), &[]), Out::Ask) && vm.was_clean);
        assert_eq!(news(&mut vm), ["first"]);
        // From here on it asks in the middle of what a list does, which has to begin again for each answer.
        assert!(matches!(vm.answer(Answer::Int(1)), Out::Ask) && !vm.was_clean);
        assert_eq!(news(&mut vm), ["one"]);
        for (n, late, then) in [(2, false, &["one is 2", "two"][..]), (3, true, &["two is 3"])] {
            // One answer that comes to nothing, with more to tell than the next or with nothing at all.
            let out = if late { vm.late(Answer::Int(n)) } else { vm.answer(Answer::Int(-1)) };
            assert!(matches!(out, Out::Fail(_)));
            assert_eq!(news(&mut vm).len(), if late { 0 } else { 3 });
            assert!(matches!(vm.retreat(), Out::Ask) && news(&mut vm).is_empty());
            let out = vm.answer(Answer::Int(n));
            assert_eq!((matches!(out, Out::Done(V::Int(7))), &news(&mut vm)[..]), (late, &then.iter().map(|x| x.to_string()).collect::<Vec<_>>()[..]));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_class_in_the_file_of_another_is_found_and_the_package_is_searched_once() {
        let dir = std::env::temp_dir().join(format!("java-Strays-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("t")).unwrap();
        for (name, java) in [
            ("A", "public class A {}\nclass Twice { int n() { return 3; } }"), ("B", "public class B {}\nclass Twice { int n() { return 4; } }"), ("C", "public class C {}\nclass Second { int n() { return 2; } }"),
            ("Uses", "public class Uses { int second() { return new Second().n(); } int twice() { return new Twice().n(); } }"),
        ] {
            std::fs::write(dir.join(format!("t/{name}.java")), format!("package t;\n{java}")).unwrap();
        }
        let prog = Program::new(&[dir.clone()]);
        let stray = |name: &str| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| prog.stray(intern("t"), intern(name))));
        // While one of the files cannot be read, nobody knows what is in the package.
        std::fs::rename(dir.join("t/B.java"), dir.join("B")).unwrap();
        assert!(stray("Second").unwrap_err().is::<crate::disk::Unread>());
        std::fs::rename(dir.join("B"), dir.join("t/B.java")).unwrap();
        assert!(stray("Third").unwrap().is_none());
        // It is known from then on, without that file as well. The first is taken of two with one name.
        std::fs::remove_file(dir.join("t/B.java")).unwrap();
        assert!(stray("Fourth").unwrap().is_none());
        let mut vm = Vm::new(prog.clone());
        let c = vm.prog.find_str("t.Uses").unwrap();
        let it = vm.construct(c, &[]).unwrap_or_else(|e| panic!("{}", vm.describe(&e)));
        for (method, n) in [("second", 2), ("twice", 3)] {
            assert!(matches!(vm.call_str(&it, method, &[]), Ok(V::Int(x)) if x == n), "{method}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_method_reference_goes_to_the_plainer_of_two_interfaces() {
        let dir = std::env::temp_dir().join(format!("java-Refs-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("t")).unwrap();
        for (name, java) in [
            ("Wide", "public interface Wide<T> { boolean test(T it, int n); }"), ("Pair", "public class Pair<T> { }"), ("Narrow", "public interface Narrow<T> extends Wide<Pair<T>> { }"),
            // The nearest comes first where there is nothing else to tell them apart.
            ("Up", "public class Up { int add(Wide<String> w) { return 1; } }"), ("Down", "public class Down extends Up { int add(Narrow n) { return 2; } }"),
            ("One", "public class One implements Narrow<String> { public boolean test(Pair<String> it, int n) { return true; } }"),
            ("Uses", "public class Uses { static boolean check(String s, int n) { return true; } int ref() { return new Down().add(Uses::check); } int one() { return new Down().add(new One()); } }"),
        ] {
            std::fs::write(dir.join(format!("t/{name}.java")), format!("package t; {java}")).unwrap();
        }
        let mut vm = Vm::new(Program::new(&[dir.clone()]));
        let c = vm.prog.find_str("t.Uses").unwrap();
        let it = vm.construct(c, &[]).unwrap_or_else(|e| panic!("{}", vm.describe(&e)));
        for (method, n) in [("ref", 1), ("one", 2)] {
            assert!(matches!(vm.call_str(&it, method, &[]), Ok(V::Int(x)) if x == n), "{method}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn an_engine_does_not_start_without_a_part_of_the_cards() {
        let dir = std::env::temp_dir().join(format!("java-Part-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("t")).unwrap();
        std::fs::write(dir.join("t/A.java"), "package t; public class A {}").unwrap();
        let start = || std::panic::catch_unwind(|| Program::new(&[dir.clone()]).find_str("t.A").is_some());
        assert!(start().unwrap());
        // Nobody can tell what this is, as with a directory on a disk that is failing.
        std::os::unix::fs::symlink("more", dir.join("more")).unwrap();
        assert!(start().unwrap_err().is::<crate::disk::Unread>());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nothing_is_kept_of_what_needs_a_file_that_cannot_be_read_just_now() {
        let dir = std::env::temp_dir().join(format!("java-Reads-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("t")).unwrap();
        for (name, java) in [
            ("Up", "public class Up { int five() { return 5; } }"), ("Down", "public class Down extends Up {}"), ("Later", "public class Later { int six() { return 6; } }"),
            ("Uses", "public class Uses { int up() { return new Down().five(); } int later() { return new Later().six(); } }"),
        ] {
            std::fs::write(dir.join(format!("t/{name}.java")), format!("package t; {java}")).unwrap();
        }
        let prog = Program::new(&[dir.clone()]);
        let call = |method: &str| {
            let mut vm = Vm::new(prog.clone());
            let c = vm.prog.find_str("t.Uses").unwrap();
            let it = vm.construct(c, &[]).unwrap_or_else(|e| panic!("{}", vm.describe(&e)));
            vm.call_str(&it, method, &[]).map_err(|e| vm.describe(&e))
        };
        // One is needed to link a class and the other to compile a method. First there is no such file
        // any more, and then something else has its name.
        for (file, method, n) in [("Up", "up", 5), ("Later", "later", 6)] {
            let (path, away) = (dir.join(format!("t/{file}.java")), dir.join(file));
            std::fs::rename(&path, &away).unwrap();
            for there in [false, true] {
                if there {
                    std::fs::create_dir(&path).unwrap();
                }
                let down = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(call(method))));
                assert!(down.unwrap_err().is::<crate::disk::Unread>());
            }
            std::fs::remove_dir(&path).unwrap();
            std::fs::rename(&away, &path).unwrap();
            assert!(matches!(call(method), Ok(V::Int(x)) if x == n));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_came_to_an_end_before_may_take_more_room() {
        let dir = std::env::temp_dir().join(format!("java-Piles-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("t")).unwrap();
        let java = "package t;
            import java.util.*;
            public class Piles {
                int go() {
                    List<Object> all = new ArrayList<>();
                    for (int i = 0; i < 200000; i++) all.add(new Object());
                    return all.size();
                }
                int onAndOn() {
                    List<Object> all = new ArrayList<>();
                    while (true) all.add(new Object());
                }
            }";
        std::fs::write(dir.join("t/Piles.java"), java).unwrap();
        let mut vm = Vm::new(Program::new(&[dir.clone()]));
        let c = vm.prog.find_str("t.Piles").unwrap();
        let it = vm.construct(c, &[]).unwrap_or_else(|e| panic!("{}", vm.describe(&e)));
        vm.roots.push(it.clone());
        for (what, room, sure, ends) in [("go", 100_000, false, false), ("go", 100_000, true, true), ("go", 500_000, false, true), ("onAndOn", 100_000, false, false), ("onAndOn", 100_000, true, false)] {
            (vm.room, vm.sure) = (room, sure);
            // So that a limit that is not kept fails the test, and does not fill the machine.
            vm.deadline = Some(std::time::Instant::now() + std::time::Duration::from_secs(5));
            let out = vm.start(&it, intern(what), &[]);
            assert!(match &out { Out::Done(V::Int(200_000)) => ends, Out::Fail(Exc::Late(e)) => !ends && e.starts_with("out of memory"), _ => false }, "{what} {room} {sure}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn running_out_is_not_taken_for_having_thought_enough() {
        let mut vm = Vm::new(Program::new(&[]));
        vm.think = 1000;
        let thinks = |vm: &mut Vm, e: Exc| vm.thinking(|vm| { vm.ops += 2000; Err(e) });
        assert!(matches!(thinks(&mut vm, Exc::Throw(V::Null)), (Ok(V::Null), true)));
        assert!(matches!(thinks(&mut vm, Exc::Late("out of memory".into())), (Err(Exc::Late(_)), false)));
        assert!(matches!(thinks(&mut vm, Exc::Fatal("broken".into())), (Err(Exc::Fatal(_)), false)));
    }

    #[test]
    fn classes_keep_what_they_did_when_a_thought_is_broken_off() {
        let dir = std::env::temp_dir().join(format!("java-Thinks-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("t")).unwrap();
        let whole = "package t;
            import java.util.*;
            public class Whole {
                static List<String> words = new ArrayList<>();
                static { for (int i = 0; i < 5000; i++) words.add(\"swamp\"); }
            }";
        let thinks = "package t;
            import java.util.*;
            import java.util.concurrent.*;
            public class Thinks {
                static List<String> words = new ArrayList<>(Arrays.asList(\"swamp\"));
                void spin(int n) { for (int i = 0; i < n; i++) make(); }
                Object make() { return new Object(); }
                int deep(int n) { return deep(n + 1) + 1; }
                void other() { words = new ArrayList<>(Arrays.asList(\"island\")); }
                void think(String how) {
                    switch (how) {
                        case \"starts a class\":
                            Whole.words.size();
                            break;
                        case \"puts it back\":
                            List<String> before = words;
                            other();
                            try { make(); } finally { spin(5000); words = before; }
                            break;
                        case \"is swept meanwhile\":
                            other();
                            spin(50000);
                            break;
                        case \"takes much room\":
                            other();
                            List<Object> all = new ArrayList<>();
                            for (int i = 0; i < 50000; i++) all.add(make());
                            break;
                        case \"goes too deep\":
                            other();
                            deep(0);
                            break;
                        case \"goes on\":
                            other();
                            try { spin(5000); } catch (Exception e) {}
                            break;
                        default:
                            other();
                    }
                }
                String go(String how) throws Exception {
                    FutureTask<Integer> task = new FutureTask<>(() -> { think(how); return 1; });
                    task.run();
                    try { task.get(); } catch (TimeoutException | ExecutionException e) {}
                    return words + \" \" + Whole.words.size();
                }
            }";
        std::fs::write(dir.join("t/Whole.java"), whole).unwrap();
        std::fs::write(dir.join("t/Thinks.java"), thinks).unwrap();
        let prog = Program::new(&[dir.clone()]);
        // How many steps there are for it, and how much room.
        for (how, think, room, word) in [
            ("starts a class", 1000, 1_000_000, "swamp"),
            ("puts it back", 1000, 1_000_000, "swamp"),
            ("is swept meanwhile", 60_000, 8000, "swamp"),
            ("takes much room", 1_000_000, 8000, "swamp"),
            ("goes too deep", 1_000_000, 1_000_000, "swamp"),
            ("goes on", 1000, 1_000_000, "swamp"),
            // One that comes to its end may leave something, such as what it has looked up.
            ("ends", 1000, 1_000_000, "island"),
        ] {
            let mut vm = Vm::new(prog.clone());
            let c = vm.prog.find_str("t.Thinks").unwrap();
            let it = vm.construct(c, &[]).unwrap_or_else(|e| panic!("{}", vm.describe(&e)));
            vm.roots.push(it.clone());
            (vm.think, vm.room) = (think, room);
            match vm.start(&it, intern("go"), &[V::str(how)]) {
                Out::Done(V::Str(x)) => assert_eq!(*x, format!("[{word}] 5000"), "{how}"),
                Out::Fail(e) => panic!("{how}: {}", vm.describe(&e)),
                _ => panic!("{how}"),
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_list_of_all_sets_is_whole_though_a_thought_is_broken_off_over_it() {
        let dir = std::env::temp_dir().join(format!("java-Sets-{}", std::process::id()));
        let write = |class: &str, text: &str| {
            let to = dir.join(class);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, text).unwrap();
        };
        write("mage/cards/Sets.java", "package mage.cards;
            import java.util.*;
            public class Sets extends HashMap<String, ExpansionSet> {
                private static final Sets instance = new Sets();
                public static Sets getInstance() { return instance; }
                public static void begin() {}
            }");
        write("mage/cards/ExpansionSet.java", "package mage.cards;
            public class ExpansionSet {
                public ExpansionSet(String name, String code, Object date, Object type) {}
                public static Object buildDate(int year, int month, int day) { return null; }
            }");
        write("mage/constants/SetType.java", "package mage.constants; public enum SetType { EXPANSION; }");
        for name in ["One", "Two"] {
            write(&format!("mage/sets/{name}.java"), &format!("package mage.sets;
                import mage.cards.ExpansionSet;
                import mage.constants.SetType;
                public class {name} extends ExpansionSet {{
                    private static final {name} instance = new {name}();
                    public static {name} getInstance() {{ for (int i = 0; i < 1000; i++) make(); return instance; }}
                    static Object make() {{ return new Object(); }}
                    private {name}() {{ super(\"{name}\", \"{name}\", ExpansionSet.buildDate(2026, 1, 1), SetType.EXPANSION); }}
                }}"));
        }
        write("t/Asks.java", "package t;
            import java.util.concurrent.*;
            import mage.cards.Sets;
            public class Asks {
                // How many there are, and ten more if the thought was broken off.
                int go() throws Exception {
                    // A class that is not used before the thought is taken back as a whole.
                    Sets.begin();
                    FutureTask<Integer> task = new FutureTask<>(() -> Sets.getInstance().size());
                    task.run();
                    try { return task.get(); } catch (TimeoutException | ExecutionException e) { return Sets.getInstance().size() + 10; }
                }
            }");
        let prog = Program::new(&[dir.clone()]);
        // Each set takes some 3000 steps. It is broken off over the first, over the second, and not at all.
        for (think, size) in [(1000, 12), (3000, 12), (100_000, 2)] {
            let mut vm = Vm::new(prog.clone());
            let c = vm.prog.find_str("t.Asks").unwrap();
            let it = vm.construct(c, &[]).unwrap_or_else(|e| panic!("{}", vm.describe(&e)));
            vm.roots.push(it.clone());
            vm.think = think;
            match vm.start(&it, intern("go"), &[]) {
                Out::Done(V::Int(x)) => assert_eq!(x, size, "{think}"),
                Out::Fail(e) => panic!("{think}: {}", vm.describe(&e)),
                _ => panic!("{think}"),
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_look_has_a_time_of_its_own() {
        use std::time::{Duration, Instant};
        let mut vm = Vm::new(Program::new(&[]));
        // The last move had until now.
        let was = Some(Instant::now());
        vm.deadline = was;
        let mut seen = vec![];
        for limit in [None, Some(Duration::from_secs(60))] {
            let r = vm.look_for(limit, |vm| {
                seen.push(vm.deadline.map(|d| d > Instant::now() + Duration::from_secs(30)));
                Ok(V::Null)
            });
            assert!(r.is_ok() && vm.deadline == was);
        }
        assert_eq!(seen, [None, Some(true)]);
    }

    #[test]
    fn what_is_done_besides_a_move_does_not_take_its_time() {
        use std::time::{Duration, Instant};
        let mut vm = Vm::new(Program::new(&[]));
        let (long, nap) = (Duration::from_secs(1000), Duration::from_millis(20));
        // Without a limit there is none for this either.
        assert!(vm.besides(|vm| vm.deadline.is_none()) && vm.deadline.is_none());
        let end = Instant::now() + long;
        (vm.deadline, vm.besides_left) = (Some(end), long);
        for most in [long / 2, (long - nap) / 2] {
            let left = vm.besides(|vm| {
                std::thread::sleep(nap);
                vm.deadline.unwrap() - Instant::now()
            });
            assert!(left <= most - nap && left > most / 2, "{left:?}");
        }
        assert!(vm.deadline.unwrap() >= end + nap * 2 && vm.besides_left <= long - nap * 2);
        // What it takes beyond that is the move's own time after all.
        (vm.deadline, vm.besides_left) = (Some(end), nap / 2);
        for _ in 0..2 {
            vm.besides(|_| std::thread::sleep(nap));
            assert_eq!((vm.deadline.unwrap() - end, vm.besides_left), (nap / 2, Duration::ZERO));
        }
    }

    #[test]
    fn hidden_ids_read_back_with_their_secret_only() {
        let mut seen = std::collections::HashSet::new();
        for n in [0, 1, 2, 77, 123_456, NAMED_BIT | 5, u32::MAX] {
            let t = hide(n, 42);
            assert_eq!((t.len(), &t[14..15]), (36, "4"));
            assert!("89ab".contains(&t[19..20]), "{t}");
            assert_eq!(unhide(&t, 42), Some(n));
            assert_eq!(unhide(&t, 43), None);
            assert!(seen.insert(t));
        }
        assert_eq!(unhide("6f1c2f4e-3a77-4a34-9a0c-0d9a6f0d3c11", 42), None);
        assert_eq!(unhide("not an id", 42), None);
    }
}
