//! Ids of tables and games. Each starts with the name of the engine it is on, so that whatever
//! stands in front of several engines can tell from an id alone where a request has to go. An
//! engine by itself needs no name, and its ids are plain UUIDs.
use std::hash::{BuildHasher, Hasher};
use std::io::Read;

/// Numbers nobody can guess, from the system. Where it has no such file they are from what the
/// standard library seeds its hash maps with, which is from the system too.
pub fn random() -> u64 {
    let mut b = [0; 8];
    match std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)) {
        Ok(()) => u64::from_ne_bytes(b),
        Err(_) => std::collections::hash_map::RandomState::new().build_hasher().finish(),
    }
}
/// `east-1.5f3c0a9e-…`: a random UUID behind the engine's name.
pub fn new(engine: &str) -> String {
    let (a, b) = (random(), random());
    let id = format!("{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}", a >> 32, a >> 16 & 0xFFFF, a & 0xFFF, b >> 50 | 0x8000, b & 0xFFFF_FFFF_FFFF);
    if engine.is_empty() { id } else { format!("{engine}.{id}") }
}
/// Whether an engine can be called this. Its name is also part of a file's.
pub fn is_name(s: &str) -> bool {
    (1..=32).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}
/// The name in an id, empty where it has none, if it is one of these ids.
pub fn engine(id: &str) -> Option<&str> {
    let (name, id) = match id.rsplit_once('.') {
        Some((name, id)) if is_name(name) => (name, id),
        Some(_) => return None,
        None => ("", id),
    };
    uuid(id.as_bytes()).then_some(name)
}
fn uuid(b: &[u8]) -> bool {
    b.len() == 36 && b.iter().enumerate().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { *c == b'-' } else { c.is_ascii_hexdigit() })
}
/// Gives `put` a text in pieces: each UUID in it with `true`, and what is between them. Ids are other ones each
/// time, and this is for whoever compares two texts without them.
pub fn cut<'a>(text: &'a str, mut put: impl FnMut(&'a str, bool)) {
    let b = text.as_bytes();
    // The first dash of an id comes after eight digits.
    let (mut from, mut at) = (0, 8);
    while at + 28 <= b.len() {
        if b[at] == b'-' && uuid(&b[at - 8..at + 28]) {
            put(&text[from..at - 8], false);
            put(&text[at - 8..at + 28], true);
            from = at + 28;
            at = from + 8;
        } else {
            at += 1;
        }
    }
    put(&text[from..], false);
}
/// The engine of this name, in a sentence.
pub fn called(name: &str) -> String {
    if name.is_empty() { "an engine without a name".into() } else { format!("engine {name}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_says_where_it_is_from() {
        for n in ["", "3", "east-1", "Living_Room"] {
            let (a, b) = (new(n), new(n));
            assert_ne!(a, b);
            assert_eq!(engine(&a), Some(n));
            let id = a.rsplit('.').next().unwrap();
            assert!(id.len() == 36 && &id[14..15] == "4" && "89ab".contains(&id[19..20]), "{a}");
        }
        let id = "00030003-0000-4000-8000-000000000000";
        assert_eq!(engine(id), Some(""));
        for no in ["", "east", "east.", &id[1..], &format!(".{id}"), &format!("../x.{id}"), &format!("a b.{id}"), &format!("é{}", &id[2..]), &format!("east.{id}0")] {
            assert_eq!(engine(no), None, "{no}");
        }
        let cuts = |text: &str| {
            let mut out = vec![];
            cut(text, |part, id| out.push((part.to_string(), id)));
            out
        };
        let other = "00030003-0000-4000-8000-00000000000F";
        let put = |s: &str, id| (s.to_string(), id);
        assert_eq!(cuts(&format!("é {id}{other}-{id}")), [put("é ", false), put(id, true), put("", false), put(other, true), put("-", false), put(id, true), put("", false)]);
        for no in ["", "é", "a-b", &id[1..], &id.replace("-4", "4-"), &id.replace("3-", "é-")] {
            assert_eq!(cuts(no), [put(no, false)]);
        }
        assert!(!is_name("") && !is_name(&"x".repeat(33)) && !is_name("a.b") && !is_name("a/b"));
    }
}
