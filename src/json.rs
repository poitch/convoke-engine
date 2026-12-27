//! Writes the game's own objects as JSON, field for field the way Gson does: XMage's clients read
//! its views in that form.
use crate::java::ast::m;
use crate::vm::jdk;
use crate::vm::run::{Vm, R};
use crate::vm::value::{Base, V};
use std::fmt::Write;

/// Deeper than any view. Something that holds itself would never end.
const DEEPEST: usize = 60;

pub fn text(s: &str, out: &mut String) {
    out.push('"');
    let mut from = 0;
    for (i, b) in s.bytes().enumerate() {
        let short = match b {
            b'"' => "\\\"",
            b'\\' => "\\\\",
            b'\n' => "\\n",
            b'\r' => "\\r",
            b'\t' => "\\t",
            0..=0x1F => "",
            _ => continue,
        };
        out.push_str(&s[from..i]);
        if short.is_empty() {
            let _ = write!(out, "\\u{b:04x}");
        } else {
            out.push_str(short);
        }
        from = i + 1;
    }
    out.push_str(&s[from..]);
    out.push('"');
}

/// A text as JSON has it.
pub fn quoted(s: &str) -> String {
    let mut out = String::new();
    text(s, &mut out);
    out
}

pub fn of(vm: &mut Vm, v: &V) -> R<String> {
    let mut out = String::new();
    write(vm, v, &mut out, 0)?;
    Ok(out)
}

fn write(vm: &mut Vm, v: &V, out: &mut String, deep: usize) -> R<()> {
    if deep > DEEPEST {
        return Err(vm.fatal("an object to be sent holds itself"));
    }
    match v {
        V::Null | V::Fun(_) | V::Class(_) => out.push_str("null"),
        V::Dbl(n) if !n.is_finite() => out.push_str("null"),
        V::Bool(_) | V::Int(_) | V::Long(_) | V::Dbl(_) => out.push_str(&vm.str(v)?),
        V::Char(_) | V::Str(_) | V::Id(_) => {
            let t = vm.str(v)?;
            text(&t, out);
        }
        V::Enum(c, i) => text(vm.class(*c).consts[*i as usize].str(), out),
        V::Obj(h) => {
            let o = vm.heap.get(*h);
            let k = vm.class(o.cls);
            match o.base {
                Base::Map(..) => {
                    let Base::Map(m, _) = &o.base else { unreachable!() };
                    // Nothing is left out by leaving out what is null.
                    let all: Vec<(V, V)> = m.values().filter(|e| !e.1.is_null()).cloned().collect();
                    out.push('{');
                    for (i, (key, x)) in all.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        let key = vm.str(key)?;
                        text(&key, out);
                        out.push(':');
                        write(vm, x, out, deep + 1)?;
                    }
                    out.push('}');
                }
                Base::List(_) | Base::Set(..) | Base::View(..) => {
                    out.push('[');
                    for (i, x) in jdk::items(vm, v)?.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        write(vm, x, out, deep + 1)?;
                    }
                    out.push(']');
                }
                Base::Sb(_) => {
                    let t = vm.str(v)?;
                    text(&t, out);
                }
                Base::Iter(_) | Base::None | Base::Frozen(_) => {
                    // Gson has nothing to say of a class without a name of its own.
                    if k.full.str().contains('$') {
                        out.push_str("null");
                        return Ok(());
                    }
                    out.push('{');
                    let (mut at, mut first) = (Some(k), true);
                    while let Some(c) = at {
                        for f in c.decl.iter().flat_map(|d| &d.fields).filter(|f| f.mods & (m::STATIC | m::TRANSIENT) == 0) {
                            let Some(slot) = k.slot.get(&f.name) else { continue };
                            let x = vm.heap.get(*h).f.at(*slot as usize);
                            if x.is_null() {
                                continue;
                            }
                            if !first {
                                out.push(',');
                            }
                            first = false;
                            text(f.name.str(), out);
                            out.push(':');
                            write(vm, &x, out, deep + 1)?;
                        }
                        at = c.sup.map(|s| vm.class(s));
                    }
                    out.push('}');
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_escaped() {
        let mut out = String::new();
        text("a \"b\" \\ é\n\u{1}<i>", &mut out);
        assert_eq!(out, "\"a \\\"b\\\" \\\\ é\\n\\u0001<i>\"");
        assert_eq!(serde_json::from_str::<String>(&out).unwrap(), "a \"b\" \\ é\n\u{1}<i>");
    }
}
