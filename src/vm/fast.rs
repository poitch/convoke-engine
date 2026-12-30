//! Lookups the rules make thousands of times for each answer, done here instead of in their Java.
//! They give what the Java gives: CHECK=1 runs both, and it is an error where they differ.
use super::compile::Quick;
use super::program::Native;
use super::run::{same, Vm, R};
use super::value::*;
use crate::java::sym::{s, Sym};

pub const NATIVES: &[(&str, &str, Native)] = &[
    ("mage.game.GameImpl", "getObject", |vm, this, a| match &a[0] {
        V::Obj(_) => {
            let id = vm.get(&a[0], s::getSourceId)?;
            object(vm, this, &id)
        }
        id => object(vm, this, id),
    }),
    ("mage.game.GameImpl", "getCard", card),
    ("mage.game.GameImpl", "getPermanentEntering", |vm, this, a| {
        let field = battlefield(vm, this)?;
        Ok(in_map(vm, &field, s::permanentsEntering, &a[0])?.unwrap_or_default())
    }),
    ("mage.game.GameState", "getPermanent", |vm, this, a| {
        let field = vm.field(this, s::battlefield)?;
        Ok(in_map(vm, &field, s::field, &a[0])?.unwrap_or_default())
    }),
    ("mage.game.GameState", "getCardState", |vm, this, a| match in_map(vm, this, s::cardState, &a[0])? {
        Some(v) => Ok(v),
        // Makes one, every time it is asked, before looking whether there is one.
        None => vm.original("mage.game.GameState", "getCardState", this, a),
    }),
    ("mage.abilities.Modes", "getSelectedModes", selected),
    ("mage.Mana", "copy", |vm, this, _| {
        let (V::Obj(h), Some(c)) = (this, vm.prog.find_str("mage.Mana")) else { return Err(vm.npe("copy")) };
        let n = vm.prog.class(c).fields.len();
        let f = vm.heap.get(*h).f.first(n);
        Ok(V::Obj(vm.heap.alloc(Obj::new(c, f, Base::None))))
    }),
    ("mage.abilities.AbilitiesImpl", "contains", |vm, this, a| Ok(V::Bool(contains(vm, this, &a[0])?))),
    ("mage.cards.CardImpl", "hasAbility", |vm, this, a| {
        // The card's whole list is only put together to look through it.
        if let Some((own, more)) = lists(vm, this, &a[1])? {
            for l in [own, more].into_iter().flatten() {
                if contains(vm, &l, &a[0])? {
                    return Ok(V::Bool(true));
                }
            }
            return Ok(V::Bool(false));
        }
        vm.original("mage.cards.CardImpl", "hasAbility", this, a)
    }),
];

fn in_map(vm: &mut Vm, of: &V, name: Sym, k: &V) -> R<Option<V>> {
    let m = vm.field(of, name)?;
    match (&m, k) {
        (V::Obj(h), V::Id(n)) => match &vm.heap.get(*h).base {
            Base::Map(m, _) => Ok(m.get(&K::Id(*n)).map(|e| e.1.clone()).filter(|v| !v.is_null())),
            _ => Err(vm.fatal(format!("{name} is not a map"))),
        },
        // Nothing here is ever filed under anything else.
        (V::Obj(_), _) => Ok(None),
        _ => Err(vm.npe(name.str())),
    }
}
/// The modes chosen, in the order the card lists them.
fn selected(vm: &mut Vm, modes: &V, _: &[V]) -> R<V> {
    let of = |vm: &mut Vm, l: &V| super::jdk::items(vm, l);
    let chosen = vm.field(modes, s::selectedModes)?;
    let chosen = of(vm, &chosen)?;
    let twice = vm.field(modes, s::selectedDuplicateToOriginalModeRefs)?;
    let all = vm.call(modes, s::values, &[])?;
    let mut l = vec![];
    for mode in of(vm, &all)? {
        let id = vm.get(&mode, s::getId)?;
        for x in &chosen {
            if same(&id, x) || matches!(&twice, V::Obj(h) if match (&vm.heap.get(*h).base, x) {
                (Base::Map(m, _), V::Id(n)) => m.get(&K::Id(*n)).is_some_and(|e| same(&id, &e.1)),
                _ => false,
            }) {
                l.push(x.clone());
            }
        }
    }
    Ok(vm.list(l))
}
fn battlefield(vm: &mut Vm, game: &V) -> R<V> {
    let state = vm.field(game, s::state)?;
    vm.field(&state, s::battlefield)
}
fn listed(vm: &Vm, l: &V, i: usize) -> Option<V> {
    let V::Obj(h) = l else { return None };
    match &vm.heap.get(*h).base {
        Base::List(l) => l.get(i).cloned(),
        _ => None,
    }
}

fn card(vm: &mut Vm, game: &V, a: &[V]) -> R<V> {
    if a[0].is_null() {
        return Ok(V::Null);
    }
    if let Some(c) = in_map(vm, game, s::gameCards, &a[0])? {
        return Ok(c);
    }
    vm.original("mage.game.GameImpl", "getCard", game, a)
}

fn object(vm: &mut Vm, game: &V, id: &V) -> R<V> {
    let V::Id(n) = *id else { return Ok(V::Null) };
    let is = |v: V| matches!(v, V::Id(m) if m == n);
    let state = vm.field(game, s::state)?;
    let field = vm.field(&state, s::battlefield)?;
    for name in [s::field, s::permanentsEntering] {
        if let Some(p) = in_map(vm, &field, name, id)? {
            return Ok(p);
        }
    }
    let spell = vm.prog.find_str("mage.game.stack.Spell").unwrap();
    // A stack iterates from its top, which is where it begins.
    let stack = vm.field(&state, s::stack)?;
    for x in super::jdk::items(vm, &stack)? {
        if is(vm.get(&x, s::getId)?) || vm.is_a(&x, spell)? && is(vm.get(&x, s::getSourceId)?) {
            return Ok(x);
        }
    }
    let command = vm.field(&state, s::command)?;
    let mut i = 0;
    while let Some(x) = listed(vm, &command, i) {
        if is(vm.get(&x, s::getId)?) {
            return Ok(x);
        }
        i += 1;
    }
    let c = card(vm, game, std::slice::from_ref(id))?;
    if !c.is_null() {
        return Ok(c);
    }
    vm.original("mage.game.GameImpl", "getObject", game, std::slice::from_ref(id))
}

fn contains(vm: &mut Vm, list: &V, ability: &V) -> R<bool> {
    let (mut mine, mut i) = (None, 0);
    while let Some(x) = listed(vm, list, i) {
        i += 1;
        let (id, original, single) = match &mine {
            Some(m) => m,
            None => {
                let single = vm.prog.find_str("mage.abilities.MageSingleton").unwrap();
                let m = (vm.get(ability, s::getId)?, vm.get(ability, s::getOriginalId)?, vm.is_a(ability, single)?.then_some(single));
                mine.insert(m)
            }
        };
        if same(id, &vm.get(&x, s::getId)?) || same(original, &vm.get(&x, s::getOriginalId)?) {
            return Ok(true);
        }
        if let Some(c) = single {
            if vm.is_a(&x, *c)? && same(&vm.call(ability, s::getRule, &[])?, &vm.call(&x, s::getRule, &[])?) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// The abilities a card has of its own and those it was given, where that is all there is to it.
fn lists(vm: &mut Vm, card: &V, game: &V) -> R<Option<(Option<V>, Option<V>)>> {
    let V::Obj(h) = card else { return Ok(None) };
    if game.is_null() || !vm.runs(vm.heap.get(*h).cls, s::getAbilities, 1, &["mage.cards.CardImpl", "mage.game.permanent.PermanentImpl"]) {
        return Ok(None);
    }
    let id = vm.get(card, s::getId)?;
    let main = vm.call(card, s::getMainCard, &[])?;
    if !same(&id, &vm.get(&main, s::getId)?) {
        return Ok(None);
    }
    let state = vm.get(game, s::getState)?;
    let state = vm.call(&state, s::getCardState, &[id])?;
    let own = if vm.field(&state, s::lostAllAbilities)?.truthy() { None } else { Some(vm.field(card, s::abilities)?) };
    let more = vm.field(&state, s::abilities)?;
    Ok(Some((own, (!more.is_null()).then_some(more))))
}

impl Vm {
    /// Calls a method that takes nothing, and only reads the field if that is all it does.
    pub fn get(&mut self, of: &V, name: Sym) -> R<V> {
        if let V::Obj(h) = of {
            let o = self.heap.get(*h);
            if let Some(ms) = self.prog.class(o.cls).vt.get(&name) {
                if let Some(code) = ms.iter().find(|m| m.params.is_empty()).filter(|m| m.plain).and_then(|m| m.code.get()) {
                    if let Quick::Field(i) = code.quick {
                        return Ok(o.f.at(i as usize));
                    }
                }
            }
        }
        self.call(of, name, &[])
    }
    /// Whether what a class runs for a method is one of these classes' own.
    fn runs(&self, c: Cls, name: Sym, n: usize, of: &[&str]) -> bool {
        let m = self.prog.class(c).vt.get(&name).and_then(|ms| ms.iter().find(|m| !m.is_abstract && m.params.len() == n));
        m.is_some_and(|m| of.contains(&self.prog.name(m.cls).str()))
    }
    /// The same answer, as far as whoever asked can tell. What has left the game is handed out as a
    /// new copy each time, so two that hold the same all the way down will do.
    pub fn agree(&self, a: &V, b: &V) -> bool {
        self.alike(a, b, 5)
    }
    fn alike(&self, a: &V, b: &V, deep: usize) -> bool {
        let (V::Obj(x), V::Obj(y)) = (a, b) else { return same(a, b) || matches!((a, b), (V::Fun(_), V::Fun(_))) };
        if x == y || deep == 0 {
            return true;
        }
        let (x, y) = (self.heap.get(*x), self.heap.get(*y));
        let all = |a: &mut dyn Iterator<Item = &V>, b: &mut dyn Iterator<Item = &V>| loop {
            match (a.next(), b.next()) {
                (None, None) => return true,
                (Some(a), Some(b)) if self.alike(a, b, deep - 1) => {}
                _ => return false,
            }
        };
        let held = match (&x.base, &y.base) {
            (Base::List(a), Base::List(b)) => all(&mut a.iter(), &mut b.iter()),
            (Base::Map(a, _) | Base::Set(a, _), Base::Map(b, _) | Base::Set(b, _)) => all(&mut a.values().flat_map(|e| [&e.0, &e.1]), &mut b.values().flat_map(|e| [&e.0, &e.1])),
            (Base::None, Base::None) => true,
            (Base::Sb(a), Base::Sb(b)) => a == b,
            _ => false,
        };
        x.cls == y.cls && held && all(&mut x.f.to_vec().iter(), &mut y.f.to_vec().iter())
    }
}
