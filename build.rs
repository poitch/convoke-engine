//! Puts what is in `cards/` into the program: our own card scripts with the Java they need, and our
//! definitions of XMage's cards.
use std::fmt::Write;
use std::path::{Path, PathBuf};

fn find(dir: &Path, kind: &str, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            find(&p, kind, out);
        } else if p.extension().is_some_and(|x| x == kind) {
            out.push(p);
        }
    }
}

/// Every file of one kind under `root`, by the name of its class. They are looked up by searching, so
/// they have to be in order.
fn list(name: &str, root: &Path, kind: &str, under: &str, out: &mut String) {
    let mut files = vec![];
    find(root, kind, &mut files);
    let mut classes: Vec<(String, String)> = files
        .iter()
        .map(|f| {
            let name: Vec<_> = f.strip_prefix(root).unwrap().with_extension("").iter().map(|x| x.to_string_lossy().into_owned()).collect();
            println!("cargo:rerun-if-changed={}", f.display());
            (under.to_string() + &name.join("."), f.display().to_string())
        })
        .collect();
    classes.sort();
    writeln!(out, "pub const {name}: &[(&str, &str)] = &[").unwrap();
    for (class, file) in classes {
        writeln!(out, "({class:?}, include_str!({file:?})),").unwrap();
    }
    *out += "];\n";
}

fn main() {
    let root = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("cards");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut out = String::new();
    list("CARDS", &root, "java", "", &mut out);
    list("OWN", &root.join("xmage"), "card", "mage.cards.", &mut out);
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("cards.rs"), out).unwrap();
}
