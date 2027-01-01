//! What `convert` does: words for whatever the cards need one for, and then a definition of each.
use super::lib::Lib;
use super::words::Words;
use super::{card, java, propose, text};
use super::Definitions;
use crate::own::tree::R;
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Gives something the class and XMage's Java of every card that it wants, one after another or many at once.
pub type Cards<'a> = dyn Fn(&(dyn Fn(&str) -> bool + Sync), &(dyn Fn(&str, &str) + Sync)) + 'a;

/// These two files of words, to find words for the cards of this library.
pub fn words(lib: &Arc<Lib>, first: &str, more: &str) -> R<Words> {
    Ok(Words::read(&format!("{first}\n{more}"))?.over(lib))
}
/// What `more-words.txt` has to say for all cards to have their words, after `first`, which people wrote.
/// It only ever gets longer. With it comes what there is no way to name.
pub fn add(lib: &Arc<Lib>, first: &str, more: &str, cards: &Cards) -> R<(String, Vec<String>)> {
    let mut more = more.to_string();
    // New words are said with more of them, but that soon ends.
    let mut last = vec![];
    // A card that had a word for everything still has it with more of them.
    let mut left: Option<HashSet<String>> = None;
    for _ in 0..9 {
        let mut table = words(lib, first, &more)?;
        table.lacks = true;
        let needs = Mutex::new((propose::Needs::default(), HashSet::new()));
        cards(&|class| left.as_ref().is_none_or(|l| l.contains(class)), &|class, src| {
            // One that cannot be mended needs no words.
            let Ok(src) = mended(class, src) else { return };
            let (lacks, all) = card::lacks(lib, &table, &src);
            if all && lacks.is_empty() {
                return;
            }
            let mut its = propose::Needs::default();
            lacks.iter().for_each(|x| its.add(lib, x));
            let mut needs = needs.lock().unwrap();
            needs.0.join(its);
            needs.1.insert(class.to_string());
        });
        let (needs, again) = needs.into_inner().unwrap();
        left = Some(again);
        let not = needs.not.iter().cloned().collect();
        let rows = needs.rows(lib, &table);
        if rows.is_empty() {
            return Ok((more, not));
        }
        more = propose::sorted(rows_of(&more).map(String::from).chain(rows.iter().cloned()).collect());
        last = rows;
    }
    Err(format!("no end to the words that are missing: {}", last.join("\n")))
}
/// The rows of a file of words.
pub fn rows_of(words: &str) -> impl Iterator<Item = &str> {
    words.lines().filter(|l| !l.is_empty() && !l.starts_with(['#', '=']))
}

/// A card's Java with what the engine mends in it, which a definition has from the start.
fn mended(class: &str, java: &str) -> R<String> {
    match crate::vm::ours::patched(class, java.into()) {
        (java, lost) if lost.is_empty() => Ok(java),
        (_, lost) => Err(format!("what the engine mends in it is another now: {}", lost.join(", "))),
    }
}
/// Puts a card's definition where it belongs in a directory of them. If there is none, one from before goes, or
/// it would still be played. Says whether there was one to go. Whoever reads it meanwhile finds all of the old
/// one or all of the new.
pub fn keep(dir: &Path, class: &str, definition: Option<&str>) -> R<bool> {
    let to = dir.join(class.trim_start_matches("mage.cards.").replace('.', "/") + ".card");
    let done = match definition {
        Some(d) => std::fs::create_dir_all(to.parent().unwrap()).and_then(|_| replace(&to, d)).map(|_| false),
        None if to.exists() => std::fs::remove_file(&to).map(|_| true),
        None => Ok(false),
    };
    done.map_err(|e| format!("{}: {e}", to.display()))
}
/// Writes a file so that it is never there in part.
pub fn replace(to: &Path, text: &str) -> std::io::Result<()> {
    let new = to.with_extension("new");
    std::fs::write(&new, text)?;
    std::fs::rename(&new, to)
}
/// Which of the definitions that are played are not what the tool writes now.
pub fn behind(played: &Definitions, now: &Definitions) -> Vec<String> {
    let mut out: Vec<String> = played.iter().filter(|(c, d)| now.get(*c) != Some(*d)).map(|(c, _)| format!("the definition of {c} is not what `convert` writes now")).collect();
    out.sort();
    out
}

/// What comes of a card of XMage's.
#[derive(Clone, Debug, PartialEq)]
pub struct One {
    pub definition: String,
    /// The Java that this stands for.
    pub java: String,
    /// Where XMage's Java has `shared1`, `shared2`...
    pub constants: card::Constants,
}
/// The definition of a card by XMage's Java. It has been read back by then, and was the same.
pub fn one(lib: &Lib, w: &Words, class: &str, src: &str) -> R<One> {
    let card::Converted { mut card, java, constants } = card::convert(lib, w, &mended(class, src)?)?;
    card.mended = crate::vm::ours::mark(class);
    let out = text::write(w, &card);
    let again = text::read(w, &out).map_err(|e| format!("cannot be read back: {e}"))?;
    if again != card {
        return Err(format!("read back it is another card: {}", card::differs(&card, &again)));
    }
    Ok(One { definition: out, java: java::file(lib, w, class, &java)?, constants })
}
