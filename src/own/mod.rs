//! Our own card definitions. A tool writes them from XMage's Java (`convert`), and until the rules are in
//! Rust the engine turns them back into Java to play them. `cards/words.txt` has the words they are written
//! in, each with the Java it stands for, and both directions go by that one table.
pub mod bound;
pub mod card;
pub mod java;
pub mod lib;
pub mod propose;
pub mod read;
pub mod same;
pub mod text;
pub mod tool;
pub mod tree;
pub mod words;
#[cfg(test)]
mod tests;

use crate::disk;
use crate::java::sym::{intern, Sym};
use rustc_hash::FxHashMap;
use std::borrow::Cow;
use std::path::Path;

/// Definitions by the name of XMage's class for the card.
pub type Definitions = FxHashMap<Sym, Cow<'static, str>>;

/// The ones that are built in, or those in the directory OWN_CARDS names. If that is empty, all cards are
/// played from XMage's Java.
pub fn definitions() -> Definitions {
    let mut all = as_written();
    for c in stale(&all) {
        eprintln!("[engine] the engine mends something else in {c} now than its definition has, so XMage's Java is played. `convert` writes it again");
        all.remove(&c);
    }
    all
}
/// Those that were written before the engine mended what it mends in the card now.
fn stale(all: &Definitions) -> Vec<Sym> {
    all.iter().filter(|(c, d)| crate::vm::ours::mark(c.str()).as_deref() != text::mark(d)).map(|(c, _)| *c).collect()
}
/// The same with those that are left to XMage's Java until `convert` writes them again.
pub fn as_written() -> Definitions {
    let Some(dir) = crate::flags::path("OWN_CARDS") else {
        return crate::vm::ours::definitions().iter().map(|(c, d)| (intern(c), Cow::Borrowed(*d))).collect();
    };
    let all = definitions_in(&dir).map_err(String::from).and_then(|all| readable(&all).map(|_| all));
    all.unwrap_or_else(|e| disk::down(&dir, &format!("{e}, and OWN_CARDS names it")))
}
/// Whether the engine can read all of these: another one may have written them, which had other words.
fn readable(all: &Definitions) -> Result<(), String> {
    let w = words::table();
    let mut not: Vec<String> = all.iter().filter_map(|(c, d)| Some(format!("{c}: {}", text::read(w, d).and_then(|d| d.java(w)).err()?))).collect();
    not.sort();
    match not.len() {
        0 => Ok(()),
        n => Err(format!("{n} of its definitions cannot be read, such as {}", not[..n.min(5)].join("; "))),
    }
}
/// Those in a directory that is laid out as `cards/xmage`.
pub fn definitions_in(dir: &Path) -> Result<Definitions, &'static str> {
    if !disk::is_dir(dir) {
        return Err("it is not a directory");
    }
    let all = disk::list(dir);
    let mut out = Definitions::default();
    for f in all.iter().filter(|d| disk::is_dir(d)).flat_map(|d| disk::list(d)).filter(|f| f.extension().is_some_and(|x| x == "card")) {
        // One that has gone by now is a card without a definition.
        let Some(def) = disk::text(&f) else { continue };
        let class = f.strip_prefix(dir).unwrap().with_extension("").to_string_lossy().replace('/', ".");
        out.insert(intern(&format!("mage.cards.{class}")), Cow::Owned(def));
    }
    if out.is_empty() && !all.is_empty() {
        return Err("there is something in it, but no definitions");
    }
    Ok(out)
}
/// The Java that a definition stands for.
pub fn java(lib: &lib::Lib, class: &str, definition: &str) -> Result<String, String> {
    let w = words::table();
    let card = text::read(w, definition)?;
    java::file(lib, w, class, &card.java(w)?)
}
