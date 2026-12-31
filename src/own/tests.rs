//! The converter against a small library that is laid out like XMage's, so that nothing has to be there.
use super::lib::Lib;
use super::words::{table, Sort, Words};
use super::{definitions_in, propose, same, text, tool, Definitions};
use crate::java::sym::intern;
use crate::vm::program::Program;
use crate::vm::run::Vm;
use crate::vm::value::V;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

const RULES: &[(&str, &str)] = &[
    ("mage/MageInt", "public class MageInt { int n; public MageInt(int n) { this.n = n; } }"),
    ("mage/constants/CardType", "public enum CardType { CREATURE, INSTANT }"),
    ("mage/constants/SubType", "public enum SubType { BEAR, ELF }"),
    ("mage/constants/Outcome", "public enum Outcome { Benefit, Damage }"),
    ("mage/cards/CardSetInfo", "public class CardSetInfo { }"),
    ("mage/cards/Card", "public interface Card { Card copy(); int size(); }"),
    (
        "mage/cards/CardImpl",
        "import mage.MageInt; import mage.constants.*; import mage.abilities.Ability;
         public abstract class CardImpl implements Card {
             protected MageInt power;
             protected List<SubType> subtype = new ArrayList<>();
             protected List<Ability> abilities = new ArrayList<>();
             protected CardImpl(UUID ownerId, CardSetInfo setInfo, CardType[] types, String costs) { }
             protected CardImpl(final CardImpl card) { this.power = card.power; }
             public abstract CardImpl copy();
             public int size() { return 1; }
             public void addAbility(Ability ability) { abilities.add(ability); }
             public List<Ability> getAbilities() { return abilities; }
         }",
    ),
    ("mage/abilities/Ability", "import mage.abilities.effects.Effect; public interface Ability { void addEffect(Effect effect); List<Effect> getEffects(); Ability copy(); }"),
    (
        "mage/abilities/EntersAbility",
        "import mage.abilities.effects.Effect;
         public class EntersAbility implements Ability {
             protected List<Effect> effects = new ArrayList<>();
             protected boolean may;
             public EntersAbility(Effect effect) { this(effect, false); }
             public EntersAbility(Effect effect, boolean may) { effects.add(effect); this.may = may; }
             protected EntersAbility(final EntersAbility ability) { this.may = ability.may; }
             public void addEffect(Effect effect) { effects.add(effect); }
             public List<Effect> getEffects() { return effects; }
             public EntersAbility copy() { return new EntersAbility(this); }
         }",
    ),
    ("mage/abilities/effects/Effect", "import mage.game.Game; import mage.abilities.Ability; public interface Effect { boolean apply(Game game, Ability source); Effect copy(); Effect setText(String text); String getText(); }"),
    (
        "mage/abilities/effects/OneShotEffect",
        "import mage.constants.Outcome;
         public abstract class OneShotEffect implements Effect {
             protected Outcome outcome;
             protected String staticText = \"\";
             public OneShotEffect(Outcome outcome) { this.outcome = outcome; }
             public OneShotEffect(final OneShotEffect effect) { this.outcome = effect.outcome; this.staticText = effect.staticText; }
             public abstract OneShotEffect copy();
             public Effect setText(String text) { this.staticText = text; return this; }
             public String getText() { return staticText; }
         }",
    ),
    (
        "mage/abilities/effects/DrawEffect",
        "import mage.constants.Outcome; import mage.game.Game; import mage.abilities.Ability;
         public class DrawEffect extends OneShotEffect {
             protected int amount;
             public DrawEffect(int amount) { super(Outcome.Benefit); this.amount = amount; }
             protected DrawEffect(final DrawEffect effect) { super(effect); this.amount = effect.amount; }
             public DrawEffect copy() { return new DrawEffect(this); }
             public boolean apply(Game game, Ability source) { game.say(\"draw \" + amount); return true; }
         }",
    ),
    ("mage/abilities/effects/CardsEffect", "import mage.filter.FilterCard; public class CardsEffect extends DrawEffect { FilterCard filter; public CardsEffect(FilterCard filter) { super(1); this.filter = filter; } }"),
    ("mage/abilities/effects/CardEffect", "import mage.cards.Card; public class CardEffect extends DrawEffect { public CardEffect(Card card) { super(card.size()); } }"),
    ("mage/filter/predicate/Predicate", "public interface Predicate<T> { boolean apply(T input); }"),
    ("mage/filter/predicate/SizePredicate", "import mage.cards.Card; public class SizePredicate implements Predicate<Card> { int n; public SizePredicate(int n) { this.n = n; } public boolean apply(Card c) { return c.size() == n; } }"),
    ("mage/filter/Filter", "import mage.filter.predicate.Predicate; import mage.cards.Card; public class Filter { List<Predicate> all = new ArrayList<>(); String message; public Filter(String message) { this.message = message; } public void add(Predicate p) { all.add(p); } public boolean match(Card c) { return all.stream().allMatch(p -> p.apply(c)); } public String getMessage() { return message; } }"),
    ("mage/filter/FilterCard", "public class FilterCard extends Filter { public FilterCard(String message) { super(message); } }"),
    ("mage/game/Game", "public class Game { public List<String> said = new ArrayList<>(); public void say(String text) { said.add(text); } public int getTurn() { return 4; } public String told() { return said.toString(); } }"),
];
const WORDS: &str = "
enum card_type = CardType: creature instant
enum subtype = SubType: bear elf
enum outcome = Outcome: benefit=Benefit damage=Damage
make card(types: [card_type], cost: mana = \"\") = new CardImpl(ownerId, setInfo, new CardType[]{$$types}, $cost)
make once(outcome: outcome) = new OneShotEffect($outcome)
mod 1 subtype(is: subtype) = $.subtype.add($is)
mod 2 power(n) = $.power = new MageInt($n)
mod 5 ability(is) = $.addAbility($is)
mod - effect(is) = $.addEffect($is)
mod 1 reads(text) = $.staticText = $text
on apply(game, source) = boolean apply(Game, Ability)
word enters(effect, may = no) = new EntersAbility($effect, $may)
word draw(n) = new DrawEffect($n)
dot say(text) = $.say($text)
";

/// A directory with these files in it, for as long as this is there.
struct Files(PathBuf);
impl Files {
    fn new(cards: &[(&str, String)]) -> Files {
        static N: AtomicUsize = AtomicUsize::new(0);
        let f = Files(std::env::temp_dir().join(format!("own-cards-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))));
        RULES.iter().for_each(|(path, java)| f.put(path, java));
        cards.iter().for_each(|(name, java)| f.put(&at(name), java));
        f
    }
    fn put(&self, path: &str, java: &str) {
        let to = self.0.join(format!("{path}.java"));
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        let package = path.rsplit_once('/').unwrap().0.replace('/', ".");
        let java = if java.starts_with("package") { java.to_string() } else { format!("package {package};\nimport java.util.*;\n{java}") };
        std::fs::write(to, java).unwrap();
    }
    fn vm(&self) -> Vm {
        Vm::new(Program::with(&[self.0.clone()], Default::default()))
    }
}
impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn at(card: &str) -> String {
    format!("mage/cards/{}/{card}", card[..1].to_lowercase())
}
fn class(card: &str) -> String {
    at(card).replace('/', ".")
}
struct Done {
    more: String,
    /// For each card its definition with the Java it stands for, or why there is none.
    cards: Vec<Result<(String, String), String>>,
}
/// Converts these cards with whatever words `more` has already.
fn converted(cards: &[(&str, String)], more: &str) -> Done {
    converted_from(Files::new(cards), cards, more)
}
fn converted_from(files: Files, cards: &[(&str, String)], more: &str) -> Done {
    let prog: Arc<Program> = Program::with(&[files.0.clone()], Default::default());
    let lib = Lib::new(&prog);
    let (more, not) = tool::add(&lib, WORDS, more, &|to| cards.iter().for_each(|(n, java)| to(&class(n), java))).unwrap();
    assert_eq!(not, Vec::<String>::new());
    let words = tool::words(&lib, WORDS, &more).unwrap();
    let cards = cards.iter().map(|(n, java)| tool::one(&lib, &words, &class(n), java)).collect();
    Done { more, cards }
}
/// The definition of one card.
fn text_of(card: &str, java: &str) -> String {
    converted(&[(card, java.into())], "").cards.remove(0).unwrap_or_else(|e| panic!("{card}: {e}")).0
}
fn refused(cards: &[(&str, String)]) -> String {
    converted(cards, "").cards.remove(0).err().unwrap_or("it was converted".into())
}
fn new(vm: &mut Vm, class: &str, a: &[V]) -> crate::vm::run::R<V> {
    vm.construct(vm.prog.clone().find_str(class).unwrap(), a)
}
fn bear(vm: &mut Vm) -> crate::vm::run::R<V> {
    let info = new(vm, "mage.cards.CardSetInfo", &[])?;
    let owner = vm.uuid();
    new(vm, &class("Bear"), &[owner, info])
}
/// What a copy of a card's own effect says, from its Java and from its definition. `own` is what that class has,
/// `made` what its constructor does and `copied` what a copy takes over.
fn plays(own: &str, made: &str, copied: &str) -> [Vec<String>; 2] {
    let effect = effect("Bear", made, own).replace("super(effect);", &format!("super(effect); {copied}"));
    let java = card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect);
    let done = converted(&[("Bear", java.clone())], "");
    let (_, back) = done.cards[0].clone().unwrap();
    [java, back].map(|java| {
        let files = Files::new(&[("Bear", java.clone())]);
        let mut vm = files.vm();
        let made = |vm: &mut Vm| {
            let game = new(vm, "mage.game.Game", &[])?;
            let card = bear(vm)?;
            let all = vm.call(&card, intern("getAbilities"), &[])?;
            let ability = vm.call(&all, intern("get"), &[V::Int(0)])?;
            let effects = vm.call(&ability, intern("getEffects"), &[])?;
            let effect = vm.call(&effects, intern("get"), &[V::Int(0)])?;
            // A copy of it, since that is what a game does with everything.
            let effect = vm.call(&effect, intern("copy"), &[])?;
            vm.call(&effect, intern("apply"), &[game.clone(), ability.clone()])?;
            vm.call(&effect, intern("apply"), &[game.clone(), ability])?;
            vm.call(&game, intern("told"), &[])
        };
        match made(&mut vm) {
            Ok(V::Str(s)) => s.trim_matches(['[', ']']).split(", ").map(String::from).collect(),
            Ok(_) => panic!("no text"),
            Err(e) => panic!("{}\n{java}", vm.describe(&e)),
        }
    })
}
/// The Java of a card with this in its constructor, and these classes besides.
fn card(name: &str, made: &str, classes: &str) -> String {
    format!(
        "package mage.cards.{};
import java.util.*;
import java.util.stream.*;
import mage.MageInt;
import mage.abilities.*;
import mage.abilities.effects.*;
import mage.cards.*;
import mage.constants.*;
import mage.filter.*;
import mage.filter.predicate.*;
import mage.game.Game;

public final class {name} extends CardImpl {{
    public {name}(UUID ownerId, CardSetInfo setInfo) {{
        super(ownerId, setInfo, new CardType[]{{CardType.CREATURE}}, \"{{1}}{{G}}\");
        {made}
    }}
    private {name}(final {name} card) {{ super(card); }}
    @Override
    public {name} copy() {{ return new {name}(this); }}
}}
{classes}",
        name[..1].to_lowercase()
    )
}
/// An effect of the card's own, with this in its constructor and besides it.
fn effect(card: &str, made: &str, own: &str) -> String {
    format!(
        "class {card}Effect extends OneShotEffect {{
    {card}Effect() {{ super(Outcome.Benefit); {made} }}
    private {card}Effect(final {card}Effect effect) {{ super(effect); }}
    @Override
    public {card}Effect copy() {{ return new {card}Effect(this); }}
    {own}
}}"
    )
}

const BEAR: &str = "package mage.cards.b;
import java.util.*;
import mage.MageInt;
import mage.abilities.*;
import mage.abilities.effects.*;
import mage.cards.*;
import mage.constants.*;
import mage.filter.*;
import mage.filter.predicate.*;
import mage.game.Game;

public final class Bear extends CardImpl {
    public Bear(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, \"{1}{G}\");
        this.subtype.add(SubType.BEAR);
        this.power = new MageInt(2);

        // When Bear enters, do something, and then draw two cards.
        Ability ability = new EntersAbility(new BearEffect());
        ability.addEffect(new DrawEffect(2));
        this.addAbility(ability);
    }
    private Bear(final Bear card) { super(card); }
    @Override
    public Bear copy() { return new Bear(this); }
}
class BearEffect extends OneShotEffect {
    private static final FilterCard filter = new FilterCard(\"small card\");
    static { filter.add(new SizePredicate(3)); }

    BearEffect() {
        super(Outcome.Benefit);
        staticText = \"do something\";
    }
    private BearEffect(final BearEffect effect) { super(effect); }
    @Override
    public BearEffect copy() { return new BearEffect(this); }
    @Override
    public boolean apply(Game game, Ability source) {
        int turns = game.getTurn();
        if (turns > 3) {
            game.say(filter.getMessage() + turns);
        }
        return twice(turns) > 1;
    }
    private static int twice(int n) { return n * 2; }
}
";
/// The same card, by somebody else.
const SAME: &str = "package mage.cards.b;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.EntersAbility;
import mage.abilities.effects.DrawEffect;
import mage.abilities.effects.OneShotEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.filter.FilterCard;
import mage.filter.predicate.SizePredicate;
import mage.game.Game;

/** @author somebody else */
public final class Bear extends CardImpl {

    private static final FilterCard smallCards = new FilterCard(\"small card\");

    static {
        // three is small
        smallCards.add(new SizePredicate(3));
    }

    public Bear(UUID id, CardSetInfo info) {
        super(id, info, new CardType[]{CardType.CREATURE}, \"{1}{G}\");
        power = new MageInt(2);
        subtype.add(SubType.BEAR);
        EntersAbility enters = new EntersAbility(new SomethingEffect(), false);
        enters.addEffect(new DrawEffect(2));
        addAbility(enters);
    }

    private Bear(final Bear old) {
        super(old);
    }

    @Override
    public Bear copy() {
        return new Bear(this);
    }

    static class SomethingEffect extends OneShotEffect {

        private static int twice(int number) {
            return number * 2;
        }

        @Override
        public boolean apply(Game table, Ability why) {
            int now = table.getTurn();
            if (now > 3)
                table.say(smallCards.getMessage() + now);
            return twice(now) > 1;
        }

        SomethingEffect() {
            super(Outcome.Benefit);
            this.staticText = \"do \" + \"something\";
        }

        private SomethingEffect(final SomethingEffect old) {
            super(old);
        }

        @Override
        public SomethingEffect copy() {
            return new SomethingEffect(this);
        }
    }
}
";

const BEARS_TEXT: &str = "\
card([creature], {1}{G})
  subtype(bear)
  power(2)
  ability(enters(part1()))
    effect(draw(2))

part1 = once(benefit)
  reads(\"do something\")
  on apply
    a: int = game.turn()
    if a > 3
      game.say((filter_card(\"small card\") with [add(size_predicate(3))]).message() + a)
    give part1.my_twice(a) > 1
  on my_twice(a: int): int static
    give a * 2
";

#[test]
fn the_same_card_from_another_hand_gives_the_same_text() {
    assert_eq!(text_of("Bear", BEAR), BEARS_TEXT);
    assert_eq!(text_of("Bear", SAME), BEARS_TEXT);
}

#[test]
fn a_change_shows_only_where_it_was_made() {
    let changed = |from: &str, to: &str| -> Vec<(String, String)> {
        assert!(BEAR.contains(from), "{from}");
        let now = text_of("Bear", &BEAR.replace(from, to));
        assert_eq!(now.lines().count(), BEARS_TEXT.lines().count());
        BEARS_TEXT.lines().zip(now.lines()).filter(|(a, b)| a != b).map(|(a, b)| (a.trim().into(), b.trim().into())).collect()
    };
    assert_eq!(changed("DrawEffect(2)", "DrawEffect(3)"), [("effect(draw(2))".into(), "effect(draw(3))".into())]);
    assert_eq!(changed("MageInt(2)", "MageInt(5)"), [("power(2)".into(), "power(5)".into())]);
    assert_eq!(changed("turns > 3", "turns >= 3"), [("if a > 3".into(), "if a >= 3".into())]);
    // What stands after it stays where it was, since a game asks and does things in this order.
    let two = |a: u8, b: u8| text_of("Bear", &BEAR.replace("new DrawEffect(2)", &format!("new DrawEffect({a}));\n ability.addEffect(new DrawEffect({b})")));
    for (a, b) in [(1, 2), (2, 1)] {
        let text = two(a, b);
        assert!(text.contains(&format!("effect(draw({a}))\n    effect(draw({b}))")), "{text}");
    }
}

#[test]
fn nothing_changes_places_with_what_looks_at_the_card() {
    let made = |java: &str| -> Vec<String> { text_of("Bear", &card("Bear", java, "")).lines().skip(1).map(|l| l.trim().into()).collect() };
    let two = "this.power = new MageInt(2); this.subtype.add(SubType.BEAR);";
    assert_eq!(made(two), ["subtype(bear)", "power(2)"]);
    let looks = "this.addAbility(new EntersAbility(new CardEffect(this)));";
    assert_eq!(made(&format!("{looks} {two}")), ["ability(enters(card_effect(this)))", "subtype(bear)", "power(2)"]);
    assert_eq!(made(&format!("{two} {looks}")), ["subtype(bear)", "power(2)", "ability(enters(card_effect(this)))"]);
}

#[test]
fn what_is_told_by_itself_is_not_made_again() {
    let own = "Effect effect = new DrawEffect(1); effect.setText(effect.getText() + \"!\"); this.addAbility(new EntersAbility(effect));";
    let text = text_of("Bear", &card("Bear", own, ""));
    assert!(text.contains("itself."), "{text}");
    assert_eq!(text.matches("draw(1)").count(), 1, "{text}");
}

/// Some cards that need words which nobody has written yet.
fn needy() -> Vec<(&'static str, String)> {
    let elf = "game.say(\"\" + Collections.max(Arrays.asList(1, game.getTurn()))); return true;";
    vec![
        ("Bear", BEAR.to_string()),
        ("Elf", card("Elf", "this.addAbility(new EntersAbility(new ElfEffect()));", &effect("Elf", "", &format!("public boolean apply(Game game, Ability source) {{ {elf} }}")))),
        ("Small", card("Small", "this.addAbility(new EntersAbility(new DrawEffect(1).setText(\"one\")));", "")),
    ]
}

#[test]
fn words_are_only_ever_added() {
    let cards = needy();
    let all = converted(&cards, "");
    assert!(tool::rows_of(&all.more).count() > 3, "{}", all.more);
    // In whatever order the cards come, the words are the same.
    let back: Vec<_> = cards.iter().rev().cloned().collect();
    assert_eq!(converted(&back, "").more, all.more);
    // With the words there, nothing is left to add.
    assert_eq!(converted(&cards, &all.more).more, all.more);
    // One card's words stay as they are when more cards come.
    for one in &cards {
        let first = converted(std::slice::from_ref(one), "");
        let then = converted(&cards, &first.more);
        let gone: Vec<&str> = tool::rows_of(&first.more).filter(|r| !tool::rows_of(&then.more).any(|t| t == *r)).collect();
        assert_eq!(gone, Vec::<&str>::new());
        let at = cards.iter().position(|c| c == one).unwrap();
        assert_eq!(then.cards[at], first.cards[0]);
    }
}

#[test]
fn a_card_stays_as_it_is_when_xmage_gives_a_constructor_more_to_say() {
    let twice = "Ability a = new EntersAbility(new DrawEffect(1), true); a.addEffect(new DrawEffect(2)); this.addAbility(a); this.addAbility(new EntersAbility(new SizeEffect(3)));";
    let cards = [("Bear", card("Bear", twice, "class Unused { }"))];
    // `enters` was written by a person, and the tool made up what the other one is called.
    let old = |f: &Files| f.put("mage/abilities/effects/SizeEffect", "import mage.constants.Outcome; public class SizeEffect extends DrawEffect { public SizeEffect(int size) { super(size); } }");
    let new = |f: &Files| {
        f.put("mage/abilities/effects/SizeEffect", "import mage.constants.Outcome; public class SizeEffect extends DrawEffect { public SizeEffect(int size) { this(size, \"any\"); } public SizeEffect(int size, String of) { super(size); } }");
        let enters = RULES.iter().find(|r| r.0 == "mage/abilities/EntersAbility").unwrap().1;
        let now = enters.replace("boolean may) { effects", "boolean may) { this(effect, may, null); } public EntersAbility(Effect effect, boolean may, String text) { effects");
        assert_ne!(now, enters);
        f.put("mage/abilities/EntersAbility", &now);
    };
    let over = |change: &dyn Fn(&Files), more: &str| {
        let files = Files::new(&cards);
        change(&files);
        let done = converted_from(files, &cards, more);
        (done.cards[0].clone().unwrap().0, done.more)
    };
    let (text, more) = over(&old, "");
    assert!(text.contains("ability(enters(draw(1), yes))\n    effect(draw(2))\n  ability(enters(size_effect(3)))"), "{text}");
    assert_eq!(over(&new, &more), (text, more));
}

#[test]
fn one_word_stands_for_all_constructors_that_come_down_to_the_same() {
    let over = |others: &str, uses: &str, more: &str| {
        let cards = [("Bear", card("Bear", &format!("this.addAbility(new EntersAbility(new SizeEffect({uses})));"), ""))];
        let files = Files::new(&cards);
        files.put("mage/abilities/effects/SizeEffect", &format!("public class SizeEffect extends DrawEffect {{ {others} public SizeEffect(int size) {{ this(size, \"any\"); }} public SizeEffect(int size, String of) {{ super(size); }} }}"));
        let done = converted_from(files, &cards, more);
        let text = done.cards[0].clone().unwrap().0;
        (text.lines().last().unwrap().trim().to_string(), tool::rows_of(&done.more).filter(|r| r.contains("SizeEffect")).count())
    };
    let long = "word a_size(size, of) = new SizeEffect($size, $of)\n";
    assert_eq!(over("", "3", long), ("ability(enters(a_size(3, \"any\")))".into(), 1));
    // What makes a copy takes one thing too, but no card uses that.
    let copy = "protected SizeEffect(final SizeEffect effect) { super(effect); }";
    let (text, words) = over(copy, "Collections.max(Arrays.asList(1, 3))", long);
    assert!(text.starts_with("ability(enters(a_size(") && text.ends_with(", \"any\")))") && words == 1, "{text}");
    assert_eq!(over(copy, "3, \"any\"", "word size(size) = new SizeEffect($size)\n"), ("ability(enters(size(3)))".into(), 1));
    // Of several, the one that has the least to say.
    assert_eq!(over("", "3", &format!("{long}word size(size) = new SizeEffect($size)\n")), ("ability(enters(size(3)))".into(), 2));
    // Two that take as many things may come down to something else. Then it is said which one this is, and
    // where nobody can tell, the word stands for neither.
    let of = "public SizeEffect(String of) { this(0, of); }";
    assert_eq!(over(of, "3", long), ("ability(enters(a_size(3, \"any\")))".into(), 1));
    assert_eq!(over(of, "\"small\"", long), ("ability(enters(a_size(0, \"small\")))".into(), 1));
    let (text, words) = over(of, "String.valueOf(3)", long);
    assert!(!text.contains("a_size") && words == 2, "{text}");
}

#[test]
fn a_new_value_of_an_enum_gets_its_word_and_the_others_keep_theirs() {
    let says = |how: &str| format!("public boolean apply(Game game, Ability source) {{ game.say(\"\" + How.{how}); return true; }}");
    let one = |name: &'static str, how: &str| (name, card(name, &format!("this.addAbility(new EntersAbility(new {name}Effect()));"), &effect(name, "", &says(how))));
    let (bear, elf) = (one("Bear", "Slow"), one("Elf", "very_fast"));
    let with = |values: &str, cards: &[(&str, String)], more: &str| {
        let files = Files::new(cards);
        files.put("mage/constants/How", &format!("public enum How {{ {values} }}"));
        converted_from(files, cards, more)
    };
    let first = with("Slow, Fast", std::slice::from_ref(&bear), "");
    let row = "enum how = How: slow=Slow fast=Fast";
    assert!(tool::rows_of(&first.more).any(|r| r == row), "{}", first.more);
    let then = with("Slow, VeryFast, very_fast, Fast", &[bear, elf], &first.more);
    assert_eq!(then.cards[0], first.cards[0]);
    let rows: Vec<&str> = tool::rows_of(&then.more).filter(|r| r.starts_with("enum")).collect();
    assert_eq!(rows, ["enum how = How: VeryFast=VeryFast very_fast=very_fast", row]);
    assert!(then.cards[1].clone().unwrap().0.contains("how.very_fast"));
    // Nor does it take the word that an old one has.
    let (bear, elf) = (one("Bear", "very_fast"), one("Elf", "VeryFast"));
    let first = with("very_fast, Fast", std::slice::from_ref(&bear), "");
    let then = with("very_fast, Fast, VeryFast", &[bear, elf], &first.more);
    assert_eq!(then.cards[0], first.cards[0]);
    assert!(then.cards[1].clone().unwrap().0.contains("how.VeryFast"));
}

#[test]
fn a_card_does_the_same_from_its_definition() {
    let apply = |body: &str| format!("public boolean apply(Game game, Ability source) {{ {body} return true; }}");
    let cases: Vec<(String, &[&str])> = vec![
        // One thing for all copies and all uses of it, as the Java has it.
        ("private static final Map<String, Integer> seen = new HashMap<>();".to_string() + &apply("seen.put(\"k\" + seen.size(), 1); game.say(\"seen \" + seen.size());"), &["seen 1", "seen 2"]),
        // The game knows it by an id, so it can't be made anew wherever it is used.
        ("private static final DrawEffect one = new DrawEffect(1);".to_string() + &apply("Object a = one; Object b = one; game.say(\"one \" + (a == b));"), &["one true", "one true"]),
        // What a class sets up by itself is there in a copy too.
        ("private final List<String> own = new ArrayList<>(); { own.add(\"x\"); }".to_string() + &apply("own.add(\"y\"); game.say(\"own \" + own.size());"), &["own 2", "own 3"]),
        (apply("switch (game.getTurn()) { case 1: game.say(\"one\"); break; case 4: game.say(\"four\"); case 5: game.say(\"five\"); break; default: game.say(\"other\"); }"), &["four", "five", "four", "five"]),
        (apply("for (int i = 0; i < 5; i++) { if (i == 1) { continue; } if (i == 3) { break; } game.say(\"i\" + i); }"), &["i0", "i2", "i0", "i2"]),
        (apply("int n = 3; while (n > 0) { n -= 2; } do { n += 5; } while (n < 6); do { n++; } while (n < 6); game.say(\"n\" + n);"), &["n10", "n10"]),
        (apply("int a = 7; int b = a - (3 - 1); int c = (a + b) * 2; int d = a - 3 - 1; game.say(b + \"/\" + c + \"/\" + d + \"/\" + (a > b ? \"more\" : \"less\") + (1 + 2) + 1 + 2);"), &["5/24/3/more312", "5/24/3/more312"]),
        (apply("int bits = (1 << 4) | 3; game.say(\"\" + (bits >> 1) + (bits & 2) + (-bits >>> 28));"), &["9215", "9215"]),
        (apply("String all = Stream.of(3, 1, 2).filter(n -> n > 1).map(n -> { int twice = n * 2; return \"v\" + twice; }).collect(Collectors.joining(\"+\")); game.say(all);"), &["v6+v4", "v6+v4"]),
        ("private int times = 0; private int more(int by) { times += by; return times; }".to_string() + &apply("game.say(\"t\" + more(1) + more(2));"), &["t13", "t46"]),
        (apply("int z = 0; if ((z = game.getTurn()) != 3) { game.say(\"z\" + z); }"), &["z4", "z4"]),
        // The one for all others goes on through both of those after it.
        (apply("switch (game.getTurn()) { default: game.say(\"a\"); case 1: game.say(\"b\"); case 2: game.say(\"c\"); break; }"), &["a", "b", "c", "a", "b", "c"]),
        // The switch inside can be left, and then the one around it goes on.
        (apply("switch (game.getTurn()) { case 4: switch (game.getTurn()) { case 4: if (game.getTurn() > 3) { break; } return true; default: return true; } case 5: game.say(\"five\"); }"), &["five", "five"]),
        // Each of these is one thing, wherever it is used.
        ("private static final UUID id = UUID.randomUUID();".to_string() + &apply("game.say(\"id \" + id.equals(id));"), &["id true", "id true"]),
        ("private static final DrawEffect[] some = {new DrawEffect(1)};".to_string() + &apply("Object a = some[0]; Object b = some[0]; game.say(\"some \" + (a == b));"), &["some true", "some true"]),
        ("private static final List<String> seen = new ArrayList<>();".to_string() + &apply("List<String> all = seen; all.add(\"x\"); game.say(\"seen \" + seen.size());"), &["seen 1", "seen 2"]),
        // A filter can be written wherever it is used, unless something is done to it, by whatever name.
        ("private static final FilterCard filter = new FilterCard(\"x\");".to_string() + &apply("FilterCard f = game.getTurn() > 3 ? filter : null; f.add(new SizePredicate(1)); game.say(\"asks \" + filter.all.size());"), &["asks 1", "asks 2"]),
        ("private static final FilterCard filter = new FilterCard(\"x\");".to_string() + &apply("FilterCard f = filter; FilterCard g = f; g.add(new SizePredicate(1)); game.say(\"asks \" + filter.all.size());"), &["asks 1", "asks 2"]),
        ("private static final FilterCard filter = new FilterCard(\"x\");".to_string() + &apply("Arrays.asList(new SizePredicate(1), new SizePredicate(2)).forEach(filter::add); game.say(\"asks \" + filter.all.size());"), &["asks 2", "asks 4"]),
        ("private static final FilterCard filter = new FilterCard(\"x\");".to_string() + &apply("Arrays.asList(1).forEach(i -> { FilterCard f = filter; f.add(new SizePredicate(i)); }); game.say(\"asks \" + filter.all.size());"), &["asks 1", "asks 2"]),
        // What something makes for a constant is made once too, and what it needs is there before it.
        ("private static final String key = \"k\" + UUID.randomUUID();".to_string() + &apply("game.say(\"key \" + key.equals(key));"), &["key true", "key true"]),
        ("private static final List<UUID> all = Arrays.asList(Ids.id); static class Ids { static final UUID id = UUID.randomUUID(); }".to_string() + &apply("game.say(\"in \" + all.contains(Ids.id));"), &["in true", "in true"]),
        (apply("Object o = source; if (o instanceof EntersAbility && !(o instanceof Card)) { EntersAbility it = (EntersAbility) o; game.say(\"effects \" + it.getEffects().size()); }"), &["effects 1", "effects 1"]),
    ];
    for (own, says) in cases {
        let [java, ours] = plays(&own, "", "");
        assert_eq!(java, says, "the test itself is wrong: {own}");
        assert_eq!(ours, says, "{own}");
    }
    // A copy has what the first one was given, or not, as the Java has it.
    let own = "private int n;".to_string() + &apply("game.say(\"n\" + n);");
    assert_eq!(plays(&own, "this.n = 5;", "this.n = effect.n;"), [["n5", "n5"], ["n5", "n5"]]);
    assert_eq!(plays(&own, "this.n = 5;", ""), [["n0", "n0"], ["n0", "n0"]]);
    // What a field gets from another has to be there by then.
    let own = "private String text;".to_string() + &apply("game.say(text);");
    assert_eq!(plays(&own, "staticText = \"first\"; this.text = staticText; staticText = \"then\";", "this.text = effect.text;"), [["first", "first"], ["first", "first"]]);
    // And what looks at a field before it is set finds nothing there.
    let own = "private int n; private String text; private void note() { this.text = \"n\" + n; }".to_string() + &apply("game.say(text);");
    assert_eq!(plays(&own, "this.note(); this.n = 5;", "this.text = effect.text;"), [["n0", "n0"], ["n0", "n0"]]);
    assert_eq!(plays(&own, "this.n = 5; this.note();", "this.text = effect.text;"), [["n5", "n5"], ["n5", "n5"]]);
}

#[test]
fn two_cards_are_told_apart_by_anything_that_they_consist_of() {
    let seen = |made: &str, classes: &str| {
        let files = Files::new(&[("Bear", card("Bear", made, classes))]);
        let mut vm = files.vm();
        let card = bear(&mut vm).unwrap_or_else(|e| panic!("{}", vm.describe(&e)));
        same::look(&mut vm, &class("Bear"), &card).unwrap()
    };
    let draws = |n: u8| seen(&format!("this.addAbility(new EntersAbility(new DrawEffect({n})));"), "");
    assert_eq!(draws(1).differs(&draws(1)), None);
    assert_eq!(draws(1).differs(&draws(2)).unwrap(), "amount = Int(1) and amount = Int(2)");
    // What its own classes and their fields are called is nothing about a card.
    let own = |name: &str, on: &str, field: &str, n: u8| {
        let class = format!("class {name} extends {on} {{ private int {field} = {n}; {name}() {{ super(new DrawEffect(1)); }} {name}({name} o) {{ super(o); this.{field} = o.{field}; }} public {name} copy() {{ return new {name}(this); }} }}");
        seen(&format!("this.addAbility(new {name}());"), &format!("abstract class Built extends EntersAbility {{ Built(Effect e) {{ super(e); }} Built(Built o) {{ super(o); }} }} {class}"))
    };
    let first = own("BearAbility", "EntersAbility", "left", 1);
    assert_eq!(first.differs(&own("OtherAbility", "EntersAbility", "times", 1)), None);
    assert_eq!(first.differs(&own("BearAbility", "EntersAbility", "left", 2)).unwrap(), "my0 = Int(1) and my0 = Int(2)");
    // What they are built on is.
    let effect = |on: &str, made: &str| seen("this.addAbility(new EntersAbility(new BearEffect()));", &format!("class BearEffect extends {on} {{ BearEffect() {{ super({made}); }} BearEffect(BearEffect e) {{ super(e); }} public BearEffect copy() {{ return new BearEffect(this); }} public boolean apply(Game game, Ability source) {{ return true; }} }}"));
    assert!(effect("OneShotEffect", "Outcome.Benefit").differs(&effect("DrawEffect", "1")).unwrap().contains("DrawEffect"));
    // Two things that are alike are not one thing in two places.
    let twice = |second: &str| seen(&format!("Effect e = new DrawEffect(1); EntersAbility a = new EntersAbility(e); a.addEffect({second}); this.addAbility(a);"), "");
    assert_eq!(twice("e").differs(&twice("e")), None);
    assert!(twice("e").differs(&twice("new DrawEffect(1)")).unwrap().starts_with("held in several places"));
}

#[test]
fn a_card_is_played_from_its_definition_if_it_has_one() {
    let files = Files::new(&[("Bear", card("Bear", "this.power = new MageInt(2);", ""))]);
    // The words that come with the engine say more of a card than this small library knows.
    files.put("mage/constants/SpellAbilityType", "public enum SpellAbilityType { BASE }");
    let whole = RULES.iter().find(|r| r.0 == "mage/cards/CardImpl").unwrap().1;
    files.put("mage/cards/CardImpl", &whole.replace("protected CardImpl(final", "protected CardImpl(UUID ownerId, CardSetInfo setInfo, CardType[] types, String costs, SpellAbilityType kind) { } protected CardImpl(final"));
    let power = |own: Definitions| {
        let prog = Program::with(&[files.0.clone()], own);
        prog.take_notes();
        let mut vm = Vm::new(prog.clone());
        let known = prog.find_str(&class("Bear")).is_some();
        let made = known.then(|| bear(&mut vm).unwrap_or_else(|e| panic!("{}", vm.describe(&e))));
        let seen = made.map(|c| same::look(&mut vm, &class("Bear"), &c).unwrap().text.lines().find(|l| l.trim().starts_with("n = ")).unwrap().trim().to_string());
        // That the engine mends what this library does not have is nothing about the card.
        (seen, prog.noted().into_iter().filter(|n| !n.starts_with("mage.cards.CardImpl: ")).collect::<Vec<_>>())
    };
    let own = |def: &'static str| Definitions::from_iter([(intern(&class("Bear")), def.into())]);
    assert_eq!(power(Definitions::default()), (Some("n = Int(2)".into()), vec![]));
    assert_eq!(power(own("card([creature], {1}{G})\n  power(3)\n")), (Some("n = Int(3)".into()), vec![]));
    // One that nobody can read is a card that is not there, and it is said why.
    let (none, why) = power(own("card([creature], {1}{G})\n  strength(3)\n"));
    assert_eq!((none, why.len()), (None, 1));
    assert!(why[0].contains("strength"), "{why:?}");
}

#[test]
fn a_directory_of_definitions_is_read_or_refused() {
    let files = Files::new(&[]);
    let dir = files.0.join("own");
    assert_eq!(definitions_in(&dir).unwrap_err(), "it is not a directory");
    std::fs::create_dir_all(dir.join("xmage")).unwrap();
    assert_eq!(definitions_in(&dir.join("xmage")).unwrap().len(), 0);
    let bear = class("Bear");
    assert_eq!(tool::keep(&dir.join("xmage"), &bear, Some("card([creature])\n")), Ok(false));
    std::fs::write(dir.join("xmage/README.md"), "about them").unwrap();
    let there = definitions_in(&dir.join("xmage")).unwrap();
    assert_eq!(there, Definitions::from_iter([(intern(&bear), "card([creature])\n".into())]));
    // The directory above has no definitions, and would play everything from XMage's Java without a word.
    assert_eq!(definitions_in(&dir).unwrap_err(), "there is something in it, but no definitions");
    // A card that is not converted any more has no definition any more either.
    assert_eq!(tool::keep(&dir.join("xmage"), &bear, None), Ok(true));
    assert_eq!(tool::keep(&dir.join("xmage"), &bear, None), Ok(false));
    assert!(!dir.join("xmage/b/Bear.card").exists());
}

#[test]
fn a_definition_that_fell_behind_is_named() {
    let all = |cards: &[(&str, &'static str)]| Definitions::from_iter(cards.iter().map(|(c, d)| (intern(c), (*d).into())));
    let now = all(&[("Bear", "power(2)"), ("Boar", "power(3)"), ("Elf", "power(1)")]);
    assert_eq!(tool::behind(&all(&[("Bear", "power(2)")]), &now), Vec::<String>::new());
    let say = |c: &str| format!("the definition of {c} is not what `convert` writes now");
    assert_eq!(tool::behind(&all(&[("Bear", "power(2)"), ("Boar", "power(2)"), ("Ant", "power(1)")]), &now), [say("Ant"), say("Boar")]);
}

#[test]
fn a_card_that_the_engine_mends_is_not_converted_without_that() {
    let all = crate::vm::ours::PATCHES;
    let p = all.iter().find(|p| p.class.starts_with("mage.cards.") && p.times == 1 && all.iter().filter(|o| o.class == p.class).count() == 1).unwrap();
    assert_eq!(tool::mended(p.class, format!("a {} b", p.from)), Ok(format!("a {} b", p.to)));
    assert!(tool::mended(p.class, "XMage wrote it another way".into()).unwrap_err().contains("is there 0 times, not 1"));
    assert_eq!(tool::mended("mage.cards.b.Bear", "as it is".into()), Ok("as it is".into()));
}

#[test]
fn what_cannot_be_said_is_left_to_xmage() {
    let body = |b: &str| vec![("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", &format!("public boolean apply(Game game, Ability source) {{ {b} return true; }}"))))];
    assert_eq!(refused(&body("game.say(\"a\");")), "it was converted");
    assert_eq!(refused(&body("top: for (;;) { for (;;) { break top; } }")), "BearEffect: a jump to a label");
    assert_eq!(refused(&body("try { game.say(\"a\"); } catch (RuntimeException e) { }")), "BearEffect: a try");
    // A class inside another may use what only that one has, and a part of its own has no such thing around it.
    let inside = |of: &str, uses: &str| {
        let own = format!("int left = 2; public boolean apply(Game game, Ability source) {{ return new Inside().get() > 1; }} class Inside{of} {{ int mine = 3; int get() {{ return {uses}; }} }}");
        refused(&[("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", &own)))])
    };
    assert_eq!(inside("", "mine"), "it was converted");
    assert_eq!(inside("", "left"), "Inside: whose left is meant?");
    assert_eq!(inside(" extends MageInt", "n"), "it was converted");
    assert_eq!(inside(" extends MageInt", "left"), "Inside: whose left is meant?");
    // These would be played, and wrongly.
    let of = |own: &str, made: &str| refused(&[("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", made, &format!("{own} public boolean apply(Game game, Ability source) {{ return true; }}"))))]);
    assert_eq!(of("private static final double half = 0.5; double get() { return half; }", ""), "it was converted");
    assert_eq!(of("private static final double half = 2; double get() { return 5 / half; }", ""), "BearEffect: what is given as double is another kind of number");
    assert_eq!(of("private static final double half; static { half = 2; } double get() { return 5 / half; }", ""), "BearEffect: what is given as double is another kind of number");
    assert_eq!(of("private static final Integer one = 1; void less(List<Integer> all) { all.remove(one); }", ""), "BearEffect: what is given as Integer is another kind of number");
    assert_eq!(of("private static final UUID id = UUID.randomUUID(); private static final List<UUID> all = Arrays.asList(id); boolean is() { return all.contains(id); }", ""), "BearEffect: id is one thing, and part of another");
    assert_eq!(of("private static final UUID id = UUID.randomUUID(); private static final List<UUID> all = new ArrayList<>(); static { all.add(id); } boolean is() { return all.contains(id); }", ""), "BearEffect: id is one thing, and part of another");
    assert_eq!(of("private int n; private int m;", "int k = n; this.n = 7; this.m = k;"), "BearEffect: something holds what my1 was before");
    let twice = |made: &str| of("private Effect one; private Effect two; private Object three;", &format!("this.one = new DrawEffect(1); {made}"));
    assert_eq!(twice("Effect b = new DrawEffect(2); this.two = b; this.three = b;"), "it was converted");
    assert_eq!(twice("Object b = new EntersAbility(this.one); this.two = null; this.three = Arrays.asList(b, b);"), "BearEffect: something for several places that looks at the class itself");
    let with = |made: &str, classes: &str| refused(&[("Bear", card("Bear", &format!("{made} this.addAbility(new EntersAbility(new DrawEffect(1)));"), classes))]);
    assert_eq!(with("Effect e = new DrawEffect(1); this.abilities.forEach(a -> a.addEffect(e));", ""), "a function that holds something made before it");
    let predicate = |made: &str, own: &str| with(&format!("FilterCard f = new FilterCard(\"x\"); f.add({made}); this.addAbility(new EntersAbility(new CardsEffect(f)));"), &format!("class BearPredicate<T> implements Predicate<Card> {{ int n; {own} public boolean apply(Card c) {{ return n > 0; }} }}"));
    assert_eq!(predicate("new BearPredicate(1)", "BearPredicate() { this.n = 1; } BearPredicate(int n) { this.n = n; }"), "it was converted");
    assert_eq!(predicate("new BearPredicate<>()", "BearPredicate() { this.n = 1; } BearPredicate(int n) { this.n = n; }"), "BearPredicate: none of its constructors is called");
    assert_eq!(predicate("new BearPredicate(1)); f.add(new BearPredicate<>()", "BearPredicate() { this(1); } BearPredicate(int n) { this.n = n; }"), "it was converted");
    assert_eq!(predicate("new BearPredicate(1)); f.add(new BearPredicate<>()", "BearPredicate() { this.n = 1; } BearPredicate(int n) { this.n = n; }"), "cannot be read back: card: part1 is made from 1 things, and gets 0");
    let asks = "BearPredicate: a copy that nothing it is built on asks for";
    assert_eq!(predicate("new BearPredicate(1)", "BearPredicate(int n) { this.n = n; } BearPredicate(BearPredicate p) { this.n = p.n; } public BearPredicate copy() { return new BearPredicate(this); }"), asks);
    assert_eq!(predicate("new BearPredicate(1)", "BearPredicate(int n) { this.n = n; } public BearPredicate copy() { return new BearPredicate(n); }"), asks);
    assert_eq!(with("this.addAbility(new EntersAbility(new OtherEffect()));", &(effect("Bear", "", "public boolean apply(Game game, Ability source) { return true; }") + "class OtherEffect extends BearEffect { }")), "OtherEffect: built on another class of the card's own");
}

#[test]
fn a_definition_that_is_wrong_says_so() {
    let read = |def: &str| text::read(table(), def).map(|_| ()).err().unwrap_or("it was read".into());
    let on = |lines: &str| read(&format!("card([creature], {{1}}{{G}})\n  power(2)\n  ability(when_enters(part1()))\n\npart1 = once(benefit)\n  my1: int = 3\n  on apply\n{lines}\n"));
    assert_eq!(on("    let_go: int = my1 + 1\n    give let_go > 1"), "it was read");
    assert_eq!(on("    give draww"), "part1: on apply: nothing is called draww here");
    assert_eq!(on("    if yes\n      a: int = 1\n    give a > 1"), "part1: on apply: nothing is called a here");
    assert_eq!(on("    give my2"), "part1: on apply: nothing is called my2 here");
    assert_eq!(on("    case 1\n      give yes"), "part1: on apply: a case without its switch");
    assert_eq!(on("    switch my1\n      case 1\n        give yes"), "it was read");
    assert_eq!(on("     give yes"), "line 8: it is neither at one depth nor at the next: give yes");
    assert_eq!(on("    give my1 > 3000000000"), "line 8: a wrong number: give my1 > 3000000000");
    assert_eq!(on("    give my1 > 2147483648"), "line 8: a wrong number: give my1 > 2147483648");
    assert_eq!(on("    give my1 > -2147483648"), "it was read");
    assert_eq!(on("    give not (this is card)"), "it was read");
    assert_eq!(on("    give not this is card"), "line 8: what is not so belongs in parentheses: give not this is card");
    assert_eq!(on("    give itself"), "part1: on apply: nothing is called itself here");
    assert_eq!(on("    give this.my1 > 1"), "it was read");
    assert_eq!(on("    give this.my_way()"), "part1: on apply: nothing has a my_way");
    assert_eq!(on(" \n    give yes"), "it was read");
    let line = |l: &str| read(&format!("card([creature], {{1}}{{G}})\n  {l}\n"));
    assert_eq!(line("ability(when_enters(part1()))"), "card: there is no part1");
    let part = |given: &str, first: &str| read(&format!("card([creature], {{1}}{{G}})\n  ability(when_enters(part1{given}))\n\npart1(a: int) = once(benefit)\n  my1: int = {first}\n  my1 = a\n  on apply\n    give my1 > 1\n"));
    assert_eq!(part("(2)", "1"), "it was read");
    assert_eq!(part("()", "1"), "card: part1 is made from 1 things, and gets 0");
    assert_eq!(part("(2)", "a"), "part1: nothing is called a here");
    assert_eq!(line("ability(when_enters(draw(2)))"), "it was read");
    assert_eq!(line("ability(when_enters(draw(2, n: 3)))"), "line 2: draw is told its n twice: ability(when_enters(draw(2, n: 3)))");
    assert_eq!(line("no_copy at all"), "line 2: nothing belongs before Id(\"at\"): no_copy at all");
    assert_eq!(line("spell with [effect(draw(3))]"), "line 2: what is done to a part belongs on the lines below it: spell with [effect(draw(3))]");
}

#[test]
fn a_card_whose_class_another_one_uses_stays_as_it_is() {
    let one = |name: &str, uses: &str| card(name, &format!("this.addAbility(new EntersAbility(new {uses}()));"), &effect(name, "", "public boolean apply(Game game, Ability source) { return true; }"));
    let (bear, boar) = (("Bear", one("Bear", "BearEffect")), ("Boar", one("Boar", "BoarEffect")));
    assert_eq!(refused(&[bear.clone(), boar]), "it was converted");
    assert_eq!(refused(&[bear.clone(), ("Boar", one("Boar", "BearEffect"))]), "another card uses what is in the file of this one");
    // Of two that have a class by that name nobody knows which is meant, whichever is read first.
    let (more, bull) = (one("Boar", "BoarEffect") + &effect("Bear", "", ""), ("Bull", one("Bull", "BearEffect")));
    for cards in [[bear.clone(), ("Boar", more.clone()), bull.clone()], [("Boar", more.clone()), bear.clone(), bull.clone()]] {
        assert_eq!(refused(&cards), "another card uses what is in the file of this one");
    }
}

#[test]
fn the_definitions_that_come_with_the_engine_are_as_the_tool_writes_them() {
    let shown = crate::vm::ours::definitions().iter().find(|d| d.0.ends_with(".Mulldrifter")).unwrap().1;
    assert!(include_str!("../../cards/xmage/README.md").contains(&format!("```\n{shown}```")));
    let all = super::definitions();
    assert!(all.len() > 30);
    for (class, def) in all {
        let card = text::read(table(), &def).unwrap_or_else(|e| panic!("{class}: {e}"));
        assert_eq!(text::write(table(), &card), *def, "{class}");
    }
}

#[test]
fn a_method_has_a_name_for_each_thing_that_it_is_given() {
    let read = |row: &str| Words::read(row).map(|w| w.ons.len()).map_err(|e| e.contains("not a name for each type"));
    assert_eq!(read("on apply(game, source) = boolean apply(Game, Ability)"), Ok(1));
    assert_eq!(read("on apply(game) = boolean apply(Game, Ability)"), Err(true));
}

#[test]
fn no_word_can_be_taken_for_something_else() {
    let w = table();
    let free: Vec<&String> = w.rows.iter().filter(|r| matches!(r.sort, Sort::Word)).map(|r| &r.word).chain(w.enums.iter().map(|e| &e.word)).collect();
    assert!(free.len() > 3000);
    let wrong = |n: &&&String| propose::unfit(n) || w.ons.iter().any(|o| o.params.contains(n));
    assert_eq!(free.iter().filter(wrong).collect::<Vec<_>>(), Vec::<&&String>::new());
    // Nor may a new one be what a line can begin with, or what stands between two values. `static` comes only
    // after a type, where no word can be.
    let said: Vec<&str> = include_str!("text.rs").split(".eat(\"").skip(1).filter_map(|s| s.split('"').next()).filter(|s| s.starts_with(|c: char| c.is_ascii_lowercase())).collect();
    assert!(said.contains(&"own_copy") && said.len() > 20, "{said:?}");
    assert_eq!(said.into_iter().filter(|s| *s != "static" && !propose::unfit(s)).collect::<Vec<_>>(), Vec::<&str>::new());
}
