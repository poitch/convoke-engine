//! Puts the Java of `cards/` into the program: our own card scripts, and what they need.
use std::fmt::Write;
use std::path::{Path, PathBuf};

fn find(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            find(&p, out);
        } else if p.extension().is_some_and(|x| x == "java") {
            out.push(p);
        }
    }
}

fn main() {
    let root = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("cards");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut files = vec![];
    find(&root, &mut files);
    let mut classes: Vec<(String, String)> = files
        .iter()
        .map(|f| {
            let name: Vec<_> = f.strip_prefix(&root).unwrap().with_extension("").iter().map(|x| x.to_string_lossy().into_owned()).collect();
            println!("cargo:rerun-if-changed={}", f.display());
            (name.join("."), f.display().to_string())
        })
        .collect();
    // Looked up by searching, so they have to be in order.
    classes.sort();
    let mut out = String::from("pub const CARDS: &[(&str, &str)] = &[\n");
    for (class, file) in classes {
        writeln!(out, "({class:?}, include_str!({file:?})),").unwrap();
    }
    out += "];\n";
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("cards.rs"), out).unwrap();
}
