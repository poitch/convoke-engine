//! Runs XMage's own tests: JUnit classes that set up a board, play a few turns by script and check
//! what came of it.
use crate::flags;
use crate::java::ast::{m, Kind};
use crate::java::sym::{intern, Sym};
use crate::vm::program::Program;
use crate::vm::run::{Exc, Out, Vm};
use crate::vm::value::{Cls, V};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Case {
    pub class: Cls,
    pub name: Sym,
    /// The exception it should end with.
    pub expects: Option<Sym>,
    pub ignored: bool,
}
impl Case {
    pub fn title(&self, p: &Program) -> String {
        format!("{}.{}", p.name(self.class).str().trim_start_matches("org.mage.test."), self.name)
    }
}

#[derive(Clone, Debug)]
pub struct Outcome {
    /// Nothing if it passed; otherwise the reason, then where.
    pub failed: Option<String>,
    /// Its time was up, so it might pass with more.
    pub late: bool,
    pub time: Duration,
}

/// A class and its ancestors, nearest first.
fn line(p: &Program, c: Cls) -> Vec<Cls> {
    let mut out = vec![c];
    while let Some(s) = p.class(*out.last().unwrap()).sup {
        out.push(s);
    }
    out
}
/// Methods with an annotation, as `(name, its argument)`.
fn marked(p: &Program, c: Cls, mark: &str) -> Vec<(Sym, Option<Sym>)> {
    let Some(d) = &p.class(c).decl else { return vec![] };
    d.methods.iter().filter_map(|x| x.marks.iter().find(|k| k.0.str() == mark).map(|k| (x.name, k.1))).collect()
}

/// The tests in every file of them, and the files that could not be read.
pub fn cases(p: &Program, wanted: impl Fn(&str) -> bool) -> (Vec<Case>, Vec<String>) {
    let mut files: Vec<Sym> = p.source_files().map(|f| *f.0).filter(|f| f.str().starts_with("org.mage.test.") || f.str().starts_with("convoke.test.")).collect();
    files.sort_by_key(|f| f.str());
    let (mut out, mut unread) = (vec![], vec![]);
    for f in files {
        let short = f.str().trim_start_matches("org.mage.test.");
        let Some(c) = p.find(f) else {
            if wanted(short) {
                unread.push(short.into());
            }
            continue;
        };
        let k = p.class(c);
        if k.kind != Kind::Class || k.decl.as_ref().is_none_or(|d| d.mods & m::ABSTRACT != 0) {
            continue;
        }
        // On a class it is only about that one, and not about those that extend it.
        let off = k.decl.as_ref().is_some_and(|d| d.marks.contains(&intern("Ignore")));
        let mut seen: Vec<Sym> = vec![];
        for a in line(p, c) {
            let ignored = marked(p, a, "Ignore");
            for (name, expects) in marked(p, a, "Test") {
                if !seen.contains(&name) && wanted(&format!("{short}.{name}")) {
                    out.push(Case { class: c, name, expects, ignored: off || ignored.iter().any(|i| i.0 == name) });
                }
                seen.push(name);
            }
        }
    }
    (out, unread)
}
/// The methods to be run before each test, or after it, by how far up they are. One that is overridden is run
/// once, as whoever overrides it has it.
fn around(p: &Program, c: Cls, mark: &str) -> Vec<(usize, Sym)> {
    let mut out: Vec<(usize, Sym)> = vec![];
    for (up, c) in line(p, c).into_iter().enumerate() {
        for (name, _) in marked(p, c, mark) {
            if !out.iter().any(|x| x.1 == name) {
                out.push((up, name));
            }
        }
    }
    out
}

/// Tests of what XMage has and this does not: files, tournaments, drafts, its database, its own web
/// page of a log. They are run, and counted apart when they fail.
pub fn not_ours(title: &str) -> Option<&'static str> {
    const THEIRS: &[(&str, &str)] = &[
        ("decks.importer.", "reading deck files"),
        ("decks.exporter.", "writing deck files"),
        ("serverside.cheats.", "reading cheat files"),
        ("serverside.tournament.", "tournaments"),
        ("serverside.draft.", "drafts"),
        ("serverside.performance.SerializationTest.", "saving Java objects"),
        ("serverside.DatabaseCompatibleTest.", "XMage's database"),
        ("serverside.deck.DeckAutoLandsTest.", "XMage's database"),
        ("serverside.deck.BotDeckBuildTest.", "rating cards for drafts"),
        ("utils.ZipFilesReadWriteTest.", "zip files"),
        ("utils.JsonGsonTest.", "reading JSON"),
        ("serverside.PlayerViewPrivacyTest.", "saving Java objects"),
        ("cards.abilities.oneshot.library.PutToLibraryTest.testSeededRandomLibraryPlacement", "Java's own random numbers"),
        ("utils.CardHintsTest.", "showing a log as a web page"),
    ];
    THEIRS.iter().find(|x| title.starts_with(x.0)).map(|x| x.1)
}

/// Runs one test in a game of its own.
pub fn run(p: &Arc<Program>, case: &Case, until: Instant) -> Outcome {
    let start = Instant::now();
    let mut vm = Vm::new(p.clone());
    vm.room = 4_000_000;
    vm.deadline = Some(until);
    let echo = flags::talk().unwrap_or_default().log;
    // XMage's own tests go past many an error that it only logs. Ours log none.
    let ours = case.title(p).starts_with("convoke.");
    let mut logged = None;
    // What the test ended without, if it should have ended with an exception.
    let mut go = |vm: &mut Vm| -> Result<Option<Sym>, Exc> {
        let it = vm.construct(case.class, &[])?;
        vm.roots.push(it.clone());
        let (mut before, after) = (around(p, case.class, "Before"), around(p, case.class, "After"));
        before.sort_by_key(|x| std::cmp::Reverse(x.0));
        let steps = before.iter().map(|x| (x.1, None)).chain([(case.name, case.expects)]).chain(after.iter().map(|x| (x.1, None)));
        let mut without = None;
        for (name, expects) in steps {
            let r = vm.start(&it, name, &[]);
            let news = vm.news();
            if echo {
                for l in crate::autopilot::lines(vm, &news) {
                    println!("    {l}");
                }
            }
            if ours && logged.is_none() {
                logged = news.iter().filter(|e| e.kind == intern("log")).find_map(|e| match &e.args[..] {
                    [V::Str(kind), V::Str(text)] if &**kind == "error" || &**kind == "fatal" => Some(format!("logged an error: {text}")),
                    _ => None,
                });
            }
            match r {
                Out::Done(_) => without = without.or(expects),
                // Only from the test itself, and not from what is done before and after it.
                Out::Fail(Exc::Throw(e)) if expects.and_then(|x| p.find(x)).is_some_and(|c| vm.is_a(&e, c).unwrap_or(false)) => {}
                Out::Ask => return Err(vm.fatal("asked a person")),
                Out::Fail(e) => return Err(e),
            }
        }
        Ok(without)
    };
    let r = go(&mut vm);
    let late = matches!(r, Err(Exc::Late(_))) && Instant::now() > until;
    let failed = match r {
        Ok(None) => logged,
        Ok(Some(x)) => Some(format!("ended without the {x} it should")),
        Err(e) => Some(vm.describe(&e)),
    };
    Outcome { failed, late, time: start.elapsed() }
}
