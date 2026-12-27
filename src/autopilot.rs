//! Plays without thinking: casts what it can at whatever it can, attacks with everything. It checks the machinery, and
//! says nothing about how good a deck is.
use crate::game::{Game, Question};
use crate::java::sym::intern;
use crate::vm::jdk::items;
use crate::vm::run::{Answer, Event, Vm, R};
use crate::vm::value::{Heap, V};
use rustc_hash::FxHashMap;

pub struct Autopilot {
    rng: Heap,
    /// Times each thing was tried this turn, and mana sources tried for the current payment.
    tried: FxHashMap<(u32, String), u32>,
    turn: i32,
    same: u32,
    last: String,
}

fn ids(g: &mut Game, v: &V) -> R<Vec<u32>> {
    Ok(items(&mut g.vm, v)?.iter().filter_map(|x| if let V::Id(n) = x { Some(*n) } else { None }).collect())
}
fn option(g: &mut Game, q: &Question, name: &str) -> R<V> {
    match q.args.iter().rev().find(|a| matches!(a, V::Obj(h) if matches!(g.vm.heap.get(*h).base, crate::vm::value::Base::Map(..)))) {
        Some(m) => {
            let m = m.clone();
            g.call(&m, "get", &[V::str(name)])
        }
        None => Ok(V::Null),
    }
}

impl Autopilot {
    /// The same seed plays the same way.
    pub fn new(seed: u64) -> Autopilot {
        let mut rng = Heap::default();
        rng.rng = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        Autopilot { rng, tried: Default::default(), turn: 0, same: 0, last: String::new() }
    }
    fn below(&mut self, n: usize) -> usize {
        (self.rng.random() >> 8) as usize % n.max(1)
    }

    pub fn answer(&mut self, g: &mut Game, q: &Question) -> R<Answer> {
        let game = g.game.clone();
        let turn = g.call(&game, "getTurnNum", &[])?;
        let turn = g.vm.int(&turn)?;
        if turn != self.turn {
            self.turn = turn;
            self.tried.clear();
        }
        let sig = format!("{} {}", q.kind, q.text);
        self.same = if sig == self.last { self.same + 1 } else { 0 };
        self.last = sig;
        let stuck = self.same > 60;
        let player = g.player(q.player)?;
        Ok(match q.kind.str() {
            "select" if q.text.starts_with("Play ") => {
                if stuck {
                    return Ok(Answer::Bool(false));
                }
                let list = g.call(&player, "getPlayable", &[game.clone(), V::Bool(true)])?;
                let mut list = items(&mut g.vm, &list)?;
                for i in (1..list.len()).rev() {
                    list.swap(i, self.below(i + 1));
                }
                for a in list {
                    let kind = g.call(&a, "getAbilityType", &[])?;
                    let kind = g.text(&kind, "name");
                    if kind.contains("MANA") {
                        continue;
                    }
                    let V::Id(src) = g.call(&a, "getSourceId", &[])? else { continue };
                    let most = if kind == "SPELL" || kind == "PLAY_LAND" { 1 } else { 2 };
                    let n = self.tried.entry((src, kind)).or_default();
                    if *n < most {
                        *n += 1;
                        return Ok(Answer::Id(src));
                    }
                }
                Answer::Bool(false)
            }
            "select" => {
                // Attackers and blockers.
                let special = option(g, q, "specialButton")?;
                let first = self.tried.entry((q.player, q.text.clone())).or_default();
                *first += 1;
                if !special.is_null() && *first == 1 {
                    Answer::Text(Some("special".into()))
                } else {
                    Answer::Bool(true)
                }
            }
            "ask" => {
                let no = q.text.contains("ulligan") || stuck || self.below(4) == 0;
                Answer::Bool(!no)
            }
            "target" => {
                let mut from: Vec<u32> = vec![];
                for a in &q.args[2..] {
                    if let V::Obj(h) = a {
                        if matches!(g.vm.heap.get(*h).base, crate::vm::value::Base::Map(..)) {
                            continue;
                        }
                        for x in items(&mut g.vm, a)? {
                            from.push(match x {
                                V::Id(n) => n,
                                x => match g.call(&x, "getId", &[])? {
                                    V::Id(n) => n,
                                    _ => continue,
                                },
                            });
                        }
                    }
                }
                let possible = option(g, q, "possibleTargets")?;
                if !possible.is_null() {
                    let p = ids(g, &possible)?;
                    if !p.is_empty() {
                        from = p;
                    }
                }
                let chosen = option(g, q, "chosenTargets")?;
                if !chosen.is_null() {
                    let c = ids(g, &chosen)?;
                    from.retain(|x| !c.contains(x));
                }
                let required = q.args.iter().any(|a| matches!(a, V::Bool(true)));
                if from.is_empty() || (!required && (stuck || self.below(8) == 0)) {
                    return Ok(Answer::Bool(false));
                }
                Answer::Id(from[self.below(from.len())])
            }
            "playMana" => {
                let mut from = vec![];
                let bf = g.call(&game, "getBattlefield", &[])?;
                let bf = g.call(&bf, "getAllActivePermanents", &[V::Id(q.player)])?;
                let zone = constant(g, "mage.constants.Zone", "BATTLEFIELD")?;
                for x in items(&mut g.vm, &bf)? {
                    let V::Id(id) = g.call(&x, "getId", &[])? else { continue };
                    let m = g.call(&player, "getUseableManaAbilities", &[x.clone(), zone.clone(), game.clone()])?;
                    // Not sources that cost mana themselves: paying for one with itself never ends.
                    let m = g.call(&m, "values", &[])?;
                    for a in items(&mut g.vm, &m)? {
                        let costs = g.call(&a, "getManaCosts", &[])?;
                        if g.call(&costs, "isEmpty", &[])?.truthy() {
                            from.push(id);
                            break;
                        }
                    }
                }
                if from.is_empty() || self.same as usize > from.len() + 3 {
                    Answer::Bool(false)
                } else {
                    Answer::Id(from[self.same as usize % from.len()])
                }
            }
            "playXMana" => Answer::Bool(true),
            "chooseAbility" | "chooseMode" => {
                let mut from = vec![];
                for a in &q.args[2..] {
                    let V::Obj(h) = a else { continue };
                    if matches!(g.vm.heap.get(*h).base, crate::vm::value::Base::Map(..)) {
                        let k = g.call(a, "keySet", &[])?;
                        from.extend(ids(g, &k)?);
                    } else {
                        for x in items(&mut g.vm, a)? {
                            if let V::Id(n) = g.call(&x, "getId", &[])? {
                                from.push(n);
                            }
                        }
                    }
                }
                if from.is_empty() {
                    Answer::Bool(false)
                } else {
                    Answer::Id(from[self.below(from.len())])
                }
            }
            "chooseChoice" => {
                let c = q.args[1].clone();
                let keyed = g.call(&c, "isKeyChoice", &[])?.truthy();
                let list = if keyed {
                    let m = g.call(&c, "getKeyChoices", &[])?;
                    g.call(&m, "keySet", &[])?
                } else {
                    g.call(&c, "getChoices", &[])?
                };
                let list = items(&mut g.vm, &list)?;
                match list.get(self.below(list.len())) {
                    Some(x) => Answer::Text(Some(g.vm.str(x)?)),
                    None => Answer::Text(None),
                }
            }
            "choosePile" => Answer::Bool(self.below(2) == 0),
            "amount" => Answer::Int(g.vm.int(&q.args[2])?),
            "multiAmount" => {
                // Everything on the first, within its limits.
                let msgs = items(&mut g.vm, &q.args[1])?;
                let (min, _max) = (g.vm.int(&q.args[2])?, g.vm.int(&q.args[3])?);
                let mut out = vec![];
                let mut left = min;
                let mut lims = vec![];
                for m in &msgs {
                    let (lo, hi) = (g.vm.field_str(m, "min")?, g.vm.field_str(m, "max")?);
                    let (lo, hi) = (g.vm.int(&lo)?, g.vm.int(&hi)?);
                    left -= lo;
                    lims.push((lo, hi));
                }
                for (lo, hi) in lims {
                    let more = left.clamp(0, (hi - lo).max(0));
                    left -= more;
                    out.push((lo + more).to_string());
                }
                Answer::Text(Some(out.join(" ")))
            }
            _ => Answer::Bool(false),
        })
    }
}

fn constant(g: &mut Game, class: &str, name: &str) -> R<V> {
    crate::vm::host::constant(&mut g.vm, class, name)
}
/// A readable log line, without XMage's markup.
pub fn plain(t: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in t.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// The log lines in what a game has just reported.
pub fn log(g: &mut Game) -> Vec<String> {
    let news = std::mem::take(&mut g.news);
    let out = lines(&mut g.vm, &news);
    g.news = news;
    out
}
pub fn lines(vm: &mut Vm, news: &[Event]) -> Vec<String> {
    let mut out = vec![];
    for e in news {
        if e.kind == intern("fireTableEvent") {
            let kind = match &e.args[0] {
                V::Enum(c, i) => vm.class(*c).consts[*i as usize].str(),
                _ => "",
            };
            let text = e.args.iter().find_map(|a| if let V::Str(t) = a { Some(plain(t)) } else { None });
            match (kind, text) {
                ("INFO" | "STATUS", Some(t)) => out.push(t),
                ("ERROR", t) => {
                    let mut t = t.unwrap_or_default();
                    if let Some(x @ V::Obj(_)) = e.args.get(2) {
                        t += &vm.describe(&crate::vm::run::Exc::Throw(x.clone()));
                    }
                    out.push(format!("ERROR {t}"));
                }
                _ => {}
            }
        } else if e.kind == intern("log") {
            let t: Vec<String> = e.args.iter().map(|a| if let V::Str(t) = a { t.to_string() } else { String::new() }).collect();
            out.push(format!("LOG {}", t.join(" ")));
        }
    }
    out
}
