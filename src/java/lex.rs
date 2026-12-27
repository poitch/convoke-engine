use super::sym::{intern, Sym};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum T {
    Id(Sym),
    Int(i32),
    Long(i64),
    Dbl(f64),
    Str(Arc<String>),
    Char(char),
    P(&'static str),
    Eof,
}

pub struct Tok {
    pub t: T,
    pub pos: u32,
}

const OPS: &[&str] = &[
    "...", "->", "::", "++", "--", "&&", "||", "==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "&=", "|=", "^=", "%=", "<<",
    "(", ")", "{", "}", "[", "]", ";", ",", ".", "@", "=", "<", ">", "!", "~", "?", ":", "+", "-", "*", "/", "&", "|", "^", "%",
];

pub fn lex(src: &str) -> Result<Vec<Tok>, String> {
    lex_from(src, if src.starts_with('\u{feff}') { 3 } else { 0 })
}
/// The rest of a text from some place in it, with positions still counted from its beginning.
pub fn lex_from(src: &str, mut i: usize) -> Result<Vec<Tok>, String> {
    let b = src.as_bytes();
    let mut out = Vec::with_capacity((b.len() - i) / 6);
    while i < b.len() {
        let c = b[i];
        let pos = i as u32;
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'/' && b.get(i + 1) == Some(&b'/') {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
            i = src[i + 2..].find("*/").map(|n| i + n + 4).ok_or("open comment")?;
        } else if c.is_ascii_alphabetic() || c == b'_' || c == b'$' || c >= 0x80 {
            let s = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'$' || b[i] >= 0x80) {
                i += 1;
            }
            out.push(Tok { t: T::Id(intern(&src[s..i])), pos });
        } else if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let s = i;
            let hex = c == b'0' && matches!(b.get(i + 1), Some(b'x' | b'X'));
            if hex {
                i += 2;
            }
            let mut dbl = false;
            while i < b.len() {
                let d = b[i];
                if d.is_ascii_digit() || d == b'_' || (hex && d.is_ascii_hexdigit()) {
                    i += 1;
                } else if !hex && d == b'.' && b.get(i + 1).is_some_and(|x| x.is_ascii_digit()) {
                    dbl = true;
                    i += 1;
                } else if !hex && matches!(d, b'e' | b'E') {
                    dbl = true;
                    i += 1;
                    if matches!(b.get(i), Some(b'-' | b'+')) {
                        i += 1;
                    }
                } else {
                    break;
                }
            }
            let txt = src[s..i].replace('_', "");
            let suf = b.get(i).copied().unwrap_or(0);
            let t = if matches!(suf, b'f' | b'F' | b'd' | b'D') || dbl {
                if matches!(suf, b'f' | b'F' | b'd' | b'D') {
                    i += 1;
                }
                T::Dbl(txt.parse().map_err(|_| format!("number {txt}"))?)
            } else {
                let n: i64 = if hex { u64::from_str_radix(&txt[2..], 16).map(|x| x as i64) } else { txt.parse() }
                    .map_err(|_| format!("number {txt}"))?;
                if matches!(suf, b'l' | b'L') {
                    i += 1;
                    T::Long(n)
                } else {
                    T::Int(n as i32)
                }
            };
            out.push(Tok { t, pos });
        } else if c == b'"' {
            if src[i..].starts_with("\"\"\"") {
                let e = src[i + 3..].find("\"\"\"").ok_or("open text block")? + i + 3;
                out.push(Tok { t: T::Str(Arc::new(src[i + 3..e].to_string())), pos });
                i = e + 3;
                continue;
            }
            i += 1;
            let mut s = String::new();
            loop {
                match b.get(i) {
                    None => return Err("open string".into()),
                    Some(b'"') => break,
                    Some(b'\\') => s.push(escape(src, &mut i)?),
                    _ => {
                        let ch = src[i..].chars().next().unwrap();
                        s.push(ch);
                        i += ch.len_utf8();
                    }
                }
            }
            i += 1;
            out.push(Tok { t: T::Str(Arc::new(s)), pos });
        } else if c == b'\'' {
            i += 1;
            let ch = if b[i] == b'\\' {
                escape(src, &mut i)?
            } else {
                let ch = src[i..].chars().next().unwrap();
                i += ch.len_utf8();
                ch
            };
            i += 1;
            out.push(Tok { t: T::Char(ch), pos });
        } else {
            let op = OPS.iter().find(|o| src[i..].starts_with(**o)).ok_or_else(|| format!("character {:?}", c as char))?;
            i += op.len();
            out.push(Tok { t: T::P(op), pos });
        }
    }
    out.push(Tok { t: T::Eof, pos: b.len() as u32 });
    Ok(out)
}

fn escape(src: &str, i: &mut usize) -> Result<char, String> {
    let b = src.as_bytes();
    let c = b[*i + 1];
    *i += 2;
    Ok(match c {
        b'n' => '\n',
        b't' => '\t',
        b'r' => '\r',
        b'b' => '\u{8}',
        b'f' => '\u{c}',
        b'0'..=b'7' => {
            let s = *i - 1;
            while *i < b.len() && *i < s + 3 && matches!(b[*i], b'0'..=b'7') {
                *i += 1;
            }
            char::from_u32(u32::from_str_radix(&src[s..*i], 8).unwrap()).unwrap()
        }
        b'u' => {
            while b[*i] == b'u' {
                *i += 1;
            }
            let n = u32::from_str_radix(&src[*i..*i + 4], 16).map_err(|e| e.to_string())?;
            *i += 4;
            char::from_u32(n).unwrap_or('\u{fffd}')
        }
        c => c as char,
    })
}
