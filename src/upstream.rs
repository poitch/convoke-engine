//! Keeping up with XMage: which of its Java this engine stands in for, and whether that has changed.
use crate::disk;
use crate::java::ast::ClassDecl;
use crate::java::{lex, parse};
use crate::vm::program::Program;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Java nothing here replaces, but which code of ours was written to match.
const COPIED: &[(&str, &str)] = &[
    ("mage.view.CardView", "<init>"),
    ("mage.view.PermanentView", "<init>"),
    ("mage.view.CommanderView", "<init>"),
    ("mage.cards.CardImpl", "getAbilities"),
    ("mage.game.permanent.PermanentImpl", "getAbilities"),
];

/// A mark for each of those methods, made of its Java without its comments and spacing.
pub fn marks(prog: &Program) -> BTreeMap<String, String> {
    let mut by: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (c, m) in crate::vm::host::names().chain(COPIED.iter().copied()) {
        by.entry(c).or_default().push(m);
    }
    let mut out = BTreeMap::new();
    for (class, methods) in by {
        let Some(src) = prog.source(class).and_then(|p| disk::text(p)) else { continue };
        let Ok(file) = parse::parse(&src) else { continue };
        let Some(decl) = find(&file.classes, class) else { continue };
        for name in methods {
            let mut text = String::new();
            for m in decl.methods.iter().filter(|m| m.name.str() == name) {
                for t in lex::lex(&src[m.at.0 as usize..m.at.1 as usize]).unwrap_or_default() {
                    text.push_str(&format!("{:?} ", t.t));
                }
            }
            if !text.is_empty() {
                out.insert(format!("{class}.{name}"), format!("{:016x}", fnv(&text)));
            }
        }
    }
    out
}

/// What needs a look since those marks were made.
pub fn changes(prog: &Program, was: &str, now: &BTreeMap<String, String>) -> Vec<String> {
    let was: BTreeMap<&str, &str> = was.lines().filter_map(|l| l.split_once(' ')).collect();
    let mut out: Vec<String> = crate::vm::host::stale(prog).iter().map(|s| format!("gone      {s}")).collect();
    for (k, v) in &was {
        match now.get(*k) {
            None => out.push(format!("gone      {k}")),
            Some(n) if n != v => out.push(format!("changed   {k}")),
            _ => {}
        }
    }
    out.extend(now.keys().filter(|k| !was.contains_key(k.as_str())).map(|k| format!("unmarked  {k}")));
    out.sort();
    out.dedup();
    out
}

fn find<'a>(types: &'a [Arc<ClassDecl>], class: &str) -> Option<&'a Arc<ClassDecl>> {
    let simple = class.rsplit(['.', '$']).next()?;
    types.iter().find(|t| t.name.str() == simple).or_else(|| types.iter().find_map(|t| find(&t.inners, class)))
}

/// FNV-1a: small, and the same on every machine and in every version.
pub fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}
