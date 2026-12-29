//! Changing words in the text of a card, as Sleight of Mind does. What a card's text says is spread over
//! the objects its abilities are made of: filters with a color or a land type in them, tokens, and the
//! text itself. Whatever has one of the words in it is copied with the word changed, and so is whatever
//! leads there. Everything else stays shared with the original.
use super::run::{Vm, R};
use super::value::*;
use crate::java::sym::intern;
use rustc_hash::FxHashMap;

const COLORS: [&str; 5] = ["white", "blue", "black", "red", "green"];
const LETTERS: [char; 5] = ['W', 'U', 'B', 'R', 'G'];

/// A word in the singular and the plural, and what it becomes.
type Word = [String; 4];

struct Change {
    /// A place in `COLORS`; past its end for any color, and below zero for none.
    from: i32,
    to: i32,
    types: (V, V),
    words: Vec<Word>,
    /// Whose text and whose insides are left alone.
    closed: Vec<Cls>,
    names: Cls,
    token: Cls,
    color: Cls,
    devotion: Cls,
}

/// `text` with the words changed, or nothing if none of them is in it.
fn reword(text: &str, words: &[Word]) -> Option<String> {
    let mut out = String::with_capacity(text.len() + 8);
    let (mut rest, mut changed, mut tag) = (text, false, false);
    while let Some(c) = rest.chars().next() {
        if tag || !c.is_ascii_alphabetic() {
            tag = c == '<' || tag && c != '>';
            out.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        }
        // Some types are two words, or have a dash in them.
        let whole = words.iter().find_map(|w| {
            let odd = w[0].contains(|c: char| !c.is_ascii_alphabetic());
            let n = [1, 0].into_iter().find(|&i| odd && rest.get(..w[i].len()).is_some_and(|r| r.eq_ignore_ascii_case(&w[i])) && !rest[w[i].len()..].starts_with(|c: char| c.is_ascii_alphabetic()))?;
            Some((w[n].len(), n, w))
        });
        let end = whole.map_or_else(|| rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len()), |w| w.0);
        let (run, after) = rest.split_at(end);
        rest = after;
        let low = run.to_ascii_lowercase();
        let find = |core: &str| words.iter().find_map(|w| (core == w[0]).then_some(&w[2]).or_else(|| (core == w[1]).then_some(&w[3])));
        let found = match whole {
            Some((_, n, w)) => Some((0, &w[2 + n], "")),
            None => ["", "non"].into_iter().find_map(|pre| {
                let core = low.strip_prefix(pre)?;
                find(core).map(|w| (pre.len(), w, "")).or_else(|| find(core.strip_suffix("walk")?).map(|w| (pre.len(), w, "walk")))
            }),
        };
        let Some((pre, word, suffix)) = found else {
            out += run;
            continue;
        };
        changed = true;
        if pre == 0 {
            article(&mut out, word);
        }
        out += &run[..pre];
        if run[pre..].starts_with(|c: char| c.is_ascii_uppercase()) {
            out.push(word.as_bytes()[0].to_ascii_uppercase() as char);
            out += &word[1..];
        } else {
            out += word;
        }
        out += suffix;
    }
    changed.then_some(out)
}
/// "a Swamp", and "an Island".
fn article(out: &mut String, word: &str) {
    let vowel = word.starts_with(['a', 'e', 'i', 'o', 'u']);
    let ends = |out: &str, x: &str| out.to_ascii_lowercase().strip_suffix(x).is_some_and(|b| !b.ends_with(|c: char| c.is_ascii_alphabetic()));
    if vowel && ends(out, "a ") {
        out.insert(out.len() - 1, 'n');
    } else if !vowel && ends(out, "an ") {
        out.remove(out.len() - 2);
    }
}

impl Change {
    /// Which of the colors are changed for the other, if any are.
    fn colors(&self, on: [bool; 5]) -> Option<[bool; 5]> {
        // "All colors" is not a color word.
        if self.from < 0 || on == [true; 5] || !on.contains(&true) {
            return None;
        }
        let mut new = if self.from > 4 { [false; 5] } else { on };
        if self.from <= 4 && !std::mem::take(&mut new[self.from as usize]) {
            return None;
        }
        new[self.to as usize] = true;
        (new != on).then_some(new)
    }
    /// A value that holds no object, changed.
    fn plain(&self, vm: &Vm, v: &V) -> Option<V> {
        match v {
            V::Str(x) => reword(x, &self.words).map(V::str),
            V::Enum(c, _) if *c == self.devotion => {
                let V::Enum(_, i) = v else { unreachable!() };
                let consts = &vm.class(*c).consts;
                let has = |name: &str| LETTERS.map(|l| name.contains(l));
                let new = self.colors(has(consts[*i as usize].str()))?;
                consts.iter().position(|n| n.str().len() <= 2 && has(n.str()) == new).map(|i| V::Enum(*c, i as u16))
            }
            V::Enum(..) if !self.types.0.is_null() && super::run::same(v, &self.types.0) => Some(self.types.1.clone()),
            _ => None,
        }
    }
    fn color_slots(&self, vm: &Vm) -> [usize; 5] {
        COLORS.map(|c| vm.class(self.color).slot[&intern(c)] as usize)
    }
    /// The field that is a name and not text, if this has one.
    fn name_slot(&self, vm: &Vm, o: &Obj) -> [Option<usize>; 2] {
        let k = vm.class(o.cls);
        // A token that is given no name is called what it is.
        let called = !self.types.0.is_null() && vm.prog.is_a(o.cls, self.token);
        ["name", "cardName"].map(|n| k.slot.get(&intern(n)).map(|&i| i as usize).filter(|_| !called))
    }
    fn touched(&self, vm: &Vm, o: &Obj) -> bool {
        if o.cls == self.color {
            let at = self.color_slots(vm);
            return self.colors(at.map(|i| o.f.at(i).truthy())).is_some();
        }
        let names = self.name_slot(vm, o);
        let mut found = o.f.iter().enumerate().any(|(i, v)| !names.contains(&Some(i)) && self.holds(vm, &v));
        o.base.each(&mut |v| found = found || self.holds(vm, v));
        found
    }
    fn holds(&self, vm: &Vm, v: &V) -> bool {
        match v {
            V::Fun(f) => f.values().iter().any(|v| self.holds(vm, v)),
            v => self.plain(vm, v).is_some(),
        }
    }
    fn value(&self, vm: &Vm, v: V, new: &FxHashMap<H, H>) -> V {
        match &v {
            V::Obj(h) => new.get(h).map_or(v, |h| V::Obj(*h)),
            V::Fun(f) if !f.values().is_empty() => f.with(|v| self.value(vm, v.clone(), new)),
            _ => self.plain(vm, &v).unwrap_or(v),
        }
    }
}

/// Six arguments say which words change: a color for another, a type for another, and how those are written.
fn change(vm: &mut Vm, a: &[V]) -> R<Change> {
    let (V::Int(from), V::Int(to)) = (&a[0], &a[1]) else { return Err(vm.npe("color")) };
    let mut words = vec![];
    for w in super::jdk::items(vm, &a[4])?.chunks(4) {
        words.push([vm.str(&w[0])?, vm.str(&w[1])?, vm.str(&w[2])?, vm.str(&w[3])?].map(|w| w.to_lowercase()));
    }
    let class = |n: &str| vm.prog.find_str(n).unwrap_or_else(|| panic!("there is no {n}"));
    Ok(Change {
        from: *from,
        to: *to,
        types: (a[2].clone(), a[3].clone()),
        words,
        closed: ["mage.game.Game", "mage.game.GameState", "mage.players.Player", "mage.cards.Card", "mage.abilities.MageSingleton", "mage.watchers.Watcher"].map(class).to_vec(),
        names: class("mage.filter.predicate.mageobject.NamePredicate"),
        token: class("mage.game.permanent.token.Token"),
        color: class("mage.ObjectColor"),
        devotion: class("mage.abilities.dynamicvalue.common.DevotionCount"),
    })
}

/// Everything that can be reached from an object, and which of the others lead to each.
fn reach(vm: &Vm, change: &Change, root: H) -> (Vec<H>, Vec<Vec<usize>>) {
    let mut at: FxHashMap<H, usize> = FxHashMap::from_iter([(root, 0)]);
    let (mut order, mut held_by) = (vec![root], vec![vec![]]);
    let mut i = 0;
    while i < order.len() {
        vm.heap.get(order[i]).refs(&mut |h| {
            let c = vm.heap.get(h).cls;
            if c == change.names || change.closed.iter().any(|x| vm.prog.is_a(c, *x)) {
                return;
            }
            let k = *at.entry(h).or_insert_with(|| {
                order.push(h);
                held_by.push(vec![]);
                order.len() - 1
            });
            held_by[k].push(i);
        });
        i += 1;
    }
    (order, held_by)
}

/// An object with the words changed, or the object itself if there are none in it.
fn object(vm: &mut Vm, change: &Change, root: H, itself: bool) -> R<H> {
    let (order, held_by) = reach(vm, change, root);
    let mut hit: Vec<usize> = (0..order.len()).filter(|&i| change.touched(vm, vm.heap.get(order[i]))).collect();
    let mut new: FxHashMap<H, H> = FxHashMap::default();
    let mut moved = vec![];
    while let Some(i) = hit.pop() {
        let h = order[i];
        if new.contains_key(&h) {
            continue;
        }
        let o = vm.heap.get(h).clone();
        let copy = if h == root && itself { h } else { vm.heap.alloc(o) };
        new.insert(h, copy);
        moved.push(copy);
        hit.extend(&held_by[i]);
    }
    // Colors first: they may be in a set, which goes by what is in them.
    moved.sort_by_key(|&h| vm.heap.get(h).cls != change.color);
    for h in moved {
        let mut o = vm.heap.get(h).clone();
        if o.cls == change.color {
            let at = change.color_slots(vm);
            if let Some(on) = change.colors(at.map(|i| o.f.at(i).truthy())) {
                at.iter().zip(on).for_each(|(&i, on)| o.f.set(i, V::Bool(on)));
            }
        } else {
            let names = change.name_slot(vm, &o);
            for i in (0..o.f.len()).filter(|i| !names.contains(&Some(*i))) {
                o.f.set(i, change.value(vm, o.f.at(i), &new));
            }
            match &mut o.base {
                Base::List(l) => l.iter_mut().for_each(|v| *v = change.value(vm, std::mem::take(v), &new)),
                Base::View(h, _) => *h = *new.get(h).unwrap_or(h),
                Base::Map(m, _) | Base::Set(m, _) => {
                    let all: Vec<(V, V)> = m.iter().map(|(_, (k, v))| (change.value(vm, k.clone(), &new), change.value(vm, v.clone(), &new))).collect();
                    *m = Omap::default();
                    for (k, v) in all {
                        m.insert(vm.key(&k)?, (k, v));
                    }
                }
                _ => {}
            }
        }
        *vm.heap.get_mut(h) = o;
    }
    Ok(*new.get(&root).unwrap_or(&root))
}

/// `swap(what, itself, from, to, fromType, toType, words)`: what with the words changed, or what itself if there
/// are none in it. With `itself` it is changed in place and only what is in it is copied.
pub fn swap(vm: &mut Vm, _: &V, a: &[V]) -> R<V> {
    let change = change(vm, &a[2..])?;
    match &a[0] {
        V::Str(x) => Ok(reword(x, &change.words).map_or(a[0].clone(), V::str)),
        V::Obj(h) => object(vm, &change, *h, a[1].truthy()).map(V::Obj),
        v => Ok(v.clone()),
    }
}

/// `shared(effect, from, to, fromType, toType, words)`: changes what the cards' own classes behind an effect keep
/// for all of their kind, such as the filter for Swamps by which Karma counts. The answer is what `restore` needs.
pub fn shared(vm: &mut Vm, _: &V, a: &[V]) -> R<V> {
    let change = change(vm, &a[1..])?;
    let p = vm.prog.clone();
    let V::Obj(root) = a[0] else { return Ok(vm.list(vec![])) };
    let mut classes = vec![];
    for h in reach(vm, &change, root).0 {
        let o = vm.heap.get(h);
        classes.push(o.cls);
        let mut see = |v: &V| {
            if let V::Enum(c, _) = v {
                classes.push(*c);
            }
        };
        o.f.iter().for_each(|v| see(&v));
        o.base.each(&mut see);
    }
    let mut i = 0;
    while i < classes.len() {
        let k = p.class(classes[i]);
        let file = k.file.package.str();
        if file.starts_with("mage.cards.") && file.len() == "mage.cards.x".len() || file.starts_with("convoke.") {
            let card = k.file.path.rsplit('/').next().and_then(|n| p.find_str(&format!("{file}.{}", n.strip_suffix(".java")?)));
            for c in k.outer.into_iter().chain(card) {
                if !classes.contains(&c) {
                    classes.push(c);
                }
            }
            i += 1;
        } else {
            classes.swap_remove(i);
        }
    }
    classes.sort();
    classes.dedup();
    let mut before = vec![];
    for c in classes {
        vm.ensure(c)?;
        let k = p.class(c);
        for i in k.consts.len()..k.static_defaults.len() {
            let old = vm.get_static(c, i as u16)?;
            let new = match &old {
                V::Obj(h) => V::Obj(object(vm, &change, *h, false)?),
                V::Enum(..) => change.plain(vm, &old).unwrap_or(old.clone()),
                _ => continue,
            };
            if !super::run::same(&old, &new) {
                vm.set_static(c, i as u16, new)?;
                before.extend([V::Class(c), V::Int(i as i32), old]);
            }
        }
    }
    Ok(vm.list(before))
}
/// Puts back what `shared` has changed.
pub fn restore(vm: &mut Vm, _: &V, a: &[V]) -> R<V> {
    for x in super::jdk::items(vm, &a[0])?.chunks(3) {
        if let [V::Class(c), V::Int(i), old] = x {
            vm.set_static(*c, *i as u16, old.clone())?;
        }
    }
    Ok(V::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(all: &[[&str; 4]]) -> Vec<Word> {
        all.iter().map(|w| w.map(String::from)).collect()
    }
    #[test]
    fn words_change() {
        let w = words(&[["black", "black", "green", "green"], ["swamp", "swamps", "island", "islands"], ["time lord", "time lords", "elf", "elves"]]);
        let r = |x: &str| reword(x, &w);
        assert_eq!(r("Destroy target nonblack creature.").unwrap(), "Destroy target nongreen creature.");
        assert_eq!(r("Swampwalk <i>(as long as defending player controls a Swamp.)</i>").unwrap(), "Islandwalk <i>(as long as defending player controls an Island.)</i>");
        assert_eq!(r("Swamps, a Time Lord and Time Lords").unwrap(), "Islands, an Elf and Elves");
        assert_eq!(r("Black creatures <b class=black>").unwrap(), "Green creatures <b class=black>");
        assert_eq!(r("Blackmail, {B}, colorless and swamped"), None);
        assert_eq!(reword("an Elf", &words(&[["elf", "elves", "goblin", "goblins"]])).unwrap(), "a Goblin");
    }
}
