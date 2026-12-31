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
    let Some(dir) = crate::flags::path("OWN_CARDS") else {
        return crate::vm::ours::definitions().iter().map(|(c, d)| (intern(c), Cow::Borrowed(*d))).collect();
    };
    definitions_in(&dir).unwrap_or_else(|e| disk::down(&dir, &format!("{e}, and OWN_CARDS names it")))
}
/// Those in a directory that is laid out as `cards/xmage`.
fn definitions_in(dir: &Path) -> Result<Definitions, &'static str> {
    if !disk::is_dir(dir) {
        return Err("it is not a directory");
    }
    let all = disk::list(dir);
    let mut out = Definitions::default();
    for f in all.iter().filter(|d| disk::is_dir(d)).flat_map(|d| disk::list(d)).filter(|f| f.extension().is_some_and(|x| x == "card")) {
        let class = f.strip_prefix(dir).unwrap().with_extension("").to_string_lossy().replace('/', ".");
        out.insert(intern(&format!("mage.cards.{class}")), Cow::Owned(disk::text(&f).unwrap_or_default()));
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
