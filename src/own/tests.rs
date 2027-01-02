//! The converter against a small library that is laid out like XMage's, so that nothing has to be there.
use super::lib::Lib;
use super::card::{Card, Part};
use super::tree::{St, X};
use super::words::{table, Sort, Words};
use super::{definitions_in, java, propose, readable, same, stale, text, tool, Definitions};
use crate::java::sym::intern;
use crate::vm::program::Program;
use crate::vm::run::Vm;
use crate::vm::value::V;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

const RULES: &[(&str, &str)] = &[
    ("mage/MageInt", "public class MageInt { private static class FilterCard { } private enum Size { least, LARGE } private int hidden; protected int n; public MageInt(int n) { this.n = n; } }"),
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
    ("mage/abilities/effects/AsksEffect", "import mage.filter.FilterCard; import mage.game.Game; import mage.abilities.Ability; public class AsksEffect extends DrawEffect { java.util.function.Supplier<FilterCard> of; public AsksEffect(java.util.function.Supplier<FilterCard> of) { super(1); this.of = of; } protected AsksEffect(final AsksEffect effect) { super(effect); this.of = effect.of; } public boolean apply(Game game, Ability source) { game.say(\"asks \" + of.get().all.size()); return true; } }"),
    ("mage/abilities/effects/PairEffect", "import mage.filter.FilterCard; public class PairEffect extends DrawEffect { public PairEffect(int n, FilterCard filter) { this(n, true, filter); } public PairEffect(int n, boolean all) { this(n, all, null); } public PairEffect(int n, boolean all, FilterCard filter) { super(n); } }"),
    ("mage/filter/AsksFirst", "public abstract class AsksFirst { public Object got; public static int least = 3; public static class Inside { } public static int some() { return 2; } public int some(int n) { return n; } public AsksFirst() { this.got = first(); } public abstract Object first(); }"),
    ("mage/abilities/effects/CardEffect", "import mage.cards.Card; public class CardEffect extends DrawEffect { public CardEffect(Card card) { super(card.size()); } }"),
    ("mage/filter/predicate/Predicate", "public interface Predicate<T> { boolean apply(T input); }"),
    ("mage/filter/predicate/SizePredicate", "import mage.cards.Card; public class SizePredicate implements Predicate<Card> { int n; public SizePredicate(int n) { this.n = n; } public boolean apply(Card c) { return c.size() == n; } }"),
    ("mage/filter/Filter", "import mage.filter.predicate.Predicate; import mage.cards.Card; public class Filter { List<Predicate> all = new ArrayList<>(); String message; public Filter(String message) { this.message = message; } public void add(Predicate p) { all.add(p); } public boolean match(Card c) { return all.stream().allMatch(p -> p.apply(c)); } public String getMessage() { return message; } public void setMessage(String message) { this.message = message; } }"),
    ("mage/filter/FilterPair", "public class FilterPair extends Filter { FilterCard one = new FilterCard(\"one\"); public FilterPair(String message) { super(message); } public FilterPair(String message, FilterCard one) { super(message); this.one = one; } public FilterCard getOne() { return one; } }"),
    ("mage/filter/FilterCard", "import mage.filter.predicate.Predicate; public class FilterCard extends Filter { public FilterCard(String message) { super(message); } public FilterCard copy() { return new FilterCard(message); } public FilterCard only(Predicate p) { this.add(p); return this; } }"),
    ("mage/game/Game", "public class Game { public List<String> said = new ArrayList<>(); public void say(String text) { said.add(text); } public int getTurn() { return 4; } public int turn() { return 5; } public String told() { return said.toString(); } }"),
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
    /// The words that come with the engine say more of a card than this small library knows.
    fn whole(cards: &[(&str, String)]) -> Files {
        let files = Files::new(cards);
        files.put("mage/constants/SpellAbilityType", "public enum SpellAbilityType { BASE }");
        let rules = RULES.iter().find(|r| r.0 == "mage/cards/CardImpl").unwrap().1;
        files.put("mage/cards/CardImpl", &rules.replace("protected CardImpl(final", "protected CardImpl(UUID ownerId, CardSetInfo setInfo, CardType[] types, String costs, SpellAbilityType kind) { } protected CardImpl(final"));
        files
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
    cards: Vec<Result<(String, String, Vec<(String, String)>), String>>,
}
/// Converts these cards with whatever words `more` has already.
fn converted(cards: &[(&str, String)], more: &str) -> Done {
    converted_from(Files::new(cards), cards, more)
}
fn converted_from(files: Files, cards: &[(&str, String)], more: &str) -> Done {
    let prog: Arc<Program> = Program::with(&[files.0.clone()], Default::default());
    let lib = Arc::new(Lib::new(&prog));
    let (more, not) = tool::add(&lib, WORDS, more, &|wants, to| cards.iter().filter(|c| wants(&class(&c.0))).for_each(|(n, java)| to(&class(n), java))).unwrap();
    assert_eq!(not, Vec::<String>::new());
    let words = tool::words(&lib, WORDS, &more).unwrap();
    let cards = cards.iter().map(|(n, java)| tool::one(&lib, &words, &class(n), java).map(|one| (one.definition, one.java, one.constants))).collect();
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
    let (_, back, _) = done.cards[0].clone().unwrap_or_else(|e| panic!("{e}\n{java}"));
    [java, back].map(|java| {
        let files = Files::new(&[("Bear", java.clone())]);
        let mut vm = files.vm();
        let made = |vm: &mut Vm| {
            let game = new(vm, "mage.game.Game", &[])?;
            let of = |vm: &mut Vm| {
                let card = bear(vm)?;
                let all = vm.call(&card, intern("getAbilities"), &[])?;
                let ability = vm.call(&all, intern("get"), &[V::Int(0)])?;
                let effects = vm.call(&ability, intern("getEffects"), &[])?;
                let effect = vm.call(&effects, intern("get"), &[V::Int(0)])?;
                // A game copies everything.
                Ok((vm.call(&effect, intern("copy"), &[])?, ability))
            };
            // Twice the same one, then a copy of that, and then that of another such card.
            let (effect, ability) = of(vm)?;
            vm.call(&effect, intern("apply"), &[game.clone(), ability.clone()])?;
            vm.call(&effect, intern("apply"), &[game.clone(), ability.clone()])?;
            let effect = vm.call(&effect, intern("copy"), &[])?;
            vm.call(&effect, intern("apply"), &[game.clone(), ability])?;
            let (effect, ability) = of(vm)?;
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
      game.say(shared1.message() + a)
    give part1.my_twice(a) > 1
  on my_twice(a: int): int static
    give a * 2

shared1 = filter_card(\"small card\")
  add(size_predicate(3))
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
        // Both this and `getTurn` would be called `turn`.
        ("Calf", card("Calf", "this.addAbility(new EntersAbility(new CalfEffect()));", &effect("Calf", "", "public boolean apply(Game game, Ability source) { return game.turn() > 1; }"))),
    ]
}

#[test]
fn what_cards_need_adds_up() {
    let files = Files::new(&[]);
    let lib = Lib::new(&Program::with(&[files.0.clone()], Default::default()));
    let [mut all, other] = [X::Bool(true), X::Int(1)].map(|x| {
        let mut needs = super::propose::Needs::default();
        needs.add(&lib, &x);
        needs
    });
    all.join(other);
    assert_eq!(all.not.iter().collect::<Vec<_>>(), ["1", "true"]);
}

#[test]
fn what_is_done_to_something_has_an_order() {
    let made = "FilterPair p = new FilterPair(\"x\", new FilterCard(\"z\")); p.getOne().setMessage(\"a\"); p.setMessage(\"b\"); this.addAbility(new EntersAbility(new BothEffect(p)));";
    for (one, message, says) in [(5, 4, "[message(\"b\"), one with [message(\"a\")]]"), (4, 5, "[one with [message(\"a\")], message(\"b\")]")] {
        let cards = [("Bear", card("Bear", made, ""))];
        let files = Files::new(&cards);
        files.put("mage/abilities/effects/BothEffect", "import mage.filter.FilterPair; public class BothEffect extends DrawEffect { public BothEffect(FilterPair of) { super(1); } }");
        let lib = Arc::new(Lib::new(&Program::with(&[files.0.clone()], Default::default())));
        let first = format!("{WORDS}sub {one} one = $.getOne()\nmod {message} message(text) = $.setMessage($text)\n");
        let (more, _) = tool::add(&lib, &first, "", &|_, to| to(&class("Bear"), &cards[0].1)).unwrap();
        let text = tool::one(&lib, &tool::words(&lib, &first, &more).unwrap(), &class("Bear"), &cards[0].1).unwrap().definition;
        assert!(text.contains(&format!("both_effect(filter_pair(\"x\", filter_card(\"z\")) with {says})")), "{text}");
    }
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
    let is = |more: &str, word: &str, java: &str| tool::rows_of(more).any(|r| r == format!("dot {word} = $.{java}()"));
    // One card's words stay as they are when more cards come, and so does one that the tool would not choose.
    for one in cards.iter().chain([&cards[3]]).enumerate() {
        let (i, one) = one;
        let before = if i == cards.len() { "dot of_the_calf = $.turn()\n" } else { "" };
        let first = converted(std::slice::from_ref(one), before);
        assert!(is(&first.more, "of_the_calf", "turn") == !before.is_empty(), "{i} {:?}", tool::rows_of(&first.more).collect::<Vec<_>>());
        let then = converted(&cards, &first.more);
        let gone: Vec<&str> = tool::rows_of(&first.more).filter(|r| !tool::rows_of(&then.more).any(|t| t == *r)).collect();
        assert_eq!(gone, Vec::<&str>::new());
        assert_eq!(then.cards[i.min(3)].clone().unwrap(), first.cards[0].clone().unwrap());
        // Whichever comes first has the shorter one.
        match one.0 {
            "Calf" if before.is_empty() => assert!(is(&then.more, "turn", "turn") && is(&then.more, "get_turn", "getTurn"), "{}", then.more),
            "Bear" | "Elf" => assert!(is(&then.more, "turn", "getTurn") && is(&then.more, "turn_0", "turn"), "{}", then.more),
            _ => {}
        }
    }
}

#[test]
fn a_name_means_what_it_does_in_java() {
    // The Java of a card whose effect is built on `base`, has `own` and uses this, with these classes besides.
    let meant = |base: &str, own: &str, uses: &str, more: &str| {
        let body = format!("public boolean apply(Game game, Ability source) {{ game.say(\"\" + {uses}); return true; }} {own}");
        let own = effect("Bear", "", &body).replacen("extends OneShotEffect", &format!("extends {base}"), 1).replace("super(Outcome.Benefit)", "super(1)");
        let cards = [("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &(own + more)).replace("import java.util.*;", "import java.util.*; import mage.*; import static mage.Inside.many; import static mage.Inside.least; import static mage.Inside.held; import static mage.Inside.kept; import static mage.Inside.told; import static mage.Inside.around; import static mage.Inside.nearby;"))];
        let files = Files::new(&cards);
        files.put("mage/Inside", "public class Inside { public static final int one = 7; public static int held; public static int many() { return 7; } public static int least() { return 7; } public static int kept() { return 7; } public static int told() { return 7; } public static int around() { return 7; } public static int nearby; }");
        files.put("mage/Seen", "public interface Seen { }");
        files.put("mage/Takes", "public class Takes { public Takes(Seen one) { this(one, 1); } public Takes(Inside one) { this(one, 2); } public Takes(Object one) { this(one, \"x\"); } public Takes(Object one, Object two) { } }");
        files.put("mage/abilities/effects/AcaEffect", "import mage.*; public class AcaEffect extends AbaEffect { public AcaEffect() { this(new Inside()); } public AcaEffect(Inside of) { super(1); } }");
        files.put("mage/abilities/effects/AdaEffect", "public class AdaEffect extends BaseEffect { public AdaEffect(int n) { super(n); } protected AdaEffect(final AdaEffect effect) { super(effect); } }");
        files.put("mage/abilities/effects/BaseEffect", "public class BaseEffect extends DrawEffect { public BaseEffect(int n) { super(n); } protected BaseEffect(final BaseEffect effect) { super(effect); } private static class Inside { static final int one = 9; } }");
        files.put("mage/Tells", "public interface Tells { int few = 4; static int least() { return 3; } class Held { public static final int one = 3; } }");
        files.put("mage/Near", "public class Near { }");
        files.put("mage/abilities/effects/NearEffect", "import mage.*; public class NearEffect extends AaaEffect { public NearEffect() { this(new Near()); } public NearEffect(Near of) { super(1); } }");
        files.put("mage/FarEffect", "import mage.abilities.effects.*; public class FarEffect extends AaaEffect { public FarEffect() { this(new Near(), new Inside()); } public FarEffect(Near of, Object one) { super(1); } }");
        files.put("mage/Held", "public class Held { public static final int one = 4; }");
        files.put("mage/Whole", "public class Whole { public Whole() { this(new mage.Whole(1)); } public Whole(Whole of) { } public Whole(int n) { } public int two() { return 2; } }");
        files.put("mage/abilities/effects/HeadEffect", "import mage.*; public class HeadEffect extends AaaEffect implements Seen { public HeadEffect() { super(1); } }");
        files.put(
            "mage/abilities/effects/AaaEffect",
            "public class AaaEffect extends DrawEffect { public AaaEffect(int n) { super(n); } protected AaaEffect(final AaaEffect effect) { super(effect); }
             protected int held; public static final int most = 8; static final int lone = 8; public static int some() { return 2; } private int kept() { return 2; } int around() { return 2; } int nearby; protected int told() { return 2; } public int many() { return 2; } public Inside pick() { return null; } public static class Inside { public static final int one = 8; public int two() { return 2; } } protected static class Seen { public static final int one = 6; } public static class Locale { }
             private static class Hidden { static final int one = 9; } static class Near { static final int one = 9; }
             public static class Deep { public Deep() { this(new Inside(), 1); } public Deep(Inside of, int n) { } public int two() { return 2; } }
             public static class Nest { public Nest() { this(new Inside(), 1); } public Nest(Inside of, int n) { } public int two() { return 2; } public static class Inside { } } }",
        );
        files.put("mage/abilities/effects/AbaEffect", "public class AbaEffect extends AaaEffect { public AbaEffect(int n) { super(n); } protected AbaEffect(final AbaEffect effect) { super(effect); } public int most; private int held; private static class Inside { static final int one = 9; } }");
        converted_from(files, &cards, "").cards.remove(0).map_or_else(|e| e, |c| c.1)
    };
    let says = |base: &str, uses: &str, more: &str| {
        let java = meant(base, "", uses, more);
        java.lines().find_map(|l| l.split_once(".say((\"\" + ")).unwrap_or_else(|| panic!("{uses}: {java}")).1.trim_end_matches("));").to_string()
    };
    // One that the class has from what it is built on, whatever else is called the same.
    let own = "class Inside { static final int one = 1; int two() { return 3; } }";
    for more in ["", own] {
        for of in ["BearEffect.Inside", "Inside", "AaaEffect.Inside"] {
            assert_eq!(says("AaaEffect", &format!("{of}.one"), more), "AaaEffect.Inside.one", "{of} {more}");
            assert_eq!(says("AaaEffect", &format!("new {of}().two()"), more), "new AaaEffect.Inside().two()", "{of} {more}");
        }
    }
    assert_eq!(says("AaaEffect", "Seen.one", "class Seen { static final int one = 1; }"), "AaaEffect.Seen.one");
    // But not what is private there or for its package, and that hides the one further up all the same.
    for of in ["Hidden", "Near"] {
        assert_eq!(says("AaaEffect", &format!("{of}.one"), &format!("class {of} {{ static final int one = 1; }}")), "1", "{of}");
    }
    assert_eq!(says("AbaEffect", "Inside.one", own), "1");
    assert_eq!(says("AbaEffect", "Inside.one", ""), "mage.Inside.one");
    // What one of its own has inside of it.
    assert_eq!(says("AaaEffect", "CalfEffect.Only.one", "class CalfEffect { static class Only { static final int one = 1; } }"), "1");
    let only = "class CalfEffect { static class Only { int two() { return 2; } } }";
    let java = meant("AaaEffect", "", "new mage.cards.b.CalfEffect.Only().two()", only);
    assert!(java.contains("return 2;"), "{java}");
    assert_eq!(java, meant("AaaEffect", "", "new CalfEffect.Only().two()", only));
    // In a file of XMage's, a whole name that is of something in it is not one of the card's own.
    assert_eq!(says("DrawEffect", "new Whole().two()", ""), "new Whole(new Whole(1)).two()");
    // What one of XMage's hands on is what the class around it calls so.
    assert_eq!(says("DrawEffect", "new AaaEffect.Deep().two()", own), "new AaaEffect.Deep(new AaaEffect.Inside(), 1).two()");
    assert_eq!(says("DrawEffect", "new AaaEffect.Nest().two()", own), "new AaaEffect.Nest(new AaaEffect.Nest.Inside(), 1).two()");
    // What the file brings in by its name alone comes last.
    assert_eq!(["many()", "held", "least()"].map(|uses| says("AaaEffect", uses, "")), ["this.many()", "this.held", "mage.Inside.least()"]);
    assert_eq!(["many()", "held"].map(|uses| says("DrawEffect", uses, "")), ["Inside.many()", "Inside.held"]);
    assert_eq!(says("AbaEffect", "held", ""), "mage.Inside.held");
    // Where a class is built on one that has another by that name, Java takes the whole one. If that other one is
    // private it need not, but the engine would find it.
    assert_eq!(["AaaEffect", "AbaEffect", "AdaEffect", "DrawEffect"].map(|base| says(base, "mage.Inside.one", "")), ["mage.Inside.one", "mage.Inside.one", "mage.Inside.one", "Inside.one"]);
    assert!(meant("AaaEffect", "", "new Calf()", "class Calf extends Inside { }").contains("class BearPart2 extends Inside {"));
    // For one of Java's nobody here knows that.
    assert_eq!(meant("AaaEffect", "", "java.util.Locale.ROOT", ""), "Locale is something else in a class that is built on one with a Locale");
    // What is private there or for its package is not in the way of what the file brings in.
    assert_eq!(["kept()", "told()"].map(|uses| says("AaaEffect", uses, "")), ["mage.Inside.kept()", "this.told()"]);
    assert_eq!(["around()", "nearby"].map(|uses| says("AaaEffect", uses, "")), ["mage.Inside.around()", "mage.Inside.nearby"]);
    // Nor of one that the class has itself. The engine takes that for the same one, so it keeps its name.
    let java = meant("AaaEffect", "private int kept() { return 3; }", "kept()", "");
    assert!(java.contains(".say((\"\" + this.kept()));") && java.contains("int kept() {") && java.contains("return 3;"), "{java}");
    // What is for its package is there for what XMage builds on it in the same one, and only for that.
    assert_eq!(says("DrawEffect", "new NearEffect().many()", ""), "new NearEffect(new AaaEffect.Near()).many()");
    // What is public goes everywhere.
    assert_eq!(says("DrawEffect", "new FarEffect().many()", ""), "new FarEffect(new Near(), new AaaEffect.Inside()).many()");
    // What an interface has for itself is not handed on.
    assert_eq!(says("DrawEffect implements Tells", "least()", ""), "Inside.least()");
    // But what another class has for itself is.
    assert_eq!(says("AaaEffect", "some()", ""), "AaaEffect.some()");
    // And its constants, if nothing nearer is called so. All fields of an interface are some.
    assert_eq!([("AaaEffect", "most"), ("AbaEffect", "most"), ("DrawEffect implements Tells", "few")].map(|(base, uses)| says(base, uses, "")), ["AaaEffect.most", "this.most", "Tells.few"]);
    let java = meant("DrawEffect", "static final int lone = 5; static class Calf extends AaaEffect { Calf() { super(1); } int get() { return lone; } public Calf copy() { return this; } }", "new Calf().get()", "");
    assert!(java.contains("return 5;"), "{java}");
    // In an interface all of it is public.
    assert_eq!(says("DrawEffect implements Tells", "Held.one", "class Held { static final int one = 1; }"), "Tells.Held.one");
    assert_eq!(["DrawEffect", "DrawEffect implements Tells"].map(|base| says(base, "mage.Held.one", "")), ["Held.one", "mage.Held.one"]);
    // What a class is built on is said outside of it, and not yet about what it has from there. One inside another
    // can be built on what that one has.
    assert!(meant("AaaEffect implements Inside", "", "1", "").contains(" extends AaaEffect implements Inside {"));
    let java = meant("AaaEffect", "static class Deep extends Inside { }", "new Deep().two()", "");
    assert!(java.contains(" extends AaaEffect.Inside {"), "{java}");
    assert_eq!(says("DrawEffect", "new Takes(new HeadEffect())", ""), "new Takes(new HeadEffect(), 1)");
    assert_eq!(says("DrawEffect", "new Takes(new AaaEffect(1).pick())", ""), "new Takes(new AaaEffect(1).pick(), \"x\")");
    assert_eq!(says("DrawEffect", "new AcaEffect().many()", ""), "new AcaEffect(new Inside()).many()");
    // A field that a class has from what it is built on is nearer than a constant around it.
    let own = "static final int n = 5; static class Inside extends MageInt { Inside() { super(1); } String get() { return \"\" + n + this.n; } } public boolean apply(Game game, Ability source) { game.say(new Inside().get() + n); return true; }";
    assert_eq!(plays(own, "", ""), [["115"; 4], ["115"; 4]]);
    // Here it is a field of one thing, and that is not at hand.
    let own = "static class Mid extends AsksFirst { int least = 1; class Deep { int get() { return least; } } public Object first() { return new Deep().get(); } } public boolean apply(Game game, Ability source) { return new Mid().got == null; }";
    assert_eq!(refused(&[("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", own)))]), "Deep: whose least is meant?");
    // No card has a class that is built on another one of its own, so nobody knows here what that has from it.
    let own = "static final int n = 5; static class Calf { private static final int n = 1; } static class Elf extends Calf { static final int a = n + 0; } public boolean apply(Game game, Ability source) { return Elf.a > 1; }";
    assert_eq!(refused(&[("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", own)))]), "Elf: built on a class of the card's own");
    // A method of the class around it is not taken for one that everything in Java has, or that a class which only
    // Java knows could have.
    for (class, of) in [
        ("static int count() { return 1; } static class Mid { static class Deep implements Comparator<Card>", "count"),
        ("static int name() { return 1; } static class Mid { static class Deep", "name"),
        ("static class Mid { static int name() { return 1; } static class Deep", "name"),
        ("enum Mid { ONE; static class Deep", "values"),
        ("static class Mid implements Comparator<Card> { class Deep", "reversed"),
    ] {
        let own = format!("{class} {{ Object get() {{ return {of}(); }} }} }} public boolean apply(Game game, Ability source) {{ return new Mid.Deep().get() == null; }}");
        let java = card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", &own));
        assert_eq!(refused(&[("Bear", java)]), format!("Deep: whose {of} is meant?"));
    }
    // What everything in Java has is the class's own, whatever one around it makes of that.
    let java = meant("DrawEffect", "static class Mid { public boolean equals(Object o) { return false; } static class Deep { boolean same() { return equals(this); } } }", "new Mid.Deep().same()", "");
    assert!(java.contains("return this.equals(this);"), "{java}");
    // Two classes can have a method by one name, and only that of one of them needs nobody to do it.
    let java = meant("DrawEffect", "static int twice(int n) { return n; } static class Deep { int twice(int n) { return 2 * n; } int get() { return twice(7); } }", "new Deep().get() + twice(8)", "");
    assert!(java.contains("this.twice(7)") && java.contains("BearPart1.twice(8)"), "{java}");
    // A constant around a class is nearer than what the file brings in.
    let java = meant("DrawEffect", "static final int held = 5; static class Deep { int get() { return held; } }", "new Deep().get()", "");
    assert!(java.contains("return 5;"), "{java}");
    // So is the one thing of a class in the class itself.
    let java = meant("DrawEffect", "", "Small.instance.apply(null)", "enum Small implements Predicate<Card> { instance; public boolean apply(Card c) { return instance == this; } }");
    assert!(java.contains("return (BearPart2.instance == this);"), "{java}");
    // Nor does a class find one that is private in what it is built on, instead of what was meant.
    let own = "static class Inside extends MageInt { Inside() { super(1); } String get() { return new mage.filter.FilterCard(\"f\").getMessage(); } } public boolean apply(Game game, Ability source) { game.say(new Inside().get()); return true; }";
    assert_eq!(plays(own, "", ""), [["f"; 4], ["f"; 4]]);
    // What is private in something is not there for what is built on it.
    let own = "static final int hidden = 5; static class Inside extends MageInt { Inside() { super(1); } String get() { return \"\" + hidden; } } public boolean apply(Game game, Ability source) { game.say(new Inside().get()); return true; }";
    // The engine does not look at `private` when it plays the Java itself.
    assert_eq!(plays(own, "", "")[1], ["5"; 4]);
    // One that a class around it has is not there to be asked.
    let own = "static final int n = 5; static class Mid { int n = 1; class Deep { int get() { return n; } } int get() { return new Deep().get(); } } public boolean apply(Game game, Ability source) { return new Mid().get() > 1; }";
    assert_eq!(refused(&[("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", own)))]), "Deep: whose n is meant?");
}

#[test]
fn a_class_of_xmages_is_none_of_the_cards_own() {
    // What becomes of this in a card that has a `BigFilter` and a `Random` of its own: whether it asks for a `many` of
    // its own, and the Java of it.
    let java = |uses: &str| {
        let more = "class BigFilter extends FilterCard { static final int one = 1; BigFilter() { super(\"own\"); } int many() { return 1; } } class Sole { static class Random { } static Object get() { return new Random(); } } class SizeEffect { }";
        let own = effect("Bear", "", &format!("public boolean apply(Game game, Ability source) {{ Object all = {uses}; return true; }}"));
        let cards = [("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &(own + more)).replace("import java.util.*;", "import java.util.*; import mage.filter.*;"))];
        let files = Files::new(&cards);
        files.put("mage/filter/BigFilter", "public class BigFilter extends FilterCard { public static final int one = 2; public BigFilter() { super(\"big\"); } public int many() { return 5; } }");
        files.put(
            "mage/filter/Uses",
            "public class Uses { public static final BigFilter one = null; public static BigFilter some() { return one; } public static BigFilter pick(Class<?> of) { return one; } public static <T> T find(Class<T> of) { return null; }
             public Uses(FilterCard one) { this(one, new BigFilter()); } public Uses(FilterCard one, FilterCard two) { } public Uses(Object one) { this(null, one, 1); } public Uses(FilterCard of, Object one, int n) { } }",
        );
        files.put("mage/filter/SizeEffect", "public class SizeEffect extends FilterCard { public SizeEffect() { super(\"size\"); } }");
        let (definition, java, _) = converted_from(files, &cards, "").cards.remove(0).unwrap();
        let says = |text: &str| text.lines().find_map(|l| l.split_once("Object a = ").or(l.split_once("Object c = "))).map(|l| l.1.to_string());
        (definition.lines().any(|l| !l.trim().starts_with("on ") && l.contains(".my_many()")), says(&java).unwrap())
    };
    for uses in [
        ("new BigFilter().many()", true, "new BearPart2().many()"),
        ("mage.cards.b.BigFilter.one", false, "1"),
        ("new mage.cards.b.BigFilter().many()", true, "new BearPart2().many()"),
        // By its whole name it is XMage's, and so is what a method, a constant or a constructor there speaks of.
        ("mage.filter.BigFilter.one", false, "BigFilter.one"),
        ("new mage.filter.BigFilter().many()", false, "new BigFilter().many()"),
        ("Uses.some().many()", false, "Uses.some().many()"),
        ("Uses.one.many()", false, "Uses.one.many()"),
        ("Uses.pick(BigFilter.class).many()", false, "Uses.pick(BearPart2.class).many()"),
        ("Uses.find(BigFilter.class).many()", true, "Uses.find(BearPart2.class).many()"),
        ("new Uses(new BigFilter())", false, "new Uses(new BearPart2(), new BigFilter())"),
        // One that is built on nothing is not what XMage has by that name.
        ("new Uses(new SizeEffect())", false, "new Uses(null, new BearPart2(), 1)"),
        ("new Uses(new mage.filter.SizeEffect())", false, "new Uses(new SizeEffect(), new BigFilter())"),
        // One inside of another class is called so only there.
        ("new Random()", false, "new Random()"),
        ("new Sole.Random()", false, "new BearPart2()"),
    ] {
        assert_eq!(java(uses.0), (uses.1, format!("{};", uses.2)), "{}", uses.0);
    }
}

#[test]
fn only_cards_that_lack_a_word_are_looked_at_again() {
    let apply = |does: &str| format!("public boolean apply(Game game, Ability source) {{ {does} return true; }}");
    let of = |name: &str, does: &str| card(name, &format!("this.addAbility(new EntersAbility(new {name}Effect()));"), &effect(name, "", &apply(does)));
    let cards = [("Bear", of("Bear", "game.say(\"a\");")), ("Elf", of("Elf", "game.told();")), ("Calf", of("Calf", "try { game.say(\"a\"); } catch (RuntimeException e) { }"))];
    let files = Files::new(&cards);
    let lib = Arc::new(Lib::new(&Program::with(&[files.0.clone()], Default::default())));
    let passes = std::sync::Mutex::new(vec![]);
    let first = WORDS.to_string() + "dot told = $.told()\n";
    let count = |first: &str| {
        passes.lock().unwrap().clear();
        let (more, _) = tool::add(&lib, first, "", &|wants, to| {
            let its: Vec<_> = cards.iter().filter(|c| wants(&class(c.0))).collect();
            passes.lock().unwrap().push(its.iter().map(|c| c.0).collect::<Vec<_>>());
            its.iter().for_each(|(n, java)| to(&class(n), java));
        })
        .unwrap();
        (more.contains("told"), passes.lock().unwrap().clone())
    };
    // Nobody knows what the one still lacks that was not read to the end.
    assert_eq!(count(WORDS), (true, vec![vec!["Bear", "Elf", "Calf"], vec!["Elf", "Calf"]]));
    assert_eq!(count(&first), (false, vec![vec!["Bear", "Elf", "Calf"]]));
}

#[test]
fn a_word_that_comes_later_takes_the_place_of_none() {
    let does = |class: &str, does: &str| card(class, &format!("this.addAbility(new EntersAbility(new {class}Effect()));"), &effect(class, "", &format!("public boolean apply(Game game, Ability source) {{ {does} return true; }}")));
    let cards = [("Bear", does("Bear", "game.now().tag(SubType.BEAR, SubType.ELF);")), ("Elf", does("Elf", "game.now().tag(game, \"elf\");"))];
    let over = |cards: &[(&str, String)], more: &str| {
        let files = Files::new(cards);
        files.put("mage/Tags", "public class Tags { public void tag(SubType... kinds) { } public void tag(Game game, String kind) { } }");
        converted_from(files, cards, more)
    };
    let first = over(&cards[..1], "");
    let bear = first.cards[0].clone().unwrap().0;
    assert!(bear.contains("game.now().tag([bear, elf])"), "{bear}");
    // The new one could be said of both.
    let then = over(&cards, &first.more);
    assert!(tool::rows_of(&then.more).any(|r| r == "dot tag_2(game, kind) = $.tag($game, $kind)"), "{}", then.more);
    assert_eq!(then.cards[0].clone().unwrap().0, bear);
    // What is done while something is made has words of its own, so that no new one takes the place of another sort.
    let made = |tags: &str| card("Calf", &format!("Tags t = new Tags(); t.tag({tags}); this.addAbility(new EntersAbility(new AsksEffect(t)));"), "");
    let asks = |f: &Files| f.put("mage/abilities/effects/AsksEffect", "public class AsksEffect extends DrawEffect { public AsksEffect(mage.Tags of) { super(1); } }");
    let over = |cards: &[(&str, String)], more: &str| {
        let files = Files::new(cards);
        asks(&files);
        files.put("mage/Tags", "public class Tags implements java.io.Serializable { public void tag(SubType... kinds) { } public void tag(Effect one, Effect two) { } public String setText(String text) { return text; } }");
        files.put("mage/abilities/effects/TappedEffect", "public class TappedEffect extends DrawEffect { public TappedEffect() { super(1); } }");
        files.put("mage/abilities/effects/TurnsEffect", "public class TurnsEffect extends DrawEffect { public TurnsEffect() { super(1); } public static TurnsEffect some() { return null; } public TurnsEffect turns(int n) { return this; } public TurnsEffect stays(int n) { return this; } public Effect stays(int n, int m) { return new TurnsEffect(); }
            public TurnsEffect odd(int n) { return this; } public TurnsEffect calls(int n) { return this; } public TurnsEffect remove(int n) { return this; } public TurnsEffect setValue(int n) { return this; } public static class Inner extends TurnsEffect { public Inner() { super(); } }
            public TurnsEffect lives(int n) { return this; } public static class Outer { public static class Other extends TurnsEffect { public Other() { super(); } public TurnsEffect lives(int of) { return new TurnsEffect(); } } } public TurnsEffect beside(int n) { return this; } public TurnsEffect hidden(int n) { return this; }
            public TurnsEffect tries(int n) { return this; } public TurnsEffect catches(int n) { return this; } public TurnsEffect lasts(int n) { return this; } public TurnsEffect named(int n) { return this; }
            public TurnsEffect many(int... all) { return this; } public TurnsEffect asks(TurnsEffect one) { if (one == null) return this; return one.asks(this); } }
            class Beside extends TurnsEffect { public TurnsEffect beside(int n) { return new TurnsEffect(); } private TurnsEffect hidden(boolean any) { return null; } } class Apart { public Apart hidden(int n) { return null; } }");
        files.put("mage/abilities/effects/TurnedEffect", "public class TurnedEffect extends TurnsEffect { public TurnsEffect turns(int n) { return new TurnsEffect(); } public TurnsEffect odd(int n) { return ? ; } public TurnsEffect calls(int n) { return this.turns(n); }
            public TurnsEffect tries(int n) { try { return turns(n); } finally { } } public TurnsEffect catches(int n) { try { } catch (RuntimeException e) { return turns(n); } return this; } public TurnsEffect lasts(int n) { try { } finally { return turns(n); } } public TurnsEffect named(int n) { out: { return turns(n); } } }");
        files.put("mage/abilities/effects/Big", "public interface Big { }");
        files.put("mage/abilities/effects/EndsEffect", "public class EndsEffect extends DrawEffect { public EndsEffect() { super(1); } public Effect other(Effect one) { return one; }
            public EndsEffect far(int n) { return this.far(n, 1); } public EndsEffect far(int n, int m) { return this; } public EndsEffect near(int n) { return near(n, this); } public EndsEffect near(int n, EndsEffect one) { return one; }
            public EndsEffect ends(EndsEffect one) { return one.ends(this); } public EndsEffect gone(int n) { if (n > 1) return this; return this.gone(n, 1); } private EndsEffect gone(int n, int m) { return new EndsEffect(); }
            public EndsEffect same(int n) { if (n > 1) return this; return this.same(n > 0); } private EndsEffect same(boolean any) { return new EndsEffect(); } }");
        converted_from(files, cards, more)
    };
    let cards = [cards[0].clone(), ("Calf", made("SubType.BEAR, SubType.ELF")), ("Elf", made("new DrawEffect(1), new DrawEffect(2)").replace("Calf", "Elf").replace("cards.c;", "cards.e;"))];
    let tags = |more: &str| tool::rows_of(more).filter(|r| r.contains(".tag(")).map(String::from).collect::<Vec<_>>();
    let (made, said) = ("mod - tag(kinds: [subtype]) = $.tag($$kinds)", "dot tag(kinds: [subtype]) = $.tag($$kinds)");
    for (i, row) in [said, made].into_iter().enumerate() {
        let one = over(&cards[i..=i], "").more;
        assert_eq!(tags(&one), [row]);
        assert_eq!(tags(&over(&cards[..2], &one).more), [made, said]);
    }
    let first = over(&cards[..2], "");
    let calf = first.cards[1].clone().unwrap().0;
    assert!(calf.contains("tag([bear, elf])"), "{calf}");
    let then = over(&cards, &first.more);
    assert!(tool::rows_of(&then.more).any(|r| r == "mod - tag_2(one, two) = $.tag($one, $two)"), "{}", then.more);
    assert_eq!(then.cards[1].clone().unwrap().0, calf);
    // Nor does one make something done of what gives an answer that is used.
    let uses = "List<Effect> all = new ArrayList<>(); this.addAbility(new EntersAbility(new DrawEffect(all.add(new DrawEffect(1)) ? 1 : 2)));";
    for more in ["", "mod - adds(one) = $.add($one)\n"] {
        let text = over(&[("Calf", card("Calf", uses, ""))], more).cards.remove(0).unwrap().0;
        assert!(text.contains("enters(draw((if array_list.add(draw(1)) then 1 else 2)))"), "{text}");
    }
    // What the thing is says whether that is what it gives, since others have a method called the same.
    let apply = "public boolean apply(Game game, Ability source) { return true; }";
    let own = effect("Calf", "", apply).replace("extends OneShotEffect", "extends OneShotEffect implements java.io.Serializable");
    let says = "mod - says(text) = $.setText($text)\n";
    let gives = |gives: &str, own: &str, more: &str| {
        let text = over(&[("Calf", card("Calf", &format!("this.addAbility(new EntersAbility({gives}));"), own))], more).cards.remove(0).unwrap().0;
        text.lines().find_map(|l| l.split_once("enters(")).unwrap().1.trim_end_matches(')').to_string()
    };
    for (made, own, comes) in [("new DrawEffect(1)", "", "draw(1)"), ("new CalfEffect()", &*own, "part1()")] {
        assert_eq!(gives(&format!("{made}.setText(\"x\")"), own, says), format!("{comes} with [says(\"x\")]"));
        // Whether or not there is a word by then.
        assert_eq!(gives(&format!("{made}.setText(\"x\")"), own, ""), format!("{comes} with [set_text(\"x\")]"));
    }
    // All that it gives counts, and what another one of its own gives if it leaves it to that.
    let other = |another: &str| own.replace(apply, &format!("{apply} public Effect setText({another} }}"));
    for another in [
        "String text) { return new DrawEffect(2);",
        "String... text) { return new DrawEffect(2);",
        "String text) { return setText(text, 2); } private Effect setText(String text, int n) { return new DrawEffect(n);",
        "String text) { if (text == null) return new DrawEffect(2); return this;",
        "String text) { if (text == null) { return this; } else { return new DrawEffect(2); }",
        "String text) { for (;;) { while (true) { do { switch (text.length()) { case 1: return this; default: { return new DrawEffect(2); } } } while (true); } }",
        "String text) { for (Object o : new ArrayList<Object>()) { return new DrawEffect(2); } return this;",
    ] {
        for more in ["", says] {
            let text = gives("new CalfEffect().setText(\"x\")", &other(another), more);
            assert!(text.starts_with("part1().set_text("), "{another}: {text}");
        }
    }
    for another in ["String text) { if (text == null) return this; return setText(text, 2); } private Effect setText(String text, int n) { return this;", "String text) { return super.setText(text);", "String text, int n) { return new DrawEffect(n);", "String text) { Object f = (java.util.function.Supplier<Object>) () -> { return 1; }; return this;"] {
        assert_eq!(gives("new CalfEffect().setText(\"x\")", &other(another), ""), "part1() with [set_text(\"x\")]", "{another}");
    }
    // But not what one gives that this cannot be.
    let another = other("String text) { return new DrawEffect(2);").replace("CalfEffect", "OtherEffect");
    let uses = |made: &str| gives(&format!("{made}.setText(\"x\")"), &format!("{own} {another} class Uses {{ Object get() {{ return new OtherEffect(); }} }}"), "");
    assert_eq!(uses("new CalfEffect()"), "part1() with [set_text(\"x\")]");
    assert!(uses("new OtherEffect()").ends_with("().set_text(\"x\""), "{}", uses("new OtherEffect()"));
    assert_eq!(uses("new TappedEffect()"), "tapped_effect with [set_text(\"x\")]");
    let first = own.replace("extends OneShotEffect implements java.io.Serializable", "implements Big, Effect").replace("super(Outcome.Benefit);", "").replace("super(effect);", "");
    let first = first.replace(apply, &format!("{apply} public Effect setText(String text) {{ return this; }} public String getText() {{ return null; }}"));
    assert_eq!(gives("new CalfEffect().setText(\"x\")", &first, ""), "part1() with [set_text(\"x\")]");
    // Where it may be one of several, all of those count.
    let last = |does: &str| over(&[("Calf", card("Calf", &format!("TurnsEffect e = TurnsEffect.some(); this.addAbility(new EntersAbility(e.{does}));"), ""))], "").cards.remove(0);
    assert!(last("stays(1)").unwrap().0.contains(" with [stays(1)]"));
    for does in ["turns(1)", "odd(1)", "calls(1)", "tries(1)", "catches(1)", "lasts(1)", "named(1)"] {
        assert_eq!(last(does).unwrap().0.lines().last(), Some(&*format!("  ability(enters(turns_effect_some.{does}))")));
    }
    let turns = own.replace("extends OneShotEffect implements java.io.Serializable", "extends TurnsEffect").replace("super(Outcome.Benefit)", "super()");
    let turns = turns.replace(apply, &format!("{apply} public TurnsEffect stays(int n) {{ return new TurnsEffect(); }} public TurnsEffect many(int... all) {{ return new TurnsEffect(); }}"));
    assert!(gives("new CalfEffect().many(1, 2)", &turns, "").starts_with("part1().many("), "{}", gives("new CalfEffect().many(1, 2)", &turns, ""));
    let one = card("Calf", "TurnsEffect e = TurnsEffect.some(); this.addAbility(new EntersAbility(e.stays(1))); this.addAbility(new EntersAbility(new CalfEffect()));", &turns);
    let text = over(&[("Calf", one)], "").cards.remove(0).unwrap().0;
    assert!(text.contains("\n  ability(enters(turns_effect_some.stays(1)))\n"), "{text}");
    // Of Java's own classes nobody knows that.
    for (java, says) in [("new ArrayList<Object>().remove(0)", "array_list.remove(0)"), ("new AbstractMap.SimpleEntry<Object, Object>(1, 2).setValue(3)", ".set_value(3)")] {
        let text = gives(&format!("new DrawEffect((Integer) {java})"), "", "");
        assert!(text.contains(says), "{text}");
    }
    // A class does it to itself like to any other.
    let twice = effect("Calf", "this.setText(\"x\").setText(\"y\");", apply) + &another;
    let twice = over(&[("Calf", card("Calf", "this.addAbility(new EntersAbility(new CalfEffect())); this.addAbility(new EntersAbility(new OtherEffect()));", &twice))], "").cards.remove(0).unwrap().0;
    assert!(twice.contains("\n  set_text(\"x\")\n  set_text(\"y\")\n"), "{twice}");
    assert_eq!(gives("new TurnsEffect().turns(1)", "", ""), "turns_effect.turns(1");
    assert_eq!(gives("new TurnsEffect.Inner().stays(1)", "", ""), "turns_effect_inner with [stays(1)]");
    // One inside of another says it for itself, and one that only its file can name for what it is built on.
    assert_eq!(gives("new TurnsEffect.Inner().lives(1)", "", ""), "turns_effect_inner with [lives(1)]");
    assert_eq!(gives("new TurnsEffect.Outer.Other().lives(1)", "", ""), "turns_effect_outer_other.lives(1");
    assert_eq!(gives("new TurnsEffect().beside(1)", "", ""), "turns_effect.beside(1");
    // What a class inside of another calls what it is given, hardly anybody knows.
    let words = over(&[("Calf", card("Calf", "this.addAbility(new EntersAbility(new TurnsEffect().lives(1)));", ""))], "").more;
    assert!(tool::rows_of(&words).any(|r| r == "dot lives(n) = $.lives($n)"), "{words}");
    // What is private there is for that class alone.
    assert_eq!(gives("new TurnsEffect().hidden(1)", "", ""), "turns_effect with [hidden(1)]");
    assert_eq!(gives("new EndsEffect().gone(1)", "", ""), "ends_effect.gone(1");
    assert_eq!(gives("new EndsEffect().same(1)", "", ""), "ends_effect.same(1");
    // Where nobody knows what it is, all of them count.
    for (does, says) in [("stays", " with [stays(1)]"), ("lives", ".lives(1"), ("hidden", ".hidden(1")] {
        let text = gives(&format!("Collections.max(new ArrayList<TurnsEffect>()).copy().{does}(1)"), "", "");
        assert!(text.ends_with(says), "{does}: {text}");
    }
    // Also if something else was made in that place where it is used.
    let only = format!("{own} {another} class Uses {{ static final Effect one = Collections.max(new ArrayList<Effect>()).copy().setText(\"x\"); Object get() {{ return new OtherEffect(); }} }}");
    let made = "this.addAbility(new EntersAbility(new PairEffect(1, new FilterCard(\"x\")))); ".repeat(3) + "this.addAbility(new EntersAbility(Uses.one)); this.addAbility(new EntersAbility(new CalfEffect()));";
    let text = over(&[("Calf", card("Calf", &made, &only))], "").cards.remove(0).unwrap().0;
    assert!(text.contains(".copy().set_text(\"x\")"), "{text}");
    assert_eq!(gives("new TurnsEffect().many(1, 2)", "", ""), "turns_effect with [many([1, 2])]");
    assert_eq!(gives("new TurnsEffect().asks(null)", "", ""), "turns_effect.asks(nothing");
    // Each goes by its own class and by how much it takes, whatever was asked before.
    let both = "this.addAbility(new EntersAbility(new EndsEffect().far(1))); this.addAbility(new EntersAbility(new EndsEffect().near(1))); this.addAbility(new EntersAbility(new DrawEffect(new Tags().setText(\"y\").length()))); this.addAbility(new EntersAbility(new DrawEffect(1).setText(\"x\")));
        this.addAbility(new EntersAbility(new TurnsEffect().stays(3))); this.addAbility(new EntersAbility(new TurnsEffect().stays(3, 4)));";
    let text = over(&[("Calf", card("Calf", both, ""))], "").cards.remove(0).unwrap().0;
    for says in ["turns_effect with [stays(3)]", "turns_effect.stays(3, 4)", "ends_effect with [far(1)]", "ends_effect.near(1)", "draw(tags.set_text(\"y\").length())", "draw(1) with [set_text(\"x\")]"] {
        assert!(text.contains(says), "{says}: {text}");
    }
    // That is how it ends, or how the one ends that it leaves it to.
    let words = "mod - other(one) = $.other($one)\nmod - far(n) = $.far($n)\nmod - near(n) = $.near($n)\nmod - ends(one) = $.ends($one)\n";
    for more in ["", words] {
        assert_eq!(gives("new EndsEffect().other(new DrawEffect(2))", "", more), "ends_effect.other(draw(2");
        assert_eq!(gives("new EndsEffect().far(3)", "", more), "ends_effect with [far(3)]");
        assert_eq!(gives("new EndsEffect().near(3)", "", more), "ends_effect.near(3");
        assert_eq!(gives("new EndsEffect().ends(new EndsEffect())", "", more), "ends_effect.ends(ends_effect");
    }
    let text = over(&[("Calf", card("Calf", "Tags t = new Tags(); this.addAbility(new EntersAbility(new DrawEffect(t.setText(\"x\").length())));", ""))], says).cards.remove(0).unwrap().0;
    assert!(text.contains("draw(tags.set_text(\"x\").length())"), "{text}");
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
        let own = effect("Bear", "", "static final BearEffect one = new BearEffect(); public boolean apply(Game game, Ability source) { return true; }").replace("extends OneShotEffect", "extends OneShotEffect implements Big");
        // With one of its own classes, and put together step by step: then that is not one of the things made here.
        let (asks, own) = if uses.contains("Effect") { ("FilterCard f = new FilterCard(\"a\"); this.addAbility(new EntersAbility(new DrawEffect(f.getMessage().length()))); f.setMessage(\"b\"); this.addAbility(new EntersAbility(new CardsEffect(f)));", &own[..]) } else { ("", "") };
        let cards = [("Bear", card("Bear", &format!("{asks} this.addAbility(new EntersAbility(new SizeEffect({uses})));"), own))];
        let files = Files::new(&cards);
        files.put("mage/abilities/effects/SizeEffect", &format!("public class SizeEffect extends DrawEffect {{ {others} public SizeEffect(int size) {{ this(size, \"any\"); }} public SizeEffect(int size, String of) {{ super(size); }} }}"));
        files.put("mage/abilities/effects/Big", "public interface Big { }");
        files.put("mage/abilities/DynamicValue", "public interface DynamicValue { }");
        let done = converted_from(files, &cards, more);
        let text = done.cards[0].clone().unwrap().0;
        (text.lines().filter(|l| l.contains("ability(")).last().unwrap().trim().replace("this.", ""), tool::rows_of(&done.more).filter(|r| r.contains("SizeEffect")).count())
    };
    let long = "word a_size(size, of) = new SizeEffect($size, $of)\n";
    assert_eq!(over("", "3", long), ("ability(enters(a_size(3, \"any\")))".into(), 1));
    // What makes a copy takes one thing too, but no card uses that.
    let copy = "protected SizeEffect(final SizeEffect effect) { super(effect); }";
    let (text, words) = over(copy, "Collections.max(Arrays.asList(1, 3))", long);
    assert!(text.starts_with("ability(enters(a_size(") && text.ends_with(", \"any\")))") && words == 1, "{text}");
    assert_eq!(over(copy, "3, \"any\"", "word size(size) = new SizeEffect($size)\n"), ("ability(enters(size(3)))".into(), 1));
    // Unless one of the two that it can be is no such number.
    for either in ["(2 > 1 ? 'a' : 1)", "(2 > 1 ? 1 : 'a')"] {
        assert_eq!(over("", either, long).1, 2, "{either}");
    }
    // What can be anything can be given as anything.
    let open = "public SizeEffect(List<Object> all, Object of) { this(all, of, 7); } public SizeEffect(List<Object> all, Object of, int size) { super(size); }";
    let (text, words) = over(open, "null, Collections.max(Arrays.asList(1, 3))", "word b_size(all, of, size) = new SizeEffect($all, $of, $size)\n");
    assert!(text.starts_with("ability(enters(b_size(nothing, ") && text.ends_with(", 7)))") && words == 1, "{text}");
    // Nor is one of the card's own, which says nothing of what it is built on.
    let bear = "public SizeEffect(Big effect) { this(effect, \"any\"); } public SizeEffect(Big effect, String of) { super(1); }";
    let word = "word of(effect) = new SizeEffect($effect)\nword of_any(effect, any) = new SizeEffect($effect, $any)\n";
    for copy in ["", copy] {
        let cards = [("Bear", card("Bear", "this.addAbility(new EntersAbility(new SizeEffect(new BearEffect())));", &effect("Bear", "", "public boolean apply(Game game, Ability source) { return true; }").replace("extends OneShotEffect", "extends OneShotEffect implements Big")))];
        let files = Files::new(&cards);
        files.put("mage/abilities/effects/SizeEffect", &format!("public class SizeEffect extends DrawEffect {{ {bear} {copy} }}"));
        files.put("mage/abilities/effects/Big", "public interface Big { }");
        let text = converted_from(files, &cards, word).cards[0].clone().unwrap().0;
        assert!(text.contains("ability(enters(of(part1())))"), "{text}");
    }
    // What could be of the same class could be there for a copy to be made of it. That is for the short one to do, if a
    // card can call it, and no word says the short one where the long one is there.
    let words = "make turned(one) = new FlipEffect($one)\nword turn(one) = new FlipEffect($one)\nword flip(one, two) = new FlipEffect($one, $two)\nword some(one, two, n) = new FlipEffect($one, $two, $n)\n";
    let flips = |given: &str, own: &str, copy: &str, two: &str| {
        let cards = [("Bear", card("Bear", &format!("this.addAbility(new EntersAbility({given}));"), own))];
        let files = Files::new(&cards);
        files.put("mage/abilities/effects/FlipEffect", &format!("public class FlipEffect extends DrawEffect {{ public FlipEffect() {{ super(1); }} public FlipEffect(Effect one) {{ this(one, {two}); }} public FlipEffect(Effect one, Effect two) {{ super(1); }} public FlipEffect(Effect one, Effect two, int n) {{ this(one, two, n, 1); }} public FlipEffect(Effect one, Effect two, int n, int m) {{ super(n); }} {copy} FlipEffect(final FlipEffect effect) {{ super(effect); }} }}"));
        let (text, java, _) = converted_from(files, &cards, words).cards.remove(0).unwrap();
        text + &java
    };
    let bear = |base: &str| effect("Bear", "", "").replace("extends OneShotEffect", &format!("extends {base}")).replace("super(Outcome.Benefit)", if base == "DrawEffect" { "super(1)" } else { "super()" });
    let (any, draw) = ("Collections.max(new ArrayList<Effect>())", "new DrawEffect(1)");
    for (given, base, public, protected) in [
        (any, "DrawEffect", "turn(collections_max(array_list))", "turn(collections_max(array_list))"),
        ("ANY, null", "DrawEffect", "flip(collections_max(array_list), nothing)", "turn(collections_max(array_list))"),
        ("ANY, new DrawEffect(1)", "DrawEffect", "flip(collections_max(array_list), draw(1))", "flip(collections_max(array_list), draw(1))"),
        ("null, ANY", "DrawEffect", "flip(nothing, collections_max(array_list))", "flip(nothing, collections_max(array_list))"),
        ("ANY, null, 5, 1", "DrawEffect", "some(collections_max(array_list), nothing, 5)", "some(collections_max(array_list), nothing, 5)"),
        ("null", "DrawEffect", "turn(nothing)", "turn(nothing)"),
        (draw, "DrawEffect", "turn(draw(1))", "turn(draw(1))"),
        ("new DrawEffect(1), null", "DrawEffect", "turn(draw(1))", "turn(draw(1))"),
        ("new FlipEffect()", "DrawEffect", "turn(flip_effect)", "turn(flip_effect)"),
        ("new FlipEffect(), null", "DrawEffect", "flip(flip_effect, nothing)", "turn(flip_effect)"),
        ("new BearEffect()", "FlipEffect", "turn(part1())", "turn(part1())"),
        ("new BearEffect(), null", "FlipEffect", "flip(part1(), nothing)", "turn(part1())"),
        ("new BearEffect()", "DrawEffect", "flip(part1(), nothing)", "turn(part1())"),
    ] {
        let own = if given.contains("Bear") { bear(base) } else { String::new() };
        let given = given.replace("ANY", any);
        for (copy, says) in [("public", public), ("protected", protected), ("private", protected), ("", protected)] {
            let text = flips(&format!("new FlipEffect({given})"), &own, copy, "null");
            assert!(text.contains(&format!("enters({says})")), "{copy} {given}: {text}");
        }
    }
    assert!(flips("new FlipEffect(new BearEffect(), new DrawEffect(1))", &bear("FlipEffect"), "public", draw).contains("enters(flip(part1(), draw(1)))"));
    // What is built on it can call more than a card.
    for (given, base, copied, not) in [
        (any, "DrawEffect", "turned(collections_max(array_list))", "turned(collections_max(array_list))"),
        ("ANY, null", "DrawEffect", "flip_effect(collections_max(array_list))", "turned(collections_max(array_list))"),
        ("new FlipEffect()", "DrawEffect", "turned(flip_effect)", "turned(flip_effect)"),
        ("new FlipEffect(), null", "DrawEffect", "flip_effect_2(flip_effect)", "turned(flip_effect)"),
        ("new BearEffect()", "FlipEffect", "turned(part2())", "turned(part2())"),
        ("new BearEffect()", "DrawEffect", "flip_effect(part2())", "turned(part2())"),
        (draw, "DrawEffect", "turned(draw(1))", "turned(draw(1))"),
    ] {
        let own = if given.contains("Bear") { bear(base) } else { String::new() };
        let calf = effect("Calf", "", "").replace("extends OneShotEffect", "extends FlipEffect").replace("super(Outcome.Benefit)", &format!("super({})", given.replace("ANY", any)));
        for (copy, says) in [("public", copied), ("protected", copied), ("private", not)] {
            let text = flips("new CalfEffect()", &format!("{calf} {own}"), copy, "null");
            assert!(text.contains(&format!("part1 = {says}\n")), "{copy} {given}: {text}");
        }
    }
    // Nor does it matter otherwise that a word knows nothing of a local.
    let local = "public boolean apply(Game game, Ability source) { DrawEffect d = new DrawEffect(1); d.setText(\"x\"); Object o = new FlipEffect(d); return o != null; }";
    for (copy, says) in [("public", " = flip(a, nothing)\n"), ("protected", " = turn(a)\n")] {
        let text = flips("new BearEffect()", &effect("Bear", "", local), copy, "null");
        assert!(text.contains(says), "{copy}: {text}");
    }
    // Two constructors at the same place in their files are still two.
    let two = [("Bear", card("Bear", "this.addAbility(new EntersAbility(new OneEffect(3))); this.addAbility(new EntersAbility(new TwoEffect(3)));", ""))];
    let files = Files::new(&two);
    for (name, n) in [("One", 1), ("Two", 2)] {
        files.put(&format!("mage/abilities/effects/{name}Effect"), &format!("public class {name}Effect extends DrawEffect {{ public {name}Effect(int a) {{ this(a, {n}); }} public {name}Effect(int a, int b) {{ super(a); }} public {name}Effect(Effect a) {{ this(0, {n}); }} }}"));
    }
    let text = converted_from(files, &two, "word one(a, b) = new OneEffect($a, $b)\nword two(a, b) = new TwoEffect($a, $b)\n").cards.remove(0).unwrap().0;
    assert!(text.contains("enters(one(3, 1))") && text.contains("enters(two(3, 2))"), "{text}");
    // A short one that nobody can follow any further is what is there, unless it is the one that makes a copy.
    let either = "public SizeEffect(DynamicValue of) { this(of, \"any\"); } public SizeEffect(Effect of) { this(of, \"some\"); } public SizeEffect(Object of, String more) { super(1); }";
    let (text, words) = over(either, "Collections.max(Arrays.asList(1, 3))", "word size(size: value) = new SizeEffect($size)\n");
    assert!(text.contains("enters(size(") && words == 1, "{text}");
    // Of several, the one that was there first.
    let short = "word size(size) = new SizeEffect($size)\n";
    assert_eq!(over("", "3", &format!("{long}{short}")), ("ability(enters(a_size(3, \"any\")))".into(), 2));
    assert_eq!(over("", "3", &format!("{short}{long}")), ("ability(enters(size(3)))".into(), 2));
    // Another constructor that takes as many things may come later. The short word is for none of its calls.
    let other = "public SizeEffect(Effect of, String more) { super(1); }";
    assert_eq!(over(other, "3, \"any\"", short).0, "ability(enters(size(3)))");
    assert_eq!(over(other, "new DrawEffect(1), \"any\"", short), ("add_ability(enters(size_effect(draw(1), \"any\")))".into(), 2));
    // What makes a copy is none of them, whether or not it is known what is given.
    let other = format!("{other} {copy}");
    assert_eq!(over(&other, "Collections.max(Arrays.asList(1, 3)), \"any\"", short).1, 1);
    assert_eq!(over(&other, "new SizeEffect(1), \"any\"", short), ("add_ability(enters(size_effect(size(1), \"any\")))".into(), 2));
    let others = "public SizeEffect(DynamicValue of) { this(of, \"any\"); } public SizeEffect(Effect of) { this(of, \"some\"); } public SizeEffect(Object of, String more) { super(1); }";
    assert_eq!(over(others, "new DrawEffect(1), \"any\"", "word size(size: value) = new SizeEffect($size)\n"), ("add_ability(enters(size_effect(draw(1))))".into(), 2));
    // Nor is it, as long as nobody can say that it is this one.
    let (text, words) = over(others, "Collections.max(Arrays.asList(1, 3)), \"any\"", "word size(size: value) = new SizeEffect($size)\n");
    assert!(!text.contains("enters(size(") && text.contains("enters(size_effect(") && words == 2, "{text}");
    // One for a value of an enum is for nothing else.
    for (given, says) in [("true", "size_effect(yes)"), ("SubType.BEAR", "a_size(bear)")] {
        let (text, _) = over("", given, "word a_size(size: subtype) = new SizeEffect($size)\n");
        assert_eq!(text, format!("ability(enters({says}))"));
    }
    // Two that take as many things may come down to something else. Then it is said which one this is, and
    // where nobody can tell, the word stands for neither.
    let of = "public SizeEffect(String of) { this(0, of); }";
    assert_eq!(over(of, "3", long), ("ability(enters(a_size(3, \"any\")))".into(), 1));
    assert_eq!(over(of, "\"small\"", long), ("ability(enters(a_size(0, \"small\")))".into(), 1));
    let (text, words) = over(of, "String.valueOf(3)", long);
    assert!(!text.contains("a_size") && words == 2, "{text}");
    // A class of the card's own is what it is built on, whether it is made there or held by a constant.
    let of = "public SizeEffect(String of) { this(0, of, null); } public SizeEffect(Effect effect) { this(0, null, effect); } public SizeEffect(int size, String of, Effect effect) { super(size); }";
    let longer = "word sizes(size, of, effect) = new SizeEffect($size, $of, $effect)\n";
    assert_eq!(over(of, "new BearEffect()", longer), ("add_ability(enters(sizes(0, nothing, part1())))".into(), 1));
    assert_eq!(over(of, "new Effect() { public boolean apply(Game game, Ability source) { return true; } public Effect copy() { return this; } public Effect setText(String text) { return this; } public String getText() { return null; } }", longer), ("add_ability(enters(sizes(0, nothing, part1())))".into(), 1));
    assert_eq!(over(of, "BearEffect.one", longer), ("add_ability(enters(sizes(0, nothing, shared1)))".into(), 1));
    // Nothing of Java's own is a kind of a class inside one of XMage's.
    let of = "public SizeEffect(Kind of) { this(1, \"kind\", of); } public SizeEffect(Object of) { this(2, \"any\", of); } public SizeEffect(int size, String of, Object effect) { super(size); } public static class Kind { }";
    assert_eq!(over(of, "new ArrayList<Integer>()", longer), ("ability(enters(sizes(2, \"any\", array_list)))".into(), 1));
    // It is everything that it is built on.
    let of = "public SizeEffect(Object of) { this(0, \"small\", of); } public SizeEffect(Big of) { this(9, \"big\", of); } public SizeEffect(int size, String of, Object effect) { super(size); }";
    assert_eq!(over(of, "new BearEffect()", longer), ("add_ability(enters(sizes(9, \"big\", part1())))".into(), 1));
    assert_eq!(over(of, "BearEffect.one", longer), ("add_ability(enters(sizes(9, \"big\", shared1)))".into(), 1));
    // One that takes any number of things may be the one that is meant, unless what is given surely fits the other.
    let either = |given: &str, all: &str| {
        let cards = [("Bear", card("Bear", &format!("this.addAbility(new EntersAbility(new AnyEffect({given})));"), ""))];
        let files = Files::new(&cards);
        files.put("mage/abilities/effects/AnyEffect", &format!("public class AnyEffect extends DrawEffect {{ public AnyEffect(Effect of, int n) {{ super(n); }} public AnyEffect(Effect of) {{ this(of, 7); }} {all} }}"));
        let text = converted_from(files, &cards, "word any(of, n) = new AnyEffect($of, $n)\n").cards.remove(0).unwrap().0;
        text.lines().last().unwrap().trim().to_string()
    };
    // Handed on, an `Integer` is as good as its number. A letter is not.
    let n = "public AnyEffect(int n) { this(null, n); }";
    assert_eq!(either("(Integer) Collections.max(new ArrayList<Object>())", n), "ability(enters(any(nothing, (collections_max(array_list) as integer))))");
    assert_eq!(either("'a'", n), "ability(enters(any_effect('a')))");
    let n = |ty: &str| format!("public static int[] some() {{ return null; }} public AnyEffect({ty} n) {{ this(n, \"x\"); }} public AnyEffect(Object of, String s) {{ super(0); }}");
    assert_eq!(either("5.0", &n("double")), "ability(enters(any(5.0d, \"x\")))");
    assert_eq!(either("5", &n("double")), "ability(enters(any_effect(5)))");
    assert_eq!(either("(Integer) Collections.max(new ArrayList<Object>())", &n("long")), "ability(enters(any_effect((collections_max(array_list) as integer))))");
    assert_eq!(either("AnyEffect.some()", &n("int[]")), "ability(enters(any(any_effect_some, \"x\")))");
    // Nor is it any other constructor that the long one could be given this by, or that Java would choose by what it is
    // here and not by what the short one says.
    let some = "public class SomeEffect extends DrawEffect { public SomeEffect() { this(3); } public SomeEffect(int n) { super(n); } public SomeEffect(Effect of, int n) { this(of, n, true); } public SomeEffect(String s, int n) { super(n); } public SomeEffect(Effect of, int n, boolean b) { super(n); } }";
    let only = |given: &str, all: &str, word: &str| {
        let cards = [("Bear", card("Bear", &format!("this.addAbility(new EntersAbility(new OnlyEffect({given})));"), ""))];
        let files = Files::new(&cards);
        files.put("mage/abilities/effects/SomeEffect", some);
        files.put("mage/abilities/effects/OnlyEffect", &format!("public class OnlyEffect extends DrawEffect {{ {all} }}"));
        let text = converted_from(files, &cards, word).cards.remove(0).unwrap().0;
        text.lines().last().unwrap().trim().to_string()
    };
    let doubles = "public OnlyEffect(double n) { this(n, \"x\"); } public OnlyEffect(Object of, String s) { super(0); }";
    for (given, says) in [("5", "only_effect(5)"), ("5.0", "only(5.0d, \"x\")")] {
        assert_eq!(only(given, doubles, "word only(of, s) = new OnlyEffect($of, $s)\n"), format!("ability(enters({says}))"));
    }
    let integers = "public OnlyEffect(int n) { this(n, \"x\"); } public OnlyEffect(Object of) { super(1); } public OnlyEffect(Object of, String s) { super(0); }";
    for (given, says) in [("5", "only(5, \"x\")"), ("(Integer) Collections.max(new ArrayList<Object>())", "only_effect((collections_max(array_list) as integer))")] {
        assert_eq!(only(given, integers, "word only(of, s) = new OnlyEffect($of, $s)\n"), format!("ability(enters({says}))"));
    }
    let wide = |more: &str| format!("public OnlyEffect(Effect of) {{ this(of, true); }} public OnlyEffect(Effect of, boolean b) {{ super(1); }} {more}");
    for (more, says) in [("", "only(draw(1), yes)"), ("public OnlyEffect(DrawEffect of, boolean b) { super(2); }", "only_effect(draw(1))")] {
        assert_eq!(only("new DrawEffect(1)", &wide(more), "word only(of, b) = new OnlyEffect($of, $b)\n"), format!("ability(enters({says}))"));
    }
    // What comes along with that is written out as well.
    let along = "public OnlyEffect() { this(new SomeEffect()); } public OnlyEffect(Effect of) { super(1); }";
    assert_eq!(only("", along, "word only(of) = new OnlyEffect($of)\nword some(n) = new SomeEffect($n)\n"), "ability(enters(only(some(3))))");
    for (all, made, says) in [(along, "", "only(some(3))"), ("public OnlyEffect(Effect of) { this(new SomeEffect(of, 4), 5); } public OnlyEffect(Effect of, int n) { super(n); }", "new DrawEffect(1)", "two(all(draw(1), 4, yes), 5)")] {
        let own = effect("Bear", "", &format!("public boolean apply(Game game, Ability source) {{ Object o = new OnlyEffect({made}); return o != null; }}"));
        let cards = [("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &own))];
        let files = Files::new(&cards);
        files.put("mage/abilities/effects/SomeEffect", some);
        files.put("mage/abilities/effects/OnlyEffect", &format!("public class OnlyEffect extends DrawEffect {{ {all} }}"));
        let text = converted_from(files, &cards, "word two(of, n) = new OnlyEffect($of, $n)\nword only(of) = new OnlyEffect($of)\nword some(n) = new SomeEffect($n)\nword all(of, n, b) = new SomeEffect($of, $n, $b)\n").cards.remove(0).unwrap().0;
        assert!(text.contains(says), "{text}");
    }
    // What is one of two things is none of them for sure.
    let text = "public AnyEffect(String of) { this(of, 5); } public AnyEffect(Object of, int n) { super(n); }";
    assert_eq!(either("2 > 1 ? \"a\" : new DrawEffect(1)", text), "ability(enters(any_effect((if 2 > 1 then \"a\" else draw(1)))))");
    let (unsure, all) = ("Collections.max(new ArrayList<Effect>())", "public AnyEffect(Object... all) { super(0); }");
    assert_eq!(either("new DrawEffect(1)", all), "ability(enters(any(draw(1), 7)))");
    assert_eq!(either(unsure, ""), "ability(enters(any(collections_max(array_list), 7)))");
    assert_eq!(either(unsure, all), "ability(enters(any_effect(collections_max(array_list))))");
    // An array is none of what is in it.
    assert_eq!(either("AnyEffect.some()", "public static Effect[] some() { return null; } public AnyEffect(Effect... all) { super(0); }"), "ability(enters(any_effect([any_effect_some])))");
    assert_eq!(either("AnyEffect.some()", "public static Effect[] some() { return null; } public AnyEffect(Object of) { this(of, 5); }"), "ability(enters(any(any_effect_some, 5)))");
    let small = "public static int[] some() { return null; } public AnyEffect(long[] of) { this(of, 5); } public AnyEffect(Object of) { super(0); }";
    assert_eq!(either("AnyEffect.some()", small), "ability(enters(any_effect(any_effect_some)))");
    // Nothing is known of a class that only another file knows, nor of one that is built on it.
    let hidden = "public AnyEffect(Object of) { this(of, 9); } public static Hidden hidden() { return null; } public static Seen seen() { return null; } public static class Seen extends Hidden { } } abstract class Hidden implements Effect {";
    assert_eq!(either("AnyEffect.hidden()", hidden), "ability(enters(any_effect(any_effect_hidden)))");
    assert_eq!(either("AnyEffect.seen()", hidden), "ability(enters(any_effect(any_effect_seen)))");
    let much = |own: &str| either("AnyEffect.much()", &format!("public static long much() {{ return 3; }} public AnyEffect(Object of) {{ this(of, 9); }} {own}"));
    assert_eq!(much("public AnyEffect(long n) { this(n, 3); }"), "ability(enters(any(any_effect_much, 3)))");
    assert_eq!(much("public AnyEffect(double n) { this(n, 3); }"), "ability(enters(any_effect(any_effect_much)))");
    // What a method gives is only sure if all that could be meant give the same.
    let pick = |of: &str, picks: &str| {
        let less = "public static class Less extends Picker { public DrawEffect pick(int n) { return null; } }";
        let text = either(&format!("new AnyEffect.{of}().pick(1)"), &format!("public AnyEffect(Object of) {{ super(0); }} {less} {picks}"));
        text.split('(').nth(2).unwrap().to_string()
    };
    let picks = |others: &str| format!("public static class Picker {{ public Effect pick(int n) {{ return null; }} {others} }}");
    assert_eq!(pick("Picker", &picks("")), "any");
    assert_eq!(pick("Picker", &picks("public Effect pick(long n) { return null; }")), "any");
    assert_eq!(pick("Picker", &picks("public String pick(long n) { return null; }")), "any_effect");
    assert_eq!(pick("Picker", &picks("public String pick(long n, String... more) { return null; }")), "any_effect");
    assert_eq!(pick("Picker", &picks("public String pick(String s) { return s; }")), "any");
    assert_eq!(pick("Picker", &picks("public String pick(Number n) { return null; }")), "any_effect");
    assert_eq!(pick("Picker", &picks("public String pick(long... all) { return null; }")), "any_effect");
    assert_eq!(pick("Picker", &picks("public String pick(Object[] o) { return null; }")), "any");
    assert_eq!(pick("Picker", &picks("public <T> String pick(T n) { return null; }")), "any_effect");
    assert_eq!(pick("Picker", &picks("public String pick(int n, int m) { return null; }")), "any");
    assert_eq!(either("Effect.class", "public AnyEffect(Object of) { this(of, 5); }"), "ability(enters(any(type effect, 5)))");
    assert_eq!(pick("Only", &format!("{} public static class Only {{ public Effect pick(Object o) {{ return null; }} }}", picks(""))), "any");
    assert_eq!(pick("Less", &picks("")), "any");
    assert_eq!(pick("Less", &picks("public String pick(long n) { return null; }")), "any_effect");
    let more = "public static class Picker extends More { public Effect pick(int n) { return null; } } } abstract class More { public String pick(long n) { return null; }";
    assert_eq!(pick("Picker", more), "any_effect");
    // It can be a class inside of what this one is built on.
    let found = picks("public static class Found extends DrawEffect { }");
    assert_eq!(pick("Most", &format!("{found} public static class Most extends Picker {{ public Found pick(int n) {{ return null; }} }}")), "any");
    // Nor does a word go for fewer things than it has, if one for any number of things could be meant.
    let few = |given: &str, all: &str| {
        let cards = [("Bear", card("Bear", &format!("this.addAbility(new EntersAbility(new FewEffect({given})));"), ""))];
        let files = Files::new(&cards);
        files.put("mage/abilities/effects/FewEffect", &format!("public class FewEffect extends DrawEffect implements Most {{ public FewEffect(int a, String b, int c) {{ super(c); }} public FewEffect(int a, String b) {{ this(a, b, 1); }} {all} }}"));
        files.put("mage/abilities/effects/Most", "public interface Most { int most = 7; }");
        let text = converted_from(files, &cards, "word few(a, b, c) = new FewEffect($a, $b, $c)\n").cards.remove(0).unwrap().0;
        text.lines().last().unwrap().trim().to_string()
    };
    let all = "public FewEffect(Effect... all) { super(0); }";
    assert_eq!(few("Collections.max(Arrays.asList(1, 3)), \"b\"", ""), "ability(enters(few(collections_max(arrays_as_list(1, 3)), \"b\", 1)))");
    assert_eq!(few("new DrawEffect(1), new DrawEffect(2)", all), "ability(enters(few_effect([draw(1), draw(2)])))");
    // What a class has from another one is not known by its name alone.
    assert_eq!(few("3", "public FewEffect(int a) { this(a, \"b\", 7); }"), "ability(enters(few(3, \"b\", 7)))");
    assert_eq!(few("3", "public FewEffect(int a) { this(a, \"b\", most); }"), "ability(enters(few_effect(3)))");
    // Something that is made would be made twice, or not at all.
    let make = "new ArrayList<Effect>()";
    assert_eq!(few(make, "public FewEffect(List<Effect> a) { this(3, \"b\"); }"), "ability(enters(few_effect(array_list)))");
    assert_eq!(few(make, "public FewEffect(List<Effect> a) { this(a, a); } public FewEffect(List<Effect> a, List<Effect> b) { super(1); }"), "ability(enters(few_effect(array_list)))");
    // And what a class is given is still what it was once something was done to it.
    let own = effect("Bear", "", "Inside in = new Inside(new FilterCard(\"x\")); static class Inside { Effect e; Inside(FilterCard f) { f.setMessage(\"y\"); this.e = new PairEffect(1, f); } } public boolean apply(Game game, Ability source) { return true; }");
    let text = text_of("Bear", &card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &own));
    assert!(text.contains("pair_effect(1, filter: a with ["), "{text}");
}

#[test]
fn one_word_stands_for_any_number_of_things() {
    let many = "import mage.constants.*; import mage.game.Game; public class ManyEffect extends DrawEffect {
        public ManyEffect(Effect... of) { super(1); } public ManyEffect(String text, Effect... of) { super(2); } public ManyEffect(Effect one) { this(\"one\", one); }
        public static Effect both(Effect first, Effect second) { return first; } public static Effect both(Effect... all) { return all[0]; }
        public static Effect all(String text, Effect... of) { return of[0]; }
        public static void join(Effect... all) { } public static Effect sum(Object... values) { return null; } public static void tie(Effect to, Effect... more) { }
        public void mark(SubType... kinds) { } public void mark(UUID id, Game game) { } public void mark(Effect one, Effect two) { } }";
    let over = |made: &[&str], more: &str| {
        let cards: Vec<_> = made.iter().zip(["Bear", "Elf", "Calf"]).map(|(made, name)| (name, card(name, made, ""))).collect();
        let files = Files::new(&cards);
        files.put("mage/abilities/effects/ManyEffect", many);
        files.put("mage/abilities/StaticValue", "public class StaticValue { public static StaticValue get(int n) { return null; } }");
        let done = converted_from(files, &cards, more);
        let rows: Vec<String> = tool::rows_of(&done.more).map(String::from).collect();
        (done.cards.into_iter().map(|c| c.unwrap().0).collect::<Vec<_>>().join("\n"), rows)
    };
    let of = |effect: &str| format!("this.addAbility(new EntersAbility({effect}));");
    let (draw, draws) = ("new DrawEffect(1)", "new DrawEffect(1), new DrawEffect(2), new DrawEffect(3)");
    let (text, rows) = over(&[&of(&format!("new ManyEffect({draws})")), &of(&format!("new ManyEffect({draw}, {draw})")), &of("new ManyEffect()")], "");
    assert_eq!(rows, ["word many_effect(of) = new ManyEffect($$of)"]);
    for says in ["many_effect([draw(1), draw(2), draw(3)])", "many_effect([draw(1), draw(1)])", "many_effect([])"] {
        assert!(text.contains(&format!("enters({says})")), "{text}");
    }
    // One that says more is another constructor, and the same word.
    let (text, rows) = over(&[&of(&format!("new ManyEffect(\"a\", {draws})")), &of(&format!("new ManyEffect({draw}, {draw})"))], "");
    assert_eq!(rows, ["word many_effect(of) = new ManyEffect($$of)"]);
    assert!(text.contains("enters(many_effect([\"a\", draw(1), draw(2), draw(3)]))") && text.contains("enters(many_effect([draw(1), draw(1)]))"), "{text}");
    // One that takes a single thing is not that, and comes down to something else.
    let (text, now) = over(&[&of(&format!("new ManyEffect(\"one\", {draw})")), &of(&format!("new ManyEffect({draw})"))], &rows.join("\n"));
    assert_eq!((text.matches("enters(many_effect([\"one\", draw(1)]))").count(), now), (2, rows), "{text}");
    // With what always comes before the others.
    let (text, rows) = over(&[&of(&format!("ManyEffect.all(\"a\", {draws})")), &of("ManyEffect.all(\"b\")")], "");
    assert_eq!(rows, ["word many_effect_all(text, of) = ManyEffect.all($text, $$of)"]);
    assert!(text.contains("many_effect_all(\"a\", [draw(1), draw(2), draw(3)])") && text.contains("many_effect_all(\"b\", [])"), "{text}");
    // As in Java, one that takes just as many comes first.
    let (text, rows) = over(&[&of(&format!("ManyEffect.both({draw}, {draw})")), &of(&format!("ManyEffect.both({draws})"))], "");
    assert_eq!(rows, ["word many_effect_both(first, second) = ManyEffect.both($first, $second)", "word many_effect_both_all(all) = ManyEffect.both($$all)"]);
    assert!(text.contains("many_effect_both(draw(1), draw(1))") && text.contains("many_effect_both_all([draw(1), draw(2), draw(3)])"), "{text}");
    // A number can stand for a value by itself, but not in a list.
    let (_, rows) = over(&[&of("ManyEffect.sum(StaticValue.get(1), StaticValue.get(2))")], "");
    assert!(rows.contains(&"word many_effect_sum(values) = ManyEffect.sum($$values)".to_string()), "{rows:?}");
    // What is usual is a plain number only where it is one, and can be read back either way.
    let calls = of("new CountEffect(StaticValue.get(1))") + &of("new CountEffect(StaticValue.twice(1))") + &of("new CountEffect()");
    for (usual, more, row) in [("get(3)", "", "count_effect(n: value = 3)"), ("get(Integer.MAX_VALUE)", "", "count_effect(n: value = static_value_get(integer_max_value))"), ("get(3)", "new CountEffect(2)", "count_effect(n = static_value_get(3))")] {
        // What one card gives it counts as much as what another one does.
        let cards = [("Bear", card("Bear", &calls, "")), ("Elf", card("Elf", &if more.is_empty() { String::new() } else { of(more) }, ""))];
        let with = |more: &str| {
            let files = Files::new(&cards);
            files.put("mage/abilities/DynamicValue", "public interface DynamicValue { }");
            files.put("mage/abilities/StaticValue", "public class StaticValue implements DynamicValue { public static StaticValue get(int n) { return null; } public static StaticValue twice(int n) { return null; } }");
            files.put("mage/abilities/effects/CountEffect", &format!("import mage.abilities.*; public class CountEffect extends DrawEffect {{ public CountEffect() {{ this(StaticValue.{usual}); }} public CountEffect(DynamicValue n) {{ super(1); }} public CountEffect(int n) {{ super(n); }} }}"));
            converted_from(files, &cards, more)
        };
        let first = with("");
        assert!(tool::rows_of(&first.more).any(|r| r == format!("word {row} = new CountEffect($n)")), "{}", first.more);
        let text = first.cards[0].clone().unwrap().0;
        assert!(text.contains("enters(count_effect(static_value_twice(1)))"), "{text}");
        assert!(text.contains(if more.is_empty() { "enters(count_effect(1))" } else { "enters(count_effect(static_value_get(1)))" }), "{text}");
        assert_eq!(with(&first.more).cards[0].clone().unwrap().0, text);
        // A bare number would come back as a value made of it.
        let bare = with("word count_effect(n: value) = new CountEffect($n)\n").cards[1].clone().err().unwrap_or_default();
        assert_eq!(bare, if more.is_empty() { "" } else { "count_effect: a bare number for its n" });
    }
    // Of several methods it is one that takes what it is given, or else nobody says what that is.
    let marks = |given: &str| over(&[&format!("ManyEffect e = new ManyEffect(); e.mark({given}); {}", of("e"))], "").1[0].clone();
    assert_eq!(marks("SubType.BEAR, SubType.ELF"), "mod - mark(kinds: [subtype]) = $.mark($$kinds)");
    assert_eq!(marks("UUID.randomUUID(), null"), "mod - mark(id, game) = $.mark($id, $game)");
    assert_eq!(marks("1, 2"), "mod - mark(x1, x2) = $.mark($x1, $x2)");
    // What several of them call the same thing goes by how often that is.
    let (ids, effects) = ("UUID.randomUUID(), new Game()", "new DrawEffect(1), new DrawEffect(2)");
    let most = |given: [&str; 3]| over(&given.map(|g| format!("ManyEffect e = new ManyEffect(); e.mark({g}); {}", of("e"))).each_ref().map(|s| s.as_str()), "").1[0].clone();
    assert_eq!(most([ids, effects, effects]), "mod - mark(one, two) = $.mark($one, $two)");
    assert_eq!(most([effects, ids, ids]), "mod - mark(id, game) = $.mark($id, $game)");
    assert_eq!(most([effects, effects, ids]), "mod - mark(one, two) = $.mark($one, $two)");
    // What something is done to has its own place, and has none in a list.
    let does = |how: &str| over(&[&format!("ManyEffect e = new ManyEffect(); {how}; {}", of("e"))], "").1[0].clone();
    assert_eq!(does("ManyEffect.tie(e, new DrawEffect(1), new DrawEffect(2))"), "mod - many_effect_tie(more) = ManyEffect.tie($, $$more)");
    assert_eq!(does("ManyEffect.join(e, new DrawEffect(1))"), "mod - many_effect_join(x2) = ManyEffect.join($, $x2)");
    // A method of the card's own that the rules call is known by what it is given too.
    let own = effect("Bear", "", "public boolean apply(Game game, Ability source) { return true; } public void mark(SubType... kinds) { }").replace("OneShotEffect", "MarkEffect");
    let cards = [("Bear", card("Bear", &of("new BearEffect()"), &own))];
    let files = Files::new(&cards);
    files.put("mage/abilities/effects/MarkEffect", "import mage.constants.*; public abstract class MarkEffect extends OneShotEffect { protected MarkEffect(Outcome outcome) { super(outcome); } protected MarkEffect(final MarkEffect effect) { super(effect); } public void mark(SubType... kinds) { } }");
    let more = converted_from(files, &cards, "").more;
    assert!(tool::rows_of(&more).any(|r| r == "on mark(sub_type) = void mark(SubType...)"), "{more}");
    // And what it is built on is nothing that is made by itself.
    assert_eq!(tool::rows_of(&more).filter(|r| r.contains("new MarkEffect")).collect::<Vec<_>>(), ["make mark_effect(outcome: outcome) = new MarkEffect($outcome)"]);
}

#[test]
fn a_word_calls_what_it_is_given_as_xmage_does() {
    let rows = |does: &str| {
        let cards = [("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", &format!("public boolean apply(Game game, Ability source) {{ {does} return true; }}"))))];
        let files = Files::new(&cards);
        files.put("mage/Aaa", "public class Aaa { public enum How { Fast, Slow } public Aaa(Effect effect, How how) { } public Aaa(String text, int n) { } public static <T> T first(T one) { return one; }
            public static class Box { public Box(UUID id) { } public Box(How how) { } }
            public static Hidden hidden() { return null; }
            public void tag(String text) { } public void pin(String text) { } public void hold(UUID id) { } public void link(int left, int right) { } }
            abstract class Hidden implements Effect { }");
        files.put("mage/Bbb", "public class Bbb { public void tag(int number) { } public void pin(UUID id) { } public void link(int left, int right) { } }");
        files.put("mage/One", "public class One { public One(Effect effect, int n) { } public One(Effect effect) { } }");
        files.put("mage/Target", "public class Target { public Target() { this(1, 1); } public Target(int least, int most) { } public Target(int n, Effect filter) { } public Target(Effect filter) { this(1, filter); }
            public void put(Aaa.How how, Game game) { } public void put(Aaa.How one, Aaa.How two) { } public void turn(Aaa.How way) { } public void turn(boolean way) { }
            public void tie(Aaa.How how) { } public void tie(String text) { } }");
        files.put("mage/watchers/Watcher", "public class Watcher { public void hold(Object what) { } }");
        let done = converted_from(files, &cards, "");
        assert!(done.cards[0].is_ok(), "{:?}", done.cards[0]);
        tool::rows_of(&done.more).map(String::from).collect::<Vec<_>>()
    };
    let has = |does: &str, row: &str| assert!(rows(does).iter().any(|r| r == row), "{does}: {:?}", rows(does));
    // Of several classes it is the one that takes such a thing, or one that cards have to do with. Where others call
    // it something else, nobody says what it is.
    has("game.now().tag(3);", "dot tag(number) = $.tag($number)");
    has("game.now().pin(game.now());", "dot pin(x) = $.pin($x)");
    has("game.now().hold(game.now());", "dot hold(what) = $.hold($what)");
    has("game.now().link(game.now(), 2);", "dot link(left, right) = $.link($left, $right)");
    // A class of the card's own may be anything, an enum inside a class is one of it, and `T` is whatever it is given.
    has("game.say(\"\" + new Aaa(new BearEffect(), Aaa.How.Fast));", "word aaa(effect, how: how) = new Aaa($effect, $how)");
    has("game.say(\"\" + new Aaa.Box(Aaa.How.Fast));", "word aaa_box(how: how) = new Aaa.Box($how)");
    // Nothing is known of a class that only another file knows, so it fits what takes that many.
    has("game.say(\"\" + new One(Aaa.hidden(), 1));", "word one(effect, n) = new One($effect, $n)");
    has("game.say(\"\" + new Aaa(Aaa.first(new DrawEffect(1)), Aaa.How.Slow));", "word aaa(effect, how: how) = new Aaa($effect, $how)");
    // What is usual for one constructor says nothing about another one that takes as many, and nor does what it is given.
    has("game.say(\"\" + new Target(2, new DrawEffect(1)));", "word target(n = 1, filter) = new Target($n, $filter)");
    has("game.say(\"\" + new Target(2, 3));", "word target(least = 1, most = 1) = new Target($least, $most)");
    let put = "new Target().put(Aaa.How.Fast, game);";
    has(&format!("{put} {put} new Target().put(Aaa.How.Fast, Aaa.How.Slow);"), "dot put(how: how, game) = $.put($how, $game)");
    has("new Target().put(Aaa.How.Fast, Aaa.How.Slow);", "dot put(one: how, two: how) = $.put($one, $two)");
    has("new Target().turn(Aaa.How.Fast);", "dot turn(way: how) = $.turn($way)");
    has("new Target().turn(Aaa.How.Fast); new Target().turn(true);", "dot turn(way) = $.turn($way)");
    has("new Target().tie(Aaa.How.Fast); new Target().tie(Aaa.How.Slow); new Target().tie(\"a\");", "dot tie(how) = $.tie($how)");
    // A card's own class is called after what it is built on, and something like that by itself comes first.
    let own = "static class Own extends Target { Own() { super(2, new DrawEffect(2)); } }";
    let all = rows(&format!("game.say(\"\" + new Own() + new Target(3, new DrawEffect(3))); return true; }} {own} boolean more() {{"));
    for row in ["word target(n = 1, filter) = new Target($n, $filter)", "make target_2(n = 1, filter) = new Target($n, $filter)"] {
        assert!(all.iter().any(|r| r == row), "{all:?}");
    }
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
    assert_eq!(rows, [row, "enum how = How: VeryFast=VeryFast very_fast=very_fast"]);
    assert!(then.cards[1].clone().unwrap().0.contains("how.very_fast"));
    // Nor does it take the word that an old one has.
    let (bear, elf) = (one("Bear", "very_fast"), one("Elf", "VeryFast"));
    let first = with("very_fast, Fast", std::slice::from_ref(&bear), "");
    let then = with("very_fast, Fast, VeryFast", &[bear, elf], &first.more);
    assert_eq!(then.cards[0], first.cards[0]);
    assert!(then.cards[1].clone().unwrap().0.contains("how.VeryFast"));
    // One that was the only one has a word like any other thing.
    let (bear, elf) = (one("Bear", "FAST"), one("Elf", "Slow"));
    let first = with("FAST", std::slice::from_ref(&bear), "");
    assert!(tool::rows_of(&first.more).any(|r| r == "word how_fast = How.FAST"), "{}", first.more);
    let cards = [bear, elf];
    let then = with("FAST, Slow", &cards, &first.more);
    assert_eq!(then.cards[0], first.cards[0]);
    assert!(then.cards[1].clone().unwrap().0.contains("how.slow"));
    // And so it is with the next one.
    let next = with("FAST, Slow, Still", &[cards[0].clone(), one("Elf", "Still")], &then.more);
    let rows: Vec<&str> = tool::rows_of(&next.more).filter(|r| r.contains("How")).collect();
    assert_eq!(rows, ["enum how = How: slow=Slow", "enum how = How: still=Still", "word how_fast = How.FAST"]);
    assert_eq!(next.cards[0], first.cards[0]);
    // Java would take one called like a class for that.
    let only = with("Slow", &cards[1..], "");
    assert!(tool::rows_of(&only.more).any(|r| r == "enum how = How: slow=Slow"), "{}", only.more);
}

#[test]
fn a_card_does_the_same_from_its_definition() {
    let apply = |body: &str| format!("public boolean apply(Game game, Ability source) {{ {body} return true; }}");
    let inside = "static class Inside { final FilterCard f; Inside(FilterCard f) { this.f = f; } int all() { f.add(new SizePredicate(1)); return f.all.size(); } }";
    let cases: Vec<(String, &[&str])> = vec![
        // One thing for all copies and all uses of it, as the Java has it.
        ("private static final Map<String, Integer> seen = new HashMap<>();".to_string() + &apply("seen.put(\"k\" + seen.size(), 1); game.say(\"seen \" + seen.size());"), &["seen 1", "seen 2", "seen 3", "seen 4"]),
        // The game knows it by an id, so it can't be made anew wherever it is used.
        ("private static final DrawEffect one = new DrawEffect(1);".to_string() + &apply("Object a = one; Object b = one; game.say(\"one \" + (a == b));"), &["one true", "one true"]),
        // What a class sets up by itself is there in a copy too.
        ("private final List<String> own = new ArrayList<>(); { own.add(\"x\"); }".to_string() + &apply("own.add(\"y\"); game.say(\"own \" + own.size());"), &["own 2", "own 3", "own 2", "own 2"]),
        (apply("switch (game.getTurn()) { case 1: game.say(\"one\"); break; case 4: game.say(\"four\"); case 5: game.say(\"five\"); break; default: game.say(\"other\"); }"), &["four", "five", "four", "five"]),
        (apply("for (int i = 0; i < 5; i++) { if (i == 1) { continue; } if (i == 3) { break; } game.say(\"i\" + i); }"), &["i0", "i2", "i0", "i2"]),
        (apply("int n = 3; while (n > 0) { n -= 2; } do { n += 5; } while (n < 6); do { n++; } while (n < 6); game.say(\"n\" + n);"), &["n10", "n10"]),
        (apply("int a = 7; int b = a - (3 - 1); int c = (a + b) * 2; int d = a - 3 - 1; game.say(b + \"/\" + c + \"/\" + d + \"/\" + (a > b ? \"more\" : \"less\") + (1 + 2) + 1 + 2);"), &["5/24/3/more312", "5/24/3/more312"]),
        (apply("int bits = (1 << 4) | 3; game.say(\"\" + (bits >> 1) + (bits & 2) + (-bits >>> 28));"), &["9215", "9215"]),
        (apply("String all = Stream.of(3, 1, 2).filter(n -> n > 1).map(n -> { int twice = n * 2; return \"v\" + twice; }).collect(Collectors.joining(\"+\")); game.say(all);"), &["v6+v4", "v6+v4"]),
        ("private int times = 0; private int more(int by) { times += by; return times; }".to_string() + &apply("game.say(\"t\" + more(1) + more(2));"), &["t13", "t46", "t13"]),
        (apply("int z = 0; if ((z = game.getTurn()) != 3) { game.say(\"z\" + z); }"), &["z4", "z4"]),
        // The one for all others goes on through both of those after it.
        (apply("switch (game.getTurn()) { default: game.say(\"a\"); case 1: game.say(\"b\"); case 2: game.say(\"c\"); break; }"), &["a", "b", "c", "a", "b", "c"]),
        // The switch inside can be left, and then the one around it goes on.
        (apply("switch (game.getTurn()) { case 4: switch (game.getTurn()) { case 4: if (game.getTurn() > 3) { break; } return true; default: return true; } case 5: game.say(\"five\"); }"), &["five", "five"]),
        // Each of these is one thing, wherever it is used.
        ("private static final UUID id = UUID.randomUUID();".to_string() + &apply("game.say(\"id \" + id.equals(id));"), &["id true", "id true"]),
        ("private static final DrawEffect[] some = {new DrawEffect(1)};".to_string() + &apply("Object a = some[0]; Object b = some[0]; game.say(\"some \" + (a == b));"), &["some true", "some true"]),
        ("private static final List<String> seen = new ArrayList<>();".to_string() + &apply("List<String> all = seen; all.add(\"x\"); game.say(\"seen \" + seen.size());"), &["seen 1", "seen 2", "seen 3"]),
        // A filter that the card's own code has is one thing too, whatever is done to it there, by whatever name.
        ("private static final FilterCard filter = new FilterCard(\"x\");".to_string() + &apply("FilterCard f = game.getTurn() > 3 ? filter : null; f.add(new SizePredicate(1)); game.say(\"asks \" + filter.all.size());"), &["asks 1", "asks 2", "asks 3"]),
        ("private static final FilterCard filter = new FilterCard(\"x\");".to_string() + &apply("FilterCard f = filter; FilterCard g = f; g.add(new SizePredicate(1)); game.say(\"asks \" + filter.all.size());"), &["asks 1", "asks 2", "asks 3"]),
        ("private static final FilterCard filter = new FilterCard(\"x\");".to_string() + &apply("Arrays.asList(new SizePredicate(1), new SizePredicate(2)).forEach(filter::add); game.say(\"asks \" + filter.all.size());"), &["asks 2", "asks 4"]),
        ("private static final FilterCard filter = new FilterCard(\"x\");".to_string() + &apply("Arrays.asList(1).forEach(i -> { FilterCard f = filter; f.add(new SizePredicate(i)); }); game.say(\"asks \" + filter.all.size());"), &["asks 1", "asks 2", "asks 3"]),
        // By whatever method of XMage's, on whatever part of it, but not on a copy.
        ("private static final FilterCard filter = new FilterCard(\"x\");".to_string() + &apply("filter.setMessage(filter.getMessage() + \"!\"); game.say(\"called \" + filter.getMessage());"), &["called x!", "called x!!", "called x!!!"]),
        ("private static final FilterPair pair = new FilterPair(\"x\");".to_string() + &apply("pair.getOne().add(new SizePredicate(1)); game.say(\"one \" + pair.getOne().all.size());"), &["one 1", "one 2", "one 3"]),
        ("private static final FilterCard filter = new FilterCard(\"x\");".to_string() + &apply("FilterCard f = filter.copy(); f.add(new SizePredicate(1)); game.say(\"copy \" + f.all.size() + filter.all.size());"), &["copy 10", "copy 10"]),
        ("private static final FilterCard filter = new FilterCard(\"x\"); private int all(FilterCard f) { f.add(new SizePredicate(1)); return f.all.size(); }".to_string() + &apply("game.say(\"handed \" + this.all(filter));"), &["handed 1", "handed 2", "handed 3"]),
        // So is one that a field of the card's own has, or that one of its classes is given.
        ("private static final FilterCard filter = new FilterCard(\"x\"); private final FilterCard mine = filter;".to_string() + &apply("mine.add(new SizePredicate(1)); game.say(\"mine \" + mine.all.size());"), &["mine 1", "mine 2", "mine 3", "mine 4"]),
        ("private static final FilterCard filter = new FilterCard(\"x\"); static final Inside inside = new Inside(filter);".to_string() + inside + &apply("game.say(\"inside \" + inside.all() + filter.all.size());"), &["inside 11", "inside 22", "inside 33"]),
        ("private static final FilterCard filter = new FilterCard(\"x\"); static final Inside a = new Inside(filter); static final Inside b = new Inside(filter);".to_string() + inside + &apply("game.say(\"two \" + a.all() + b.all());"), &["two 12", "two 34", "two 56"]),
        ("private static final FilterCard filter = new FilterCard(\"x\"); static final List<Inside> both = new ArrayList<>(); static { both.add(new Inside(filter)); both.add(new Inside(filter)); }".to_string() + inside + &apply("Inside a = both.get(0); Inside b = both.get(1); game.say(\"both \" + a.all() + b.all());"), &["both 12", "both 34", "both 56"]),
        ("private static final FilterCard filter = new FilterCard(\"x\"); static final Inside a = new Inside(new FilterPair(\"y\", filter)); static final Inside b = new Inside(new FilterPair(\"y\", filter)); static class Inside { final FilterPair p; Inside(FilterPair p) { this.p = p; } int all() { p.getOne().add(new SizePredicate(1)); return p.getOne().all.size(); } }".to_string() + &apply("game.say(\"deep \" + a.all() + b.all());"), &["deep 12", "deep 34", "deep 56"]),
        // Or if something else stands for it first: a local, another constant, a field, a block that sets it up.
        ("private static final FilterCard filter = new FilterCard(\"x\"); static final FilterCard two = filter; static final FilterPair pair = new FilterPair(\"y\", filter);".to_string() + &apply("two.add(new SizePredicate(1)); game.say(\"two \" + pair.getOne().all.size());"), &["two 1", "two 2", "two 3"]),
        ("private static final FilterCard filter = new FilterCard(\"x\"); static final FilterCard two = filter.only(new SizePredicate(1)); static final FilterPair pair = new FilterPair(\"y\", filter);".to_string() + &apply("two.add(new SizePredicate(1)); game.say(\"gives \" + pair.getOne().all.size());"), &["gives 2", "gives 3", "gives 4"]),
        ("private static final FilterCard filter = new FilterCard(\"x\"); static class Keeps { FilterCard f; { f = filter; } int all() { f.add(new SizePredicate(1)); return f.all.size(); } }".to_string() + &apply("game.say(\"block \" + new Keeps().all());"), &["block 1", "block 2", "block 3"]),
        ("private static final FilterCard filter = new FilterCard(\"x\"); static class Keeps { FilterCard f; Keeps() { FilterCard g = filter; this.f = g; } int all() { f.add(new SizePredicate(1)); return f.all.size(); } }".to_string() + &apply("game.say(\"local \" + new Keeps().all());"), &["local 1", "local 2", "local 3"]),
        ("private static final FilterCard filter = new FilterCard(\"x\"); static final FilterCard two = 2 > 1 ? filter : null; static final FilterPair pair = new FilterPair(\"y\", filter);".to_string() + &apply("two.add(new SizePredicate(1)); game.say(\"either \" + pair.getOne().all.size());"), &["either 1", "either 2", "either 3"]),
        ("private static final FilterCard filter = new FilterCard(\"x\"); static final FilterPair a = same(new FilterPair(\"y\", filter)); static final FilterPair b = new FilterPair(\"y\", filter); static FilterPair same(FilterPair p) { return p; }".to_string() + &apply("a.getOne().add(new SizePredicate(1)); game.say(\"method \" + b.getOne().all.size());"), &["method 1", "method 2", "method 3"]),
        ("private static final FilterCard filter = new FilterCard(\"x\"); static final FilterPair a = new FilterPair(\"y\", filter); static final FilterPair b = new FilterPair(\"y\", filter);".to_string() + &apply("a.getOne().add(new SizePredicate(1)); game.say(\"both \" + b.getOne().all.size());"), &["both 1", "both 2", "both 3"]),
        ("private static final FilterCard filter = new FilterCard(\"x\"); static final FilterPair a; static final FilterPair b; static { a = new FilterPair(\"y\", filter); b = new FilterPair(\"y\", filter); }".to_string() + &apply("a.getOne().add(new SizePredicate(1)); game.say(\"both \" + b.getOne().all.size());"), &["both 1", "both 2", "both 3"]),
        ("static final FilterCard filter = (FilterCard) Ids.make(); static final Inside a = new Inside(filter); static final Inside b = new Inside(2 > 1 ? filter : null); static class Ids { static Object make() { return new FilterCard(\"x\"); } }".to_string() + inside + &apply("game.say(\"cast \" + a.all() + b.all());"), &["cast 12", "cast 34", "cast 56"]),
        ("static final FilterCard filter = 2 > 1 ? Ids.make() : null; static final Inside a = new Inside(filter); static final Inside b = new Inside(filter); static class Ids { static FilterCard make() { return new FilterCard(\"x\"); } }".to_string() + inside + &apply("game.say(\"chosen \" + a.all() + b.all());"), &["chosen 12", "chosen 34", "chosen 56"]),
        ("static final FilterCard filter = Ids.make(); static final Inside a = new Inside(filter); static final Inside b = new Inside(filter); static class Ids { static FilterCard make() { return new FilterCard(\"x\"); } }".to_string() + inside + &apply("game.say(\"call \" + a.all() + b.all() + filter.all.size());"), &["call 122", "call 344", "call 566"]),
        ("static final FilterCard filter; static final Inside a; static { filter = Ids.make(); a = new Inside(filter); } static class Ids { static FilterCard make() { return new FilterCard(\"x\"); } }".to_string() + inside + &apply("game.say(\"set \" + a.all() + filter.all.size());"), &["set 11", "set 22", "set 33"]),
        (inside.to_string() + &apply("Arrays.asList(1).forEach(i -> { Inside in = new Inside(new FilterCard(\"x\")); game.say(\"in \" + (in != null)); });"), &["in true", "in true", "in true"]),
        // A filter of a method's own begins anew each time, whatever makes it.
        (apply("FilterCard f = new FilterCard(\"x\"); f.add(new SizePredicate(1)); game.say(\"new \" + f.all.size());"), &["new 1", "new 1"]),
        (apply("game.say(\"only \" + new FilterCard(\"x\").only(new SizePredicate(1)).all.size());"), &["only 1", "only 1"]),
        (apply("FilterPair pair = new FilterPair(\"x\", new FilterCard(\"y\")); pair.getOne().add(new SizePredicate(1)); game.say(\"inner \" + pair.getOne().all.size());"), &["inner 1", "inner 1", "inner 1"]),
        (apply("CardsEffect e = new CardsEffect(new FilterCard(\"x\")); e.filter.add(new SizePredicate(1)); game.say(\"kept \" + e.filter.all.size());"), &["kept 1", "kept 1", "kept 1"]),
        ("private static final FilterPair pair = new FilterPair(\"x\");".to_string() + &apply("pair.one.add(new SizePredicate(1)); game.say(\"own one \" + pair.one.all.size());"), &["own one 1", "own one 2", "own one 3"]),
        ("private static final FilterCard filter = new FilterCard(\"x\");".to_string() + &apply("filter.message += \"y\"; game.say(\"called \" + filter.message);"), &["called xy", "called xyy", "called xyyy"]),
        ("private static final FilterCard filter = new FilterCard(\"x\");".to_string() + &apply("filter.message = filter.message + \"z\"; game.say(\"set \" + filter.message);"), &["set xz", "set xzz", "set xzzz"]),
        ("private static int twice(int a) { return a * 2; }".to_string() + &apply("game.say(\"twice \" + twice(2));"), &["twice 4", "twice 4"]),
        ("private int all(FilterCard f) { f.add(new SizePredicate(1)); return f.all.size(); }".to_string() + &apply("game.say(\"given \" + this.all(new FilterCard(\"x\")));"), &["given 1", "given 1"]),
        // What is done to a filter is done before a function can ask for it, wherever that is written.
        ("private static final FilterCard filter = new FilterCard(\"x\"); static { filter.add(new SizePredicate(1)); } private java.util.function.Supplier<FilterCard> of = () -> filter;".to_string() + &apply("game.say(\"asks \" + of.get().all.size());"), &["asks 1", "asks 1"]),
        ("private static final FilterCard filter = new FilterCard(\"x\"); static { filter.add(new SizePredicate(1)); } static class Inside extends AsksEffect { Inside() { super(() -> filter); } Inside(Inside i) { super(i); } public Inside copy() { return new Inside(this); } }".to_string() + &apply("new Inside().apply(game, source);"), &["asks 1", "asks 1"]),
        // What something makes for a constant is made once too, and what it needs is there before it.
        ("private static final String key = \"k\" + UUID.randomUUID();".to_string() + &apply("game.say(\"key \" + key.equals(key));"), &["key true", "key true"]),
        ("private static final List<UUID> all = Arrays.asList(Ids.id); static class Ids { static final UUID id = UUID.randomUUID(); }".to_string() + &apply("game.say(\"in \" + all.contains(Ids.id));"), &["in true", "in true"]),
        ("private static final List<UUID> all = new ArrayList<>(); static { all.add(Ids.id); } static class Ids { static final UUID id = UUID.randomUUID(); }".to_string() + &apply("game.say(\"put in \" + all.contains(Ids.id));"), &["put in true", "put in true"]),
        ("private static final Inside inside = new Inside(); static class Inside { static final UUID id = UUID.randomUUID(); final List<UUID> all = new ArrayList<>(); Inside() { this.all.add(id); } boolean good() { return all.contains(id); } }".to_string() + &apply("game.say(\"deeper \" + inside.good());"), &["deeper true", "deeper true"]),
        // So it is if that is only a part of what the constant is, whoever has it.
        ("private static final String key = \"k\" + UUID.randomUUID(); private static final List<String> all = Arrays.asList(key, key);".to_string() + &apply("game.say(\"keys \" + all.contains(key) + all.get(0).equals(all.get(1)));"), &["keys truetrue", "keys truetrue"]),
        ("private static final int most = Collections.max(Arrays.asList(1, 2)) + 1;".to_string() + &apply("game.say(\"most \" + most);"), &["most 3", "most 3"]),
        ("private static final FilterCard filter = new FilterCard(\"x\"); private static final List<FilterCard> both = new ArrayList<>(); static { both.add(filter); both.add(filter); }".to_string() + &apply("both.get(0).add(new SizePredicate(1)); game.say(\"put \" + both.get(1).all.size());"), &["put 1", "put 2", "put 3"]),
        // A constant can be called what a local of the block that sets it is called here.
        ("static final Inside a; static final Inside b; static { FilterCard f = new FilterCard(\"x\"); FilterCard g = new FilterCard(\"y\"); g.add(new SizePredicate(1)); a = new Inside(f); b = new Inside(g); }".to_string() + inside + &apply("game.say(\"letters \" + a.all() + b.all());"), &["letters 12", "letters 23", "letters 34"]),
        ("private static final UUID id = UUID.randomUUID(); private static final List<UUID> all = make(); private static List<UUID> make() { return Arrays.asList(id); }".to_string() + &apply("game.say(\"made \" + all.contains(id));"), &["made true", "made true"]),
        ("private static final Inside inside = new Inside(); static class Inside { static final UUID id = UUID.randomUUID(); final List<UUID> all = new ArrayList<>(); Inside() { this.fill(); } void fill() { this.all.add(id); } boolean good() { return all.contains(id); } }".to_string() + &apply("game.say(\"filled \" + inside.good());"), &["filled true", "filled true"]),
        // That each of them speaks of itself is no reason to make one before what it needs.
        ("private static final Inside inside = new Inside(); static class Inside { Other got; Inside() { this.fill(); } void fill() { this.got = Other.one; } boolean good() { return got != null && inside == this; } } static class Other { static final Other one = new Other(); boolean me() { return one == this; } }".to_string() + &apply("game.say(\"self \" + inside.good() + Other.one.me());"), &["self truetrue", "self truetrue"]),
        ("static final Inside inside = new Inside(); static class Inside { Inside was; Inside() { this.was = inside; } }".to_string() + &apply("game.say(\"early \" + (inside.was == null));"), &["early true", "early true"]),
        ("static final Inside two = new Inside(2, null); static final Inside one = new Inside(1, two); static class Inside { final Inside next; Inside(int n, Inside next) { this.next = next; } boolean good() { return next == two && this == one; } }".to_string() + &apply("game.say(\"order \" + one.good());"), &["order true", "order true"]),
        ("static final Inside inside = new Inside(); static class Inside { Other got; Inside() { this.fill(); } void fill() { this.got = Other.one; } } static class Other { static final Other one = new Other(); boolean good() { return inside.got == this; } }".to_string() + &apply("game.say(\"sure \" + (inside.got == Other.one) + Other.one.good());"), &["sure truetrue", "sure truetrue"]),
        // Nor is it that what it needs goes round in a circle. XMage's classes may ask for that too.
        ("static final Mine mine = new Mine(); static class Mine extends AsksFirst { public Object first() { return Other.one; } }  static class Other { static final Other one = new Other(); static final Other two = new Other(); boolean both() { return one != two; } }".to_string() + &apply("game.say(\"asked \" + (mine.got == Other.one) + Other.two.both());"), &["asked truetrue", "asked truetrue"]),
        ("private static final Inside inside = new Inside(); static class Inside { Other got; Inside() { this.fill(); } void fill() { this.got = Other.one; } } static class Other { static final Other one = new Other(); static final Other two = new Other(); boolean both() { return one != two; } }".to_string() + &apply("game.say(\"circle \" + (inside.got == Other.one) + Other.two.both());"), &["circle truetrue", "circle truetrue"]),
        // Each of these speaks of the other, but only once both are there.
        ("private static final Inside inside = new Inside(1); static class Inside { static final Inside other = new Inside(2); final int n; Inside(int n) { this.n = n; } int both() { return n + other.n + inside.n; } }".to_string() + &apply("game.say(\"both \" + inside.both());"), &["both 4", "both 4"]),
        // One thing can be part of another.
        ("private static final UUID id = UUID.randomUUID(); private static final List<UUID> all = Arrays.asList(id);".to_string() + &apply("game.say(\"part \" + all.contains(id));"), &["part true", "part true"]),
        ("private static final UUID id = UUID.randomUUID(); private static final List<UUID> all = new ArrayList<>(); static { all.add(id); }".to_string() + &apply("game.say(\"part \" + all.contains(id));"), &["part true", "part true"]),
        ("private static final FilterCard filter = new FilterCard(\"x\"); private static final FilterPair pair = new FilterPair(\"y\", filter); static { filter.add(new SizePredicate(1)); }".to_string() + &apply("filter.add(new SizePredicate(1)); game.say(\"part \" + (pair.getOne() == filter) + filter.all.size());"), &["part true2", "part true3", "part true4"]),
        ("enum Small implements Predicate<Card> { instance; private final FilterCard f = new FilterCard(\"x\").only(new SizePredicate(1)); private final CardsEffect cards = new CardsEffect(new FilterCard(\"x\")); public boolean apply(Card c) { return f.all.size() == 1 && cards.filter != null; } }".to_string() + &apply("game.say(\"small \" + Small.instance.apply(null));"), &["small true", "small true"]),
        ("private static final Inside inside = new Inside(); static class Inside { final List<UUID> all = new ArrayList<>(); Inside() { for (int i = 0; i < 2; i++) { this.all.add(Ids.id); } } } static class Ids { static final UUID id = UUID.randomUUID(); }".to_string() + &apply("game.say(\"begun \" + inside.all.contains(Ids.id));"), &["begun true", "begun true"]),
        // What a copy gives is needed too, where something makes a copy of what it is given.
        ("static class Mine extends FilterCard { static final Mine one = new Mine(); Mine() { super(\"x\"); } public Mine copy() { return one; } } static class Uses { static final Inside first = new Inside(new Mine()); } static class Inside { final FilterCard f; Inside(FilterCard f) { this.f = f.copy(); } }".to_string() + &apply("game.say(\"copy \" + (Uses.first.f == Mine.one));"), &["copy true", "copy true"]),
        ("static class Mine extends DrawEffect { UUID got; Mine() { super(1); } Mine(Mine old) { super(old); this.got = Ids.id; } public Mine copy() { return new Mine(this); } } static class Uses { static final Inside first = new Inside(new Mine()); } static class Inside { final Mine m; Inside(Mine m) { this.m = m.copy(); } } static class Ids { static final UUID id = UUID.randomUUID(); }".to_string() + &apply("game.say(\"from \" + (Uses.first.m.got == Ids.id));"), &["from true", "from true"]),
        ("enum Small implements Ability { instance; public void addEffect(Effect e) { } public List<Effect> getEffects() { return null; } public Small copy() { return null; } }".to_string() + &apply("game.say(\"none \" + (Small.instance.copy() == null));"), &["none true", "none true"]),
        ("enum Small implements Ability { instance; public void addEffect(Effect e) { } public List<Effect> getEffects() { return null; } public Small copy() { return instance; } }".to_string() + &apply("game.say(\"same \" + (Small.instance.copy() == Small.instance));"), &["same true", "same true"]),
        // What a class has for itself is there before any one thing of it is, also if it has that from XMage's.
        ("static class Mine extends AsksFirst { final int n; Mine() { this(some() + least); } Mine(int n) { this.n = n; } static int twice() { return 2 * some(); } public Object first() { return least; } }".to_string() + &apply("Mine m = new Mine(); game.say(\"has \" + m.n + Mine.twice() + m.got);"), &["has 543", "has 543"]),
        ("enum Only { instance; static int all() { return values().length; } int more() { return ordinal() + values().length; } }".to_string() + &apply("game.say(\"all \" + Only.all() + Only.instance.more() + Only.instance.ordinal());"), &["all 110", "all 110"]),
        ("enum Only { instance; static Only of() { return valueOf(\"instance\"); } String called() { return name(); } }".to_string() + &apply("game.say(\"is \" + Only.of().called());"), &["is instance", "is instance"]),
        // That of something else is not its own.
        ("static int getTurn() { return 9; }".to_string() + &apply("game.say(\"turn \" + game.getTurn() + getTurn());"), &["turn 49", "turn 49"]),
        (apply("Object o = source; if (o instanceof EntersAbility && !(o instanceof Card)) { EntersAbility it = (EntersAbility) o; game.say(\"effects \" + it.getEffects().size()); }"), &["effects 1", "effects 1"]),
    ];
    for (own, says) in cases {
        let [java, ours] = plays(&own, "", "");
        assert!(java.len() > says.len() - 1 && java.iter().zip(says).all(|(a, b)| a == b), "the test itself is wrong: {own} {java:?}");
        assert_eq!(ours, java, "{own}");
    }
    // Only what one would not think of is said of a copy.
    let small = |gives: &str| {
        let own = format!("enum Small implements Ability {{ instance; public void addEffect(Effect e) {{ }} public List<Effect> getEffects() {{ return null; }} public Small copy() {{ return {gives}; }} }} {}", apply("game.say(\"\" + Small.instance);"));
        text_of("Bear", &card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", &own)))
    };
    assert_eq!(small("this"), small("instance"));
    assert_eq!(["this", "null"].map(|gives| small(gives).contains("own_copy")), [false, true]);
    // A constant that the constructor puts in a field, or gives one of the card's own classes.
    let own = "private static final FilterCard filter = new FilterCard(\"x\"); private FilterCard f;".to_string() + &apply("f.add(new SizePredicate(1)); game.say(\"\" + f.all.size());");
    assert_eq!(plays(&own, "this.f = filter;", "this.f = effect.f;"), [["1", "2", "3", "4"], ["1", "2", "3", "4"]]);
    let own = "private static final FilterCard filter = new FilterCard(\"x\"); private Inside in;".to_string() + inside + &apply("game.say(\"\" + in.all());");
    assert_eq!(plays(&own, "Inside i = new Inside(filter); this.in = i;", "this.in = effect.in;"), [["1", "2", "3", "4"], ["1", "2", "3", "4"]]);
    let own = "private static final FilterCard filter = new FilterCard(\"x\"); private FilterCard f; private void keep(FilterCard f) { this.f = f; }".to_string() + &apply("f.add(new SizePredicate(1)); game.say(\"\" + f.all.size());");
    assert_eq!(plays(&own, "this.keep(filter);", "this.f = effect.f;"), [["1", "2", "3", "4"], ["1", "2", "3", "4"]]);
    let own = "private static final FilterCard filter = new FilterCard(\"x\"); private FilterPair p;".to_string() + &apply("p.getOne().add(new SizePredicate(1)); game.say(\"\" + p.getOne().all.size());");
    assert_eq!(plays(&own, "this.p = new FilterPair(\"y\", filter);", "this.p = effect.p;"), [["1", "2", "3", "4"], ["1", "2", "3", "4"]]);
    assert_eq!(plays(&own, "FilterPair q = new FilterPair(\"y\", filter); FilterPair r = q; this.p = r;", "this.p = effect.p;"), [["1", "2", "3", "4"], ["1", "2", "3", "4"]]);
    let own = "private static final FilterCard filter = new FilterCard(\"x\"); private FilterCard f;".to_string() + &apply("game.say(\"\" + f.all.size());");
    assert_eq!(plays(&own, "FilterCard g = filter.only(new SizePredicate(1)); this.f = g;", "this.f = effect.f;"), [["1", "1", "1", "2"], ["1", "1", "1", "2"]]);
    let own = "private static final FilterCard filter = new FilterCard(\"x\"); private Keeps k; static class Keeps { FilterPair p; int all() { p.getOne().add(new SizePredicate(1)); return p.getOne().all.size(); } }".to_string() + &apply("game.say(\"\" + k.all());");
    assert_eq!(plays(&own, "Keeps k = new Keeps(); k.p = new FilterPair(\"y\", filter); this.k = k;", "this.k = effect.k;"), [["1", "2", "3", "4"], ["1", "2", "3", "4"]]);
    let own = "private static final FilterCard filter = new FilterCard(\"x\"); private Keeps k; static class Keeps { FilterCard f; int all() { f.add(new SizePredicate(1)); return f.all.size(); } }".to_string() + &apply("game.say(\"\" + k.all());");
    assert_eq!(plays(&own, "Keeps k = new Keeps(); k.f = filter; this.k = k;", "this.k = effect.k;"), [["1", "2", "3", "4"], ["1", "2", "3", "4"]]);
    // What is made for a constant is there once, whoever has it, and a definition says so.
    let filter = "private static final FilterCard filter = new FilterCard(\"x\");";
    let of = |made: &str, body: &str| text_of("Bear", &card("Bear", &format!("this.addAbility(new EntersAbility(new BearEffect())); {made}"), &effect("Bear", "", &format!("{filter} {}", apply(body)))));
    for body in ["", "game.say(filter.getMessage());"] {
        let both = of("this.addAbility(new EntersAbility(new CardsEffect(BearEffect.filter)));", body);
        assert!(both.contains("cards_effect(shared1)") && both.ends_with("shared1 = filter_card(\"x\")\n"), "{both}");
    }
    // Also if one of its classes is given it inside of something else.
    let pairs = "class PairsEffect extends OneShotEffect { FilterPair p; PairsEffect(FilterPair p) { super(Outcome.Benefit); this.p = p; } PairsEffect(PairsEffect e) { super(e); this.p = e.p; } public PairsEffect copy() { return new PairsEffect(this); } public boolean apply(Game game, Ability source) { return true; } }";
    let made = format!("this.addAbility(new EntersAbility(new PairsEffect(new FilterPair(\"y\", filter)))); }} {filter} static void none() {{");
    let text = text_of("Bear", &card("Bear", &made, pairs));
    assert!(text.ends_with("\nshared1 = filter_card(\"x\")\n"), "{text}");
    // It is known what it is, so that one of two constructors is meant, and written out to the longest one.
    let pair = of("this.addAbility(new EntersAbility(new PairEffect(1, BearEffect.filter)));", "");
    assert!(pair.contains("pair_effect(1, filter: shared1)"), "{pair}");
    // For a number nothing is made, and it is written out.
    let of = |own: &str, made: &str| text_of("Bear", &card("Bear", made, "").replace("    private Bear(", &format!("    {own}\n    private Bear(")));
    assert!(of("private static final int n = 1 + 2; private int twice() { return n * 2; }", "").contains("give (1 + 2) * 2"));
    let twice = of("private static final DrawEffect one = new DrawEffect(1);", "this.addAbility(new EntersAbility(one)); this.addAbility(new EntersAbility(one));");
    assert!(twice.contains("  ability(enters(shared1))\n  ability(enters(shared1))\n\nshared1 = draw(1)\n"), "{twice}");
    // The tool says which ones there are, by the whole name of their class.
    let ids = effect("Bear", "", &("static class Ids { static final UUID id = UUID.randomUUID(); }".to_string() + &apply("game.say(\"\" + Ids.id);")));
    let java = card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &ids);
    assert_eq!(converted(&[("Bear", java)], "").cards[0].clone().unwrap().2, [("BearEffect.Ids".to_string(), "id".to_string())]);
    // The card's constructor speaks of `more` and `all`. One is made from the other, and that one by a method, from `id`.
    let own = "private static final List<Object> all = make(); private static final UUID id = UUID.randomUUID(); private static final List<Object> more = Arrays.asList(all); private static List<Object> make() { return Arrays.asList(id); }";
    let java = card("Bear", "this.addAbility(new EntersAbility(new DrawEffect(more.size() + all.size())));", "").replace("    private Bear(", &format!("    {own}\n    private Bear("));
    let java = converted(&[("Bear", java)], "").cards.remove(0).unwrap().1;
    let order: Vec<&str> = java.lines().filter_map(|l| l.trim().strip_prefix("static final Object shared")?.split_once(" = ")).map(|l| l.1).collect();
    assert_eq!(order, ["UUID.randomUUID();", "Bear.make();", "Arrays.asList(Bear.shared2);"], "{java}");
    // A copy has what the first one was given, or not, as the Java has it.
    let own = "private int n;".to_string() + &apply("game.say(\"n\" + n);");
    assert_eq!(plays(&own, "this.n = 5;", "this.n = effect.n;"), [["n5", "n5", "n5", "n5"], ["n5", "n5", "n5", "n5"]]);
    assert_eq!(plays(&own, "this.n = 5;", ""), [["n0", "n0", "n0", "n0"], ["n0", "n0", "n0", "n0"]]);
    // What a field gets from another has to be there by then.
    let own = "private String text;".to_string() + &apply("game.say(text);");
    assert_eq!(plays(&own, "staticText = \"first\"; this.text = staticText; staticText = \"then\";", "this.text = effect.text;"), [["first", "first", "first", "first"], ["first", "first", "first", "first"]]);
    let own = "private String text; private int n; private String name() { return \"n\" + n; } private boolean fill() { this.text = \"full\"; return true; }".to_string() + &apply("game.say(text + n);");
    let same = |made: &str, says: &str| assert_eq!(plays(&own, made, "this.text = effect.text; this.n = effect.n;"), [[says; 4], [says; 4]], "{made}");
    same("int k = n; this.n = 7; this.text = \"k\" + k;", "k07");
    same("String t = staticText; staticText = \"then\"; this.text = \"\" + \"then\".equals(t);", "false0");
    same("String t = this.name(); this.n = 5; this.text = t;", "n05");
    same("String t = this.name() + \"!\"; this.n = 5; this.text = t;", "n0!5");
    let given = |made: &str| plays(&("static class Inside { int n; FilterCard f; Inside(FilterCard f) { ".to_string() + made + " } }" + &apply("Inside i = new Inside(new FilterCard(\"x\")); game.say(i.f.getMessage() + i.n);")), "", "");
    assert_eq!(given("this.n = 5; f.setMessage(\"n\" + n); this.n = 6; this.f = f;"), [["n56"; 4], ["n56"; 4]]);
    // One that nobody asks for the answer still did something.
    same("boolean ok = this.fill();", "full0");
    same("List<String> all = new ArrayList<>(); boolean ok = all.add(\"x\"); this.n = all.size();", "null1");
    same("FilterCard f = new FilterCard(\"x\"); String was = f.getMessage(); f.setMessage(\"y\"); this.text = was + f.getMessage();", "xy0");
    same("FilterCard f = new FilterCard(\"x\"); this.text = f.getMessage(); f.setMessage(\"y\"); this.text += f.getMessage();", "xy0");
    let given = |made: &str| plays(&("static class Inside { int n; FilterCard f; FilterCard g; Inside(FilterCard f) { ".to_string() + made + " } }" + &apply("Inside i = new Inside(new FilterCard(\"x\")); game.say(i.f.getMessage() + i.n);")), "", "");
    for made in ["String t = f.getMessage(); f.setMessage(\"yy\"); this.f = f; this.n = t.length();", "this.n = f.getMessage().length(); f.setMessage(\"yy\"); this.f = f; this.g = f;"] {
        assert_eq!(given(made), [["yy1"; 4], ["yy1"; 4]], "{made}");
    }
    assert_eq!(given("FilterCard h = new FilterCard(\"x\"); this.keep(h); h.setMessage(\"yy\"); this.f = h; } void keep(FilterCard f) { this.n = f.getMessage().length();"), [["yy1"; 4], ["yy1"; 4]]);
    // What is done in one of two cases is not done in the other.
    for choice in ["this.e = b ? e.setText(\"yes\") : e;", "this.ok = b && e.setText(\"yes\") == e; this.e = e;", "this.ok = !b || e.setText(\"yes\") == e; this.e = e;"] {
        let own = format!("static class Inside {{ Effect e; boolean ok; Inside(boolean b) {{ Effect e = new DrawEffect(1); {choice} }} }}");
        assert_eq!(plays(&(own + &apply("game.say(\"t\" + new Inside(false).e.getText());")), "", ""), [["t"; 4], ["t"; 4]], "{choice}");
        // Nor if it is something that the class is given.
        let own = format!("static class Inside {{ Effect e; boolean ok; Inside(boolean b, Effect e) {{ {choice} }} }}");
        assert_eq!(plays(&(own + &apply("game.say(\"t\" + new Inside(false, new DrawEffect(1)).e.getText());")), "", ""), [["t"; 4], ["t"; 4]], "{choice}");
    }
    // It does so each time that a card is made: that is once for the first three here, and again for the last one.
    let counts = own.clone() + " private static final List<Object> all = new ArrayList<>(); private static int next() { all.add(\"x\"); return all.size(); } private static final FilterCard filter = new FilterCard(\"x\"); private static final Effect draw = new DrawEffect(1);";
    let steps = |made: &str, first: &str, then: &str| assert_eq!(plays(&counts, made, "this.text = effect.text; this.n = effect.n;"), [[first, first, first, then], [first, first, first, then]], "{made}");
    steps("int a = next() + 0; this.n = next() * 10 + a;", "null21", "null43");
    steps("String t = filter.getMessage(); filter.setMessage(t + \"y\"); this.text = t + filter.getMessage();", "xxy0", "xyxyy0");
    steps("Effect e = draw.setText(\"y\"); this.text = draw.getText();", "y0", "y0");
    // What is made is made once, for all that have it.
    same("String[] k = {\"a\"}; List<Object> all = Arrays.asList(k, k); this.n = all.get(0) == all.get(1) ? 1 : 2;", "null1");
    same("String k = \"k\" + UUID.randomUUID(); List<String> all = Arrays.asList(k, k); this.n = all.get(0).equals(all.get(1)) ? 1 : 2;", "null1");
    // A function that is given in the constructor has what was done to a filter by then.
    let own = "private static final FilterCard filter = new FilterCard(\"x\"); static { filter.add(new SizePredicate(1)); } private java.util.function.Supplier<FilterCard> of;".to_string() + &apply("game.say(\"f\" + of.get().all.size());");
    assert_eq!(plays(&own, "this.of = () -> filter;", "this.of = effect.of;"), [["f1", "f1", "f1", "f1"], ["f1", "f1", "f1", "f1"]]);
    // And what looks at a field before it is set finds nothing there.
    let own = "private int n; private String text; private void note() { this.text = \"n\" + n; }".to_string() + &apply("game.say(text);");
    assert_eq!(plays(&own, "this.note(); this.n = 5;", "this.text = effect.text;"), [["n0", "n0", "n0", "n0"], ["n0", "n0", "n0", "n0"]]);
    assert_eq!(plays(&own, "this.n = 5; this.note();", "this.text = effect.text;"), [["n5", "n5", "n5", "n5"], ["n5", "n5", "n5", "n5"]]);
}

#[test]
fn a_constructor_is_only_kept_step_by_step_if_that_matters() {
    let own = "private static final FilterPair pair = new FilterPair(\"y\"); private static final DrawEffect filter = new DrawEffect(1); static { filter.setText(pair.getMessage()); } private static final List<Object> all = new ArrayList<>(); private static int next() { all.add(\"x\"); return all.size(); }";
    let text = |made: &str| text_of("Bear", &card("Bear", made, "").replace("    private Bear(", &format!("    {own}\n    private Bear(")));
    let asks = "this.addAbility(new EntersAbility(new DrawEffect(new FilterCard(\"a\").getMessage().length())));";
    let uses = "f.setMessage(\"b\"); this.addAbility(new EntersAbility(new PairEffect(1, f)));";
    for made in [
        // Nothing is asked of an object here, or only of one that was there before this one.
        format!("FilterCard f = new FilterCard(\"a\"); String t = String.join(\"c\", \"d\"); this.addAbility(new EntersAbility(new PairEffect(1, new FilterCard(t)))); {uses}"),
        format!("{asks} FilterCard f = new FilterCard(\"a\"); {uses}"),
        // What is asked for a constant is another matter.
        format!("FilterCard f = new FilterCard(\"a\"); Effect e = filter; this.addAbility(new EntersAbility(e)); {uses}"),
        format!("{asks} this.addAbility(new EntersAbility(filter)); FilterCard f = new FilterCard(\"a\"); {uses}"),
        // Something is done to an object that is there already, and it is always done.
        format!("FilterCard f = new FilterCard(\"a\"); Effect e = new DrawEffect(1); this.addAbility(new EntersAbility((DrawEffect) e.setText(\"c\"))); {uses}"),
    ] {
        let text = text(&made);
        assert!(!text.contains("making") && text.contains("pair_effect(1, filter: filter_card(\"a\") with [") && text.contains("\"b\""), "{made}: {text}");
    }
    let matters = text(&format!("FilterCard f = new FilterCard(\"a\"); this.addAbility(new EntersAbility(new DrawEffect(f.getMessage().length()))); {uses}"));
    assert!(matters.contains("  making\n"), "{matters}");
    // Nor does it matter to a class what another one asked.
    let none = "public boolean apply(Game game, Ability source) { return true; }";
    let text_of_effect = |made: &str, own: &str| text_of("Bear", &card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", made, &format!("{own} {none}"))));
    let two = text_of_effect("this.n = new FilterCard(\"a\").getMessage().length(); this.in = new Inside();", "private int n; private Inside in; static class Inside { FilterCard f; Inside() { FilterCard f = new FilterCard(\"x\"); f.setMessage(\"b\"); this.f = f; } }");
    assert!(!two.contains("making"), "{two}");
    // Or that a local is the class itself, which was asked something.
    let itself = text_of_effect("this.text = this.getText(); Effect e = this.setText(\"a\");", "private String text;");
    assert!(!itself.contains("making") && itself.contains("set_text(\"a\")"), "{itself}");
    // A method of its own can do anything, so nothing changes places then.
    let [one, other] = ["this.addAbility(new EntersAbility(new DrawEffect(next())));", "this.power = new MageInt(next());"];
    for (first, then, order) in [(one, other, ["ability", "power"]), (other, one, ["power", "ability"])] {
        let text = text(&format!("{first} {then}"));
        assert!(text.find(order[0]).unwrap() < text.find(order[1]).unwrap(), "{text}");
    }
}

#[test]
fn two_cards_are_told_apart_by_anything_that_they_consist_of() {
    let look_at = |java: String, constants: &[&str]| {
        let files = Files::new(&[("Bear", java)]);
        let mut vm = files.vm();
        let card = bear(&mut vm).unwrap_or_else(|e| panic!("{}", vm.describe(&e)));
        let constants: Vec<_> = constants.iter().map(|n| (class("BearKeeps"), n.to_string())).collect();
        same::look(&mut vm, &class("Bear"), &card, &constants)
    };
    let look = |made: &str, classes: &str, constants: &[&str]| look_at(card("Bear", made, classes), constants);
    let seen = |made: &str, classes: &str| look(made, classes, &[]).unwrap();
    use same::differs;
    let draws = |n: u8| seen(&format!("this.addAbility(new EntersAbility(new DrawEffect({n})));"), "");
    assert_eq!(differs(&draws(1), &draws(1)), None);
    assert_eq!(differs(&draws(1), &draws(2)).unwrap(), "amount = Int(1) and amount = Int(2)");
    // By a value of an enum, and by what a function holds.
    let kind = |k: &str| seen(&format!("this.subtype.add(SubType.{k});"), "");
    assert_eq!(differs(&kind("BEAR"), &kind("BEAR")), None);
    assert_eq!(differs(&kind("BEAR"), &kind("ELF")).unwrap(), "mage.constants.SubType#0 and mage.constants.SubType#1");
    let holds = |text: &str| seen(&format!("String t = \"{text}\"; this.addAbility(new EntersAbility(new AsksEffect(() -> new FilterCard(t))));"), "");
    assert_eq!(differs(&holds("x"), &holds("x")), None);
    assert!(differs(&holds("x"), &holds("y")).unwrap().contains("\"y\""), "{:?}", differs(&holds("x"), &holds("y")));
    // By what a copy of it is like.
    let copies = |then: &str| look_at(card("Bear", "this.power = new MageInt(1);", "").replace("super(card);", &format!("super(card); {then}")), &[]).unwrap();
    assert_eq!(differs(&copies(""), &copies("")), None);
    assert_eq!(differs(&copies(""), &copies("this.power = null;")).unwrap(), "power = the same as 1 and power = Null");
    // What its own classes and their fields are called is nothing about a card.
    let own = |name: &str, on: &str, field: &str, n: u8| {
        let class = format!("class {name} extends {on} {{ private int {field} = {n}; {name}() {{ super(new DrawEffect(1)); }} {name}({name} o) {{ super(o); this.{field} = o.{field}; }} public {name} copy() {{ return new {name}(this); }} }}");
        seen(&format!("this.addAbility(new {name}());"), &format!("abstract class Built extends EntersAbility {{ Built(Effect e) {{ super(e); }} Built(Built o) {{ super(o); }} }} {class}"))
    };
    let first = own("BearAbility", "EntersAbility", "left", 1);
    assert_eq!(differs(&first, &own("OtherAbility", "EntersAbility", "times", 1)), None);
    assert_eq!(differs(&first, &own("BearAbility", "EntersAbility", "left", 2)).unwrap(), "my0 = Int(1) and my0 = Int(2)");
    // What they are built on is.
    let effect = |on: &str, made: &str| seen("this.addAbility(new EntersAbility(new BearEffect()));", &format!("class BearEffect extends {on} {{ BearEffect() {{ super({made}); }} BearEffect(BearEffect e) {{ super(e); }} public BearEffect copy() {{ return new BearEffect(this); }} public boolean apply(Game game, Ability source) {{ return true; }} }}"));
    assert!(differs(&effect("OneShotEffect", "Outcome.Benefit"), &effect("DrawEffect", "1")).unwrap().contains("DrawEffect"));
    // Two things that are alike are not one thing in two places.
    let twice = |second: &str| seen(&format!("Effect e = new DrawEffect(1); EntersAbility a = new EntersAbility(e); a.addEffect({second}); this.addAbility(a);"), "");
    assert_eq!(differs(&twice("e"), &twice("e")), None);
    let why = differs(&twice("e"), &twice("new DrawEffect(1)")).unwrap();
    assert!(why.starts_with("the same as ") && why.contains("DrawEffect {"), "{why}");
    // And it is told which of them is there again.
    let keeps = |all: &str| look("", &format!("class BearKeeps {{ static final UUID id = UUID.randomUUID(); static final FilterCard one = new FilterCard(\"x\"); static final FilterCard two = new FilterCard(\"x\"); static final List<Object> all = Arrays.asList({all}); }}"), &["all"]).unwrap();
    assert_eq!(differs(&keeps("one, two, one"), &keeps("one, two, one")), None);
    assert!(differs(&keeps("one, two, one"), &keeps("one, two, two")).is_some());
    assert_eq!(differs(&keeps("id, id"), &keeps("id, id")), None);
    assert!(differs(&keeps("id, id"), &keeps("id, UUID.randomUUID()")).is_some());
    // Nor are two ids one id, in a text or by themselves. Which ones they are is another thing each time.
    let ids = |made: &str| seen(&format!("UUID id = UUID.randomUUID(); EntersAbility a = new EntersAbility(new DrawEffect(1).setText(\"of \" + id)); a.addEffect(new DrawEffect(1).setText(\"of \" + {made})); this.addAbility(a);"), "");
    assert_eq!(differs(&ids("id"), &ids("id")), None);
    assert!(differs(&ids("id"), &ids("UUID.randomUUID()")).unwrap().contains("of id1"), "{:?}", differs(&ids("id"), &ids("UUID.randomUUID()")));
    // A constant is told by what it is too, and by where the card has it.
    let keeps = |given: &str, one: &str, two: &str| look(&format!("this.addAbility(new EntersAbility(new CardsEffect({given})));"), &format!("class BearKeeps {{ static final FilterCard one = new FilterCard(\"{one}\"); static final FilterCard two = {two}; }}"), &["one", "two"]).unwrap();
    let first = keeps("BearKeeps.one", "x", "new FilterCard(\"x\")");
    assert_eq!(differs(&first, &keeps("BearKeeps.one", "x", "new FilterCard(\"x\")")), None);
    for other in [keeps("BearKeeps.two", "x", "new FilterCard(\"x\")"), keeps("new FilterCard(\"x\")", "x", "new FilterCard(\"x\")"), keeps("BearKeeps.one", "x", "BearKeeps.one"), keeps("BearKeeps.one", "x", "new FilterCard(\"y\")")] {
        assert!(differs(&first, &other).is_some(), "{other}");
    }
    assert_eq!(look("", "class BearKeeps { }", &["one"]).unwrap_err(), "mage.cards.b.BearKeeps has no one");
    // One that has more to it is another one, whichever is looked at first.
    assert_eq!([differs("a\nb", "a"), differs("a", "a\nb")].map(|d| d.unwrap()), ["b and nothing", "nothing and b"]);
}

#[test]
fn a_card_is_played_from_its_definition_if_it_has_one() {
    let files = Files::whole(&[("Bear", card("Bear", "this.power = new MageInt(2);", ""))]);
    let power = |own: Definitions| {
        let prog = Program::with(&[files.0.clone()], own);
        prog.take_notes();
        let mut vm = Vm::new(prog.clone());
        let known = prog.find_str(&class("Bear")).is_some();
        let made = known.then(|| bear(&mut vm).unwrap_or_else(|e| panic!("{}", vm.describe(&e))));
        let seen = made.map(|c| same::look(&mut vm, &class("Bear"), &c, &[]).unwrap().lines().find(|l| l.trim().starts_with("n = ")).unwrap().trim().to_string());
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
fn a_definition_waits_for_a_file_of_xmages_that_is_gone_for_a_moment() {
    let files = Files::whole(&[("Bear", card("Bear", "", ""))]);
    let bear = "card([creature], {1}{G})\n\npart1 = once(benefit)\n  on apply\n    give yes\n";
    for gone in ["mage/cards/CardImpl", "mage/abilities/effects/OneShotEffect"] {
        let prog = Program::with(&[files.0.clone()], Definitions::from_iter([(intern(&class("Bear")), bear.into())]));
        let (at, aside) = (files.0.join(format!("{gone}.java")), files.0.join("aside"));
        std::fs::rename(&at, &aside).unwrap();
        // As with a file that cannot be read, so that a game that needs the card is not taken for a broken one.
        let down = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| prog.find_str(&class("Bear"))));
        assert!(down.unwrap_err().is::<crate::disk::Unread>(), "{gone}");
        std::fs::rename(&aside, &at).unwrap();
        assert!(prog.find_str(&class("Bear")).is_some(), "{gone}");
        let mut vm = Vm::new(prog);
        let copied = new(&mut vm, &class("BearPart1"), &[]).and_then(|part| vm.call(&part, intern("copy"), &[]));
        assert!(copied.is_ok(), "{gone}: {}", copied.err().map_or(String::new(), |e| vm.describe(&e)));
    }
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
    // Nothing else is left beside it.
    assert_eq!(std::fs::read_dir(dir.join("xmage/b")).unwrap().count(), 1);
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
    let name = "VaporousDjinn";
    let p = crate::vm::ours::PATCHES.iter().find(|p| p.class == class(name)).unwrap();
    let java = |asks: &str| card(name, &format!("this.addAbility(new EntersAbility(new {name}Effect()));"), &effect(name, "", &format!("public boolean apply(Game game, Ability source) {{ Object controller = game; Object permanent = source; {asks} game.say(\"both\"); }} return true; }}")));
    let def = text_of(name, &java(p.from));
    assert!(def.contains("if a != nothing and b != nothing"), "{def}");
    // Nor does it get words then, that nothing would use.
    let other = converted(&[(name, java("if (null != controller && game.getTurn() > 3) {"))], "");
    assert!(other.cards[0].clone().unwrap_err().contains("is there 0 times, not 1"));
    assert_eq!(tool::rows_of(&other.more).collect::<Vec<_>>(), Vec::<&str>::new());
    // It says so, and what was written before that, or before the engine mended something else, is not played.
    let (rest, last) = def.trim_end().rsplit_once("\n\n").unwrap();
    assert_eq!(Some(last), crate::vm::ours::mark(p.class).map(|m| format!("mended = \"{m}\"")).as_deref());
    let old = |c: &str, def: &str| stale(&Definitions::from_iter([(intern(&class(c)), def.to_string().into())])).len();
    assert_eq!([old(name, &def), old(name, rest), old(name, &format!("{rest}\n\nmended = \"0123\"\n"))], [0, 1, 1]);
    assert_eq!([old("Bear", BEARS_TEXT), old("Bear", &format!("{BEARS_TEXT}\n{last}\n"))], [0, 1]);
}

#[test]
fn a_definition_that_nobody_can_read_is_no_way_to_start() {
    let all = |defs: &[(&str, &'static str)]| Definitions::from_iter(defs.iter().map(|(c, d)| (intern(&class(c)), (*d).into())));
    let good = ("Bear", "card([creature], {1}{G})\n  power(3)\n");
    assert_eq!(readable(&all(&[good])), Ok(()));
    let why = readable(&all(&[good, ("Elf", "card([creature], {G})\n  strength(3)\n"), ("Ant", " \n"), ("Boar", "shared1 = draw(1)\n")])).unwrap_err();
    assert!(why.starts_with("3 of its definitions cannot be read, such as mage.cards.a.Ant: there is nothing in it; mage.cards.b.Boar: line 1: there is no card"), "{why}");
    assert!(why.contains("mage.cards.e.Elf: line 2:") && why.contains("strength") && !why.contains("Bear"), "{why}");
}

#[test]
fn nothing_that_is_done_to_something_gets_lost_on_the_way_to_java() {
    let files = Files::new(&[]);
    let prog = Program::with(&[files.0.clone()], Default::default());
    let lib = Arc::new(Lib::new(&prog));
    let words = tool::words(&lib, WORDS, "").unwrap();
    let filter = X::With(Box::new(X::New("FilterCard".into(), vec![X::Str("x".into())])), vec![X::Call(Box::new(X::var("$")), "add".into(), vec![X::Null])]);
    let java = |of: X, begin: Vec<St>| {
        let part = Part { name: "card".into(), make: X::New("CardImpl".into(), vec![of]), begin, ..Default::default() };
        java::file(&lib, &words, &class("Bear"), &Card { parts: vec![part], ..Default::default() })
    };
    let made = java(filter.clone(), vec![]).unwrap();
    assert_eq!(made.matches(".add(null);").count(), 1, "{made}");
    let single = |mods: Vec<X>| {
        let enum_ = Part { name: "part1".into(), make: X::New("Predicate".into(), vec![]), single: true, mods, ..Default::default() };
        let card = Part { name: "card".into(), make: X::New("CardImpl".into(), vec![]), ..Default::default() };
        java::file(&lib, &words, &class("Bear"), &Card { parts: vec![card, enum_], ..Default::default() }).map(|java| java.contains("enum BearPart1 implements Predicate {\n    instance;"))
    };
    assert_eq!(single(vec![]), Ok(true));
    assert_eq!(single(vec![X::Set("=".into(), Box::new(X::var("my1")), Box::new(X::Int(3)))]).unwrap_err(), "part1 is one thing for all, and is told how each one is made");
    // In a method there is no way to say this, and it is not said without what is done to it.
    let wrong = "something is done to what is made in the middle of an expression";
    let size = St::Do(X::Call(Box::new(X::var("this")), "size".into(), vec![filter]));
    assert_eq!(java(X::Null, vec![size.clone()]).unwrap_err(), wrong);
    let later = X::Fn(vec![], vec![size]);
    assert_eq!(java(later.clone(), vec![]).unwrap_err(), wrong);
    let given = X::With(Box::new(X::New("FilterCard".into(), vec![X::Null])), vec![X::Call(Box::new(X::var("$")), "add".into(), vec![later])]);
    assert_eq!(java(given, vec![]).unwrap_err(), wrong);
}

#[test]
fn the_rules_find_a_filter_in_the_class_of_a_card_with_a_definition() {
    // For a word in it to change, what XMage has as a constant is one in the Java of the definition too, wherever a method has it.
    let asked = |of: &str| {
        let own = format!("private static final FilterCard one = new FilterCard(\"x\"); private static final FilterCard two = new FilterCard(\"y\"); public boolean apply(Game game, Ability source) {{ {of} }}");
        converted(&[("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", &own)))], "").cards.remove(0).unwrap().1
    };
    for (of, both) in [("return new CardsEffect(one).apply(game, source);", false), ("return one.match(null);", false), ("FilterCard f = game.getTurn() > 1 ? one : two; return f.match(null);", true), ("List<FilterCard> all = new ArrayList<>(); all.add(one); all.add(two); return all.isEmpty();", true)] {
        let java = asked(of);
        let has = |line: &str| java.lines().any(|l| l.trim() == line);
        assert_eq!([has("static final FilterCard shared1 = new FilterCard(\"x\");"), has("static final FilterCard shared2 = new FilterCard(\"y\");")], [true, both], "{java}");
        assert_eq!(java.matches("new FilterCard(").count(), 1 + both as usize, "{java}");
    }
    // One that the method makes for itself is made each time.
    let java = asked("return new CardsEffect(new FilterCard(\"z\")).apply(game, source);");
    assert!(java.contains("return new CardsEffect(new FilterCard(\"z\")).apply(game, source);"), "{java}");
    let bear = card("Bear", "", "");
    // They ask for the card's class by the name of its file.
    let files = Files::whole(&[("Bear", bear), ("Boar", card("Boar", "", &effect("Boar", "", "")))]);
    let prog = Program::with(&[files.0.clone()], Definitions::from_iter([(intern(&class("Bear")), "card([creature], {1}{G})\n\npart1 = once(benefit)\n  on apply\n    give yes\n".into())]));
    // A part of a definition is no class that another file could mean, as that of a card in Java is.
    let near = |c: &str| prog.stray(intern("mage.cards.b"), intern(c)).is_some();
    assert_eq!(["BearPart1", "BoarEffect"].map(near), [false, true]);
    assert_eq!(["Bear", "Boar"].map(|c| prog.class(prog.find_str(&class(c)).unwrap()).file.path.clone()), ["Bear.java", "Boar.java"]);
}

#[test]
fn what_cannot_be_said_is_left_to_xmage() {
    let body = |b: &str| vec![("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", &format!("public boolean apply(Game game, Ability source) {{ {b} return true; }}"))))];
    assert_eq!(refused(&body("game.say(\"a\");")), "it was converted");
    assert_eq!(refused(&body("top: for (;;) { for (;;) { break top; } }")), "BearEffect: a jump to a label");
    assert_eq!(refused(&body("try { game.say(\"a\"); } catch (RuntimeException e) { }")), "BearEffect: a try");
    // Nor if the words would lead back to something else.
    let twice = converted(&body("Ability a = source;"), "type thing = Game\ntype thing = Ability\n").cards.remove(0).unwrap_err();
    assert!(twice.starts_with("the words mean something else than the Java"), "{twice}");
    // A class inside another may use what only that one has, and a part of its own has no such thing around it.
    let inside = |of: &str, uses: &str| {
        let own = format!("int left = 2; public boolean apply(Game game, Ability source) {{ return new Inside().get() > 1; }} class Inside{of} {{ int mine = 3; int get() {{ return {uses}; }} }}");
        refused(&[("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", &own)))])
    };
    assert_eq!(inside("", "mine"), "it was converted");
    assert_eq!(inside("", "left"), "Inside: whose left is meant?");
    assert_eq!(inside(" extends MageInt", "n"), "it was converted");
    assert_eq!(inside(" extends MageInt", "left"), "Inside: whose left is meant?");
    // A method is the card's own only if what it is asked of has it, with as many things.
    let asks = |uses: &str| {
        let own = format!("class Calf extends DrawEffect {{ Calf() {{ super(1); }} String getText(int n) {{ return \"a\"; }} String get() {{ return this.getText(); }} int sole() {{ return 1; }} }} class Elf {{ String getText() {{ return \"b\"; }} }} public boolean apply(Game game, Ability source) {{ game.say(\"\" + {uses}); return true; }}");
        text_of("Bear", &card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", &own)))
    };
    let text = asks("new Calf().get() + new Elf().getText()");
    assert!(text.contains("give this.text()") && text.contains("part3().my_get_text()"), "{text}");
    // If nobody knows what it is asked of, it is, if nothing of XMage's has one called so.
    let text = asks("new Calf().sole() + new ArrayList<Calf>().get(0).sole()");
    assert_eq!(text.matches(".my_sole()").count(), 2, "{text}");
    // These would be played, and wrongly.
    let of = |own: &str, made: &str| refused(&[("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", made, &format!("{own} public boolean apply(Game game, Ability source) {{ return true; }}"))))]);
    assert_eq!(of("int many(List<Object> all) { return 1; }", ""), "it was converted");
    assert_eq!(of("int many(Object... all) { return 1; }", ""), "BearEffect: many, a method that takes anything");
    assert_eq!(of("<T> int many(T of) { return 1; }", ""), "BearEffect: many, a method that takes anything");
    assert_eq!(of("String getTEXT() { return \"a\"; }", ""), "BearEffect: getTEXT, which would be taken for another method");
    assert_eq!(of("public static String getText() { return \"a\"; }", ""), "BearEffect: getText, which hides one of what it is built on");
    assert_eq!(of("private static final double half = 0.5; double get() { return half; }", ""), "it was converted");
    assert_eq!(of("private static final double half = 2; double get() { return 5 / half; }", ""), "BearEffect: what is given as double can be another kind of number");
    assert_eq!(of("private static final double half; static { half = 2; } double get() { return 5 / half; }", ""), "BearEffect: what is given as double can be another kind of number");
    assert_eq!(of("private static final Integer one = 1; void less(List<Integer> all) { all.remove(one); }", ""), "BearEffect: what is given as Integer can be another kind of number");
    for (ty, x) in [("int", "(2 > 1 ? 'a' : 1)"), ("int", "(2 > 1 ? 1 : 'a')"), ("char", "-'a'"), ("Integer", "-(Integer) 1"), ("Object", "~1"), ("Object", "Math.max(1, 2) + 1"), ("Object", "-Math.max(1, 2)"), ("float", "(float) 1"), ("float", "Collections.max(new ArrayList<Float>())"), ("Object", "(float) 1"), ("Object", "(short) 1"), ("Object", "(byte) 1"), ("short", "(short) 1"), ("byte", "(byte) 1"), ("char", "(2 > 1 ? 'a' : 1)"), ("double", "1 / 2"), ("double", "Math.max(1, 2)"), ("double", "(2 > 1 ? 1 : 2)"), ("long", "1 + 2"), ("char", "1"), ("int", "'a'"), ("int", "(2 > 1 ? 'a' : 'b')"), ("Integer", "1 + 0"), ("Integer", "-1"), ("Integer", "(2 > 1 ? 1 : 2)"), ("Integer", "(2 > 1 ? 1 : null)"), ("Object", "1"), ("Object", "(2 > 1 ? null : 2L)")] {
        let other = format!("what is given as {ty} can be another kind of number");
        assert_eq!(of(&format!("private static final {ty} one = {x}; Object get() {{ return Arrays.asList(one); }}"), ""), format!("BearEffect: {other}"), "{ty} {x}");
        assert_eq!(of("private Object all;", &format!("{ty} one = {x}; this.all = Arrays.asList(one);")), format!("BearEffect: {other}"), "{ty} {x}");
    }
    for (ty, x) in [("long", "(2 > 1 ? 1L : 2L)"), ("long", "(Integer) 1 + 1L"), ("long", "(Character) 'a' + 1L"), ("long", "(Long) 1L + 1"), ("double", "(Double) 1.0 + 1"), ("long", "+1L"), ("double", "+1.5"), ("double", "1 / 2.0"), ("double", "'a' * 0.5"), ("long", "1 + 2L"), ("char", "'a'"), ("int", "'a' + 1"), ("int", "-'a'"), ("int", "+1"), ("int", "(2 > 1 ? 1 : 2)"), ("Object", "\"a\" + 1 + \"b\""), ("Object", "1 + (\"a\" + 2)"), ("Integer", "(Integer) 1"), ("Integer", "null"), ("Object", "\"a\" + 1"), ("String", "\"a\" + 1"), ("String", "String.valueOf(1) + 2"), ("boolean", "2 > 1"), ("boolean", "true | false")] {
        assert_eq!(of(&format!("private static final {ty} one = {x}; Object get() {{ return Arrays.asList(one); }}"), ""), "it was converted", "{ty} {x}");
    }
    // Whatever that is called, and if nobody knows what it is.
    let path = |ty: &str, x: &str| of(&format!("static class Inside {{ static final int one = 1; static final double half = 0.5; static class More {{ static final int two = 2; }} }} private static final {ty} it = {x}; Object get() {{ return Arrays.asList(it); }}"), "");
    for x in ["Inside.one", "BearEffect.Inside.one", "BearEffect.Inside.More.two"] {
        assert_eq!(path("int", x), "it was converted", "{x}");
        for ty in ["Integer", "Object", "Comparable", "double"] {
            assert!(path(ty, x).ends_with(&format!("what is given as {ty} can be another kind of number")), "{ty} {x}: {}", path(ty, x));
        }
    }
    assert_eq!(path("double", "BearEffect.Inside.half"), "it was converted");
    for (ty, x) in [("Integer", "\"a\".length()"), ("Object", "Arrays.asList(1).size()"), ("Number", "Math.max(1, 2)"), ("int", "\"a\".charAt(0)"), ("int", "(2 > 1 ? 1 : \"a\".charAt(0))")] {
        assert_eq!(path(ty, x), format!("BearEffect: what is given as {ty} can be another kind of number"), "{x}");
    }
    for (ty, x) in [("int", "Math.max(1, 2) + 1"), ("int", "-Math.max(1, 2)"), ("UUID", "UUID.randomUUID()"), ("List<Object>", "Arrays.asList(1)")] {
        assert_eq!(path(ty, x), "it was converted", "{x}");
    }
    assert_eq!(of("private static final int one = +'a'; Object get() { return Arrays.asList(one); }", ""), "BearEffect: a plus in front of something");
    // Nor is one handed on to another constructor as what it is not.
    let hands = |n: &str| of(&format!("static class Inside {{ Object held; Inside(double n) {{ this(n / 2, \"x\"); }} Inside(double n, String s) {{ this.held = n + s; }} }} Object get() {{ return new Inside({n}); }}"), "");
    assert_eq!(hands("5.0"), "it was converted");
    assert!(hands("5").ends_with("what is given as double can be another kind of number"), "{}", hands("5"));
    assert_eq!(of("private int n; private int m;", "int k = n; this.n = 7; this.m = k;"), "it was converted");
    // What is set is no constant, however it is set and wherever.
    let counts = |own: &str, made: &str| {
        let why = of(&format!("private static int n = 0; private static boolean any = false; private static List<Object> all = new ArrayList<>(); {own}"), made);
        // Whichever of its classes does it.
        why.rsplit(": ").next().unwrap().to_string()
    };
    let constant = "something sets a constant of a class";
    assert_eq!(counts("int get() { int n = 2; n++; return any ? n : all.size() + this.n; }", ""), "it was converted");
    for sets in ["++n", "--n", "n++", "n--", "n = 2", "n += 1", "n |= 1", "n ^= 1", "n %= 2", "any |= n > 0", "any &= n > 0", "this.n++", "BearEffect.n++", "all = null"] {
        assert_eq!(counts(&format!("int get() {{ {sets}; return n; }}"), ""), constant, "{sets}");
        assert_eq!(counts(&format!("static class Inside {{ int get() {{ java.util.function.Supplier<Object> f = () -> {{ {}; return null; }}; return n; }} }} Object get() {{ return new Inside(); }}", sets.replace("this.", "")), ""), constant, "{sets}");
    }
    assert_eq!(counts("private int m;", "this.m = n++;"), constant);
    let inside = "static class Inside { static int n = 0; static class More { static int n = 0; } }";
    for sets in ["Inside.n++", "BearEffect.Inside.n++", "BearEffect.Inside.n = 2", "--BearEffect.Inside.More.n", "BearEffect.Inside.More.n += 1", "Map.Entry.n = 2"] {
        assert_eq!(counts(&format!("void get() {{ {sets}; }} {inside}"), ""), constant, "{sets}");
    }
    // Java lets one thing of a class stand for the class.
    for uses in ["e.n++; return n;", "return e.n;", "return game.now().n;"] {
        assert_eq!(counts(&format!("int get(Game game, BearEffect e) {{ {uses} }}"), ""), "n is of a class, and is asked of one of its things", "{uses}");
    }
    assert_eq!(counts("private static boolean some; boolean get() { return some; }", ""), "some has no value by then");
    assert_eq!(counts("private static Object none; private static final java.util.function.Supplier<Object> two = () -> none; Object get() { return two.get(); }", ""), "none has no value by then");
    // A class inside another one can be called by the names of both.
    let inside = "static class Inside { static final int one = 1; static int two() { return 2; } static class More { static final int three = 3; } }";
    for uses in ["BearEffect.Inside.one", "BearEffect.Inside.two()", "BearEffect.Inside.More.three"] {
        assert_eq!(counts(&format!("int get() {{ return {uses}; }} {inside}"), ""), "it was converted", "{uses}");
        assert_eq!(counts(&format!("private int held; {inside}"), &format!("this.held = {uses};")), "it was converted", "{uses}");
    }
    assert_eq!(counts(&format!("java.util.function.Supplier<Object> get() {{ return BearEffect.Inside::two; }} {inside}"), ""), "it was converted");
    let inside = "static class Inside { static final int one = 1; static final FilterCard two = new FilterCard(\"in\"); static class More { static final int three = 3; } } enum Only { instance }";
    let all = "\"\" + BearEffect.Inside.one + BearEffect.Inside.two.getMessage() + BearEffect.Inside.More.three + (BearEffect.Only.instance != null)";
    let says = |what: &str| format!("public boolean apply(Game game, Ability source) {{ game.say({what}); return true; }}");
    assert_eq!(plays(&format!("{inside} {}", says(all)), "", ""), [["1in3true"; 4], ["1in3true"; 4]]);
    assert_eq!(plays(&format!("private String held; {inside} {}", says("held")), &format!("this.held = {all};"), "this.held = effect.held;"), [["1in3true"; 4], ["1in3true"; 4]]);
    // Not all that looks like a class is one, and one of XMage's stays that.
    let own = "static class Inside { static final int one = 1; } static final int Half = 2; public boolean apply(Game game, Ability source) { game.say(\"\" + BearEffect.Half + Aaa.Inside.one + Inside.one); return true; }";
    let cards = [("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", own)))];
    let files = Files::new(&cards);
    files.put("mage/Aaa", "public class Aaa { public static class Inside { public static final int one = 7; } }");
    let (text, java, _) = converted_from(files, &cards, "").cards.remove(0).unwrap();
    assert!(java.contains("((\"\" + 2) + Aaa.Inside.one) + 1)"), "{text}{java}");
    // What a constructor hands on is said in its class, and not where that is made.
    let hands = "static class Inside { int n; Inside() { this(make()); } Inside(int n) { this.n = n; }";
    let two = format!("static int make() {{ return 1; }} {hands} static int make() {{ return 2; }} }} {}", says("\"\" + new Inside().n + make()"));
    assert_eq!(plays(&two, "", ""), [["21"; 4], ["21"; 4]]);
    // So is the value of a constant, and a local of that has nothing to do with one that is called the same here.
    let holds = "static int make() { return 1; } static class Inside { static final int one = make() + 0; static final FilterCard two; static { FilterCard f = new FilterCard(\"in\"); f.setMessage(\"two\"); two = f; } static int make() { return 2; } }";
    assert_eq!(plays(&format!("{holds} {}", says("\"\" + Inside.one + make() + Inside.two.getMessage()")), "", ""), [["21two"; 4], ["21two"; 4]]);
    let given = "static class Only { static final FilterCard one; static { String t = \"o\"; one = new FilterCard(t); } } static class Inside { List<FilterCard> all; Inside(FilterCard f) { f.setMessage(\"a\"); this.all = Arrays.asList(Only.one, f); } }";
    assert_eq!(plays(&format!("{given} {}", says("new Inside(new FilterCard(\"x\")).all.get(1).getMessage()")), "", ""), [["a"; 4], ["a"; 4]]);
    // Nor has what a function is given to do with a local that is called the same where that is used, or made.
    let big = "static class Inside { int n = 3; } static class Only { static final Predicate<Inside> big = i -> i.n > 1; }";
    let asks = "public boolean apply(Game game, Ability source) { Card c = null; game.say(\"\" + Arrays.asList(Only.big).get(0).apply(new Inside()) + c); return true; }";
    assert_eq!(plays(&format!("{big} {asks}"), "", ""), [["truenull"; 4], ["truenull"; 4]]);
    let big = "static class Inside { int n = 3; int size() { return n; } } static class Only { int of; Predicate<Inside> big = i -> i.n > 1; Only(Card c) { this.of = c == null ? 1 : c.size(); } }";
    assert_eq!(plays(&format!("{big} {}", asks.replace("Only.big", "new Only(null).big")), "", ""), [["truenull"; 4], ["truenull"; 4]]);
    // It can have locals of its own.
    let big = "static class Inside { int n = 3; } static class Other { int m = 1; int n = 4; } static class Only { static final Predicate<Object> big = o -> { Inside i = (Inside) o; return i.n == 3; }; }";
    assert_eq!(plays(&format!("{big} {asks}"), "", ""), [["truenull"; 4], ["truenull"; 4]]);
    let other = "static class Other { int m = 1; int n = 4; } static class Inside { int n = 3; }";
    let body = "Predicate<Object> p = o -> { Inside i = (Inside) o; return i.n == 3; }; Other j = new Other(); Object k = new Inside(); game.say(p.test(k) + \"\" + j.n); return true;";
    assert_eq!(plays(&format!("{other} public boolean apply(Game game, Ability source) {{ {body} }}"), "", ""), [["true4"; 4], ["true4"; 4]]);
    let more = "class Uses { static final String one = Collections.max(new ArrayList<FilterCard>()).copy().getMessage(); }";
    let made = |first: &str| refused(&[("Bear", card("Bear", &format!("this.addAbility(new EntersAbility(new BearEffect({first}, Uses.one)));"), &(effect("Bear", "", "BearEffect(Object a, Object b) { super(Outcome.Benefit); } public boolean apply(Game game, Ability source) { return true; } String getMessage() { return null; }") + more)))]);
    for first in ["1", "new FilterCard(\"x\")"] {
        assert_eq!(made(first), "whose getMessage is meant?", "{first}");
    }
    // A block that every constructor begins with has none, or they would be called like what those are given.
    assert_eq!(of("private List<Object> all; { for (Object o : all) { o.hashCode(); } }", ""), "BearEffect: a block that every constructor begins with, with locals");
    // It comes after all the fields.
    assert_eq!(of("int n = 1; { n = 5; } static int m = 2;", ""), "it was converted");
    assert_eq!(of("int n = 1; { n = 5; } int m = n + 1;", ""), "BearEffect: a field with a value after a block that every constructor begins with");
    assert_eq!(of("private List<Object> all; { all = new ArrayList<>(); }", ""), "it was converted");
    assert_eq!(counts(&format!("static int make() {{ return 1; }} {hands} }} Object get() {{ return new Inside(); }}"), ""), "whose make is meant?");
    // `<T> T get(Class<T> of)` gives one of the class that it is given.
    let finds = |gives: &str, call: &str| {
        let own = format!("static class Inside {{ int size() {{ return 3; }} }} public boolean apply(Game game, Ability source) {{ return {call}.size() > 1; }}");
        let cards = [("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", &own)))];
        let files = Files::new(&cards);
        files.put("mage/game/Game", &format!("public class Game {{ public Game now() {{ return this; }} {gives} }}"));
        converted_from(files, &cards, "").cards.remove(0).err().unwrap_or("it was converted".into())
    };
    let one = "public <T> T find(Class<T> of) { return null; } public <T> T find(Class<T> of, int n) { return null; } public Object find(String of) { return null; } public static <T> T first(Class<T> of) { return null; } public static Object first(String of) { return null; } public static Object first() { return null; }";
    for call in ["game.find(Inside.class)", "game.now().find(Inside.class)", "game.find(Inside.class, 1)", "Game.first(Inside.class)"] {
        assert_eq!(finds(one, call), "it was converted", "{call}");
    }
    for other in ["public <T> T find(Class<?> of, T one) { return one; }", "public <T, U> T find(Class<U> of, Object one) { return null; }", "public <T> T[] find(Class<T> of, Object one) { return null; }", "public <T> T find(Object of, Object one) { return null; }"] {
        assert_eq!(finds(other, "game.find(Inside.class, null)"), "BearEffect: whose size is meant?", "{other}");
    }
    // One of the card's own is what that is built on, and so is a list of those.
    for (gives, given) in [("Effect pick(Effect e)", "new BearEffect()"), ("Effect pick(Effect[] e)", "all")] {
        let cards = [("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", &format!("static class Inside {{ int size() {{ return 3; }} }} public boolean apply(Game game, Ability source) {{ BearEffect[] all = null; return game.pick({given}).size() > 1; }}"))))];
        let files = Files::new(&cards);
        files.put("mage/game/Game", &format!("public class Game {{ public {gives} {{ return null; }} public String pick(Object o) {{ return null; }} }}"));
        assert_eq!(converted_from(files, &cards, "").cards.remove(0).err(), Some("BearEffect: whose size is meant?".into()), "{given}");
    }
    assert_eq!(finds("public String pick(Effect e) { return null; } public String pick(Object o) { return null; }", "game.pick(new BearEffect())"), "it was converted");
    assert_eq!(finds("public Box<Inside> box() { return null; } public static class Box<T> { public T get() { return null; } }", "game.box().get()"), "BearEffect: whose size is meant?");
    // Nor one whose first value is a part of something else, and nor does another one that nobody uses.
    assert_eq!(counts("private static final int[] many = {1}; private static int first = many[0]; int get() { return first++; }", ""), constant);
    assert_eq!(counts("private static int one = 1; private static final int two = one++ + 0; int get() { return one; }", ""), "it has to be put together step by step");
    assert_eq!(counts("private static int one = 1; private static final java.util.function.Supplier<Object> two = () -> later++; private static int later = 1; Object get() { return two.get(); }", ""), constant);
    assert_eq!(counts("private static int one; static { one = 1; } int get() { return one; }", ""), "it was converted");
    assert_eq!(counts("private static int[] many = {1}; int get() { return many[0]++; }", ""), "it was converted");
    // Which of two a name means goes by what it is given to.
    let takes = |own: &str| of(&format!("static boolean fits(Card c) {{ return true; }} {own} java.util.function.Predicate<Card> get() {{ return BearEffect::fits; }}"), "");
    assert_eq!(takes(""), "it was converted");
    assert_eq!(takes("static boolean fits(Card c, Game game) { return false; }"), "BearEffect: which fits is meant?");
    assert_eq!(of("static boolean getText(Card c) { return true; } Object get() { java.util.function.Predicate<Card> p = BearEffect::getText; return p; }", ""), "BearEffect: which getText is meant?");
    assert_eq!(of("boolean fits(Card c) { return true; } Object get() { java.util.function.Predicate<Card> p = (2 > 1 ? this : null)::fits; return p; }", ""), "BearEffect: whose fits is meant?");
    // What several constants have would be one for each of them.
    let has = |made: &str| of(&format!("static final Inside one; static final Inside two; static {{ FilterCard f = new FilterCard(\"x\"); {made} }} static class Inside {{ final FilterCard f; Inside(FilterCard f) {{ this.f = f; }} }}"), "List<Object> both = Arrays.asList(one, two);");
    assert_eq!(has("one = new Inside(f); two = new Inside(null);"), "it was converted");
    assert_eq!(has("one = new Inside(f); two = new Inside(f);"), "BearEffect: something that several constants have, and that is none itself");
    // What was asked of one of them may have another answer by the end.
    let asks = |then: &str| of(&format!("static final FilterCard filter = new FilterCard(\"x\"); static final String text = filter.getMessage(); static {{ {then} }}"), "List<Object> both = Arrays.asList(filter, text);");
    let either = "static final FilterCard one; static final FilterCard two; static { FilterCard f = new FilterCard(\"x\"); one = 2 > 1 ? f : null; two = 2 > 1 ? f : null; }";
    assert_eq!(of(either, "List<Object> both = Arrays.asList(one, two);"), "BearEffect: something that several constants have, and that is none itself");
    assert_eq!(asks(""), "it was converted");
    assert_eq!(asks("filter.setMessage(\"y\");"), "BearEffect: it has to be put together step by step");
    let copied = |then: &str| of(&format!("static final FilterCard filter = new FilterCard(\"x\"); static final FilterCard other = filter.copy(); static {{ {then} }}"), "List<Object> both = Arrays.asList(filter, other);");
    assert_eq!(copied("other.setMessage(\"y\");"), "it was converted");
    assert_eq!(copied("filter.setMessage(\"y\");"), "BearEffect: it has to be put together step by step");
    // But it can be asked for what is done to it, which is done in order.
    let steps = |made: &str| of(&format!("static final List<Object> all = new ArrayList<>(); static final FilterCard filter = new FilterCard(\"x\"); static final FilterPair pair = new FilterPair(\"y\", new FilterCard(\"z\")); static {{ {made} }}"), "List<Object> three = Arrays.asList(all, filter, pair);");
    assert_eq!(steps("pair.getOne().setMessage(\"a\"); pair.getOne().setMessage(\"b\");"), "it was converted");
    assert_eq!(steps("filter.setMessage(filter.getMessage() + \"a\"); filter.setMessage(filter.getMessage() + \"b\");"), "it was converted");
    assert_eq!(steps("filter.setMessage(pair.getMessage()); pair.getOne().setMessage(\"a\");"), "BearEffect: it has to be put together step by step");
    assert_eq!(steps("filter.add(new FilterPair(\"c\", filter).getOne().all.get(0));"), "BearEffect: it has to be put together step by step");
    // A copy is one of what was there by then.
    assert_eq!(steps("filter.setMessage(\"a\"); all.add(filter.copy());"), "it was converted");
    assert_eq!(steps("all.add(filter.copy()); filter.setMessage(\"a\");"), "BearEffect: it has to be put together step by step");
    assert_eq!(has("one = new Inside(2 > 1 ? f : null); two = new Inside(f);"), "BearEffect: something that several constants have, and that is none itself");
    let twice = |made: &str| of("private Effect one; private Effect two; private Object three;", &format!("this.one = new DrawEffect(1); {made}"));
    assert_eq!(twice("Effect b = new DrawEffect(2); this.two = b; this.three = b;"), "it was converted");
    assert_eq!(twice("Object b = new EntersAbility(this.one); this.two = null; this.three = Arrays.asList(b, b);"), "it was converted");
    // Nor can it be told by its name from then on, if it asks for what is only there later.
    let inside = |n: &str| of("private int n; private Inside in; private Inside other; static class Inside { Inside(Effect e) { this(e, e); } Inside(Effect a, Effect b) { List<Object> both = Arrays.asList(a, b); } }", &format!("this.other = new Inside(null, null); this.n = 5; this.in = new Inside(new DrawEffect({n}));"));
    assert_eq!(inside("5"), "it was converted");
    assert_eq!(inside("n"), "BearEffect: something for several places that asks for something");
    // What a constructor is given may be something else by the time that it uses it.
    let inside = |made: &str| text_of("Bear", &card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", &format!("private Inside in = new Inside(1, 2); static class Inside {{ Effect e; Inside(int n, int m) {{ {made} }} }} public boolean apply(Game game, Ability source) {{ return true; }}"))));
    let text = inside("n = n + 1; this.e = new DrawEffect(n); this.e = new DrawEffect(m);");
    assert!(text.contains("draw(b)") && !text.contains("a + 1 + 1"), "{text}");
    let text = inside("n = n + 1; this.e = new DrawEffect(n);");
    assert!(text.contains("draw(a + 1)"), "{text}");
    let text = inside("int k = n; n = m; m = k; this.e = new PairEffect(m, n > 1);");
    assert!(text.contains("pair_effect(a, b > 1"), "{text}");
    let with = |made: &str, classes: &str| refused(&[("Bear", card("Bear", &format!("{made} this.addAbility(new EntersAbility(new DrawEffect(1)));"), classes))]);
    assert_eq!(with("Effect e = new DrawEffect(1); this.abilities.forEach(a -> a.addEffect(e));", ""), "a function that holds something made before it");
    let predicate = |made: &str, own: &str| with(&format!("FilterCard f = new FilterCard(\"x\"); f.add({made}); this.addAbility(new EntersAbility(new CardsEffect(f)));"), &format!("class BearPredicate<T> implements Predicate<Card> {{ int n; {own} public boolean apply(Card c) {{ return n > 0; }} }}"));
    assert_eq!(predicate("new BearPredicate(1)", "BearPredicate() { this.n = 1; } BearPredicate(int n) { this.n = n; }"), "it was converted");
    assert_eq!(predicate("new BearPredicate<>()", "BearPredicate() { this.n = 1; } BearPredicate(int n) { this.n = n; }"), "it was converted");
    assert_eq!(predicate("new BearPredicate<Map<List<Object>, String>>(1)", "BearPredicate() { this.n = 1; } BearPredicate(int n) { this.n = n; }"), "it was converted");
    assert_eq!(predicate("new mage.cards.b.BearPredicate(1)", "BearPredicate() { this.n = 1; } BearPredicate(int n) { this.n = n; }"), "it was converted");
    assert_eq!(predicate("new BearPredicate(1)", "BearPredicate(int n, int m) { this.n = n; } BearPredicate(String n) { this.n = n.length(); }"), "it was converted");
    assert_eq!(predicate("null", "BearPredicate() { this.n = 1; } BearPredicate(int n) { this.n = n; }"), "it was converted");
    assert_eq!(predicate("BearPredicate.get()", "static Predicate<Card> get() { return null; } BearPredicate() { this.n = 1; } BearPredicate(int n) { this.n = n; }"), "BearPredicate: no call of any of its constructors was found");
    assert_eq!(predicate("new BearPredicate(1, 2, 3)", "BearPredicate(String a) { this.n = 1; } BearPredicate(int... n) { this.n = n.length; }"), "BearPredicate: a constructor for any number of things");
    assert_eq!(predicate("new BearPredicate(1)", "BearPredicate(int... n) { this.n = n.length; }"), "BearPredicate: a constructor for any number of things");
    let makes = |by: &str| predicate(&format!("new BearPredicate(1)); java.util.function.Supplier<Object> s = {by}; f.add(null"), "BearPredicate() { this.n = 1; } BearPredicate(int n) { this.n = n; }");
    for by in ["FilterCard::new", "BearPredicate[]::new"] {
        assert_eq!(makes(by), "it was converted", "{by}");
    }
    for by in ["BearPredicate::new", "BearPredicate<List<Object>>::new"] {
        assert_eq!(makes(by), "BearPredicate: nobody says which of its constructors new is", "{by}");
    }
    assert_eq!(predicate("new BearPredicate(1)); f.add(new BearPredicate<>()", "BearPredicate() { this(1); } BearPredicate(int n) { this.n = n; }"), "it was converted");
    assert_eq!(predicate("new BearPredicate(1)); f.add(new BearPredicate<>()", "BearPredicate() { this.n = 1; } BearPredicate(int n) { this.n = n; }"), "BearPredicate: more than one constructor");
    // One that hands on to another calls that, however many there are in between.
    let hands = "BearPredicate() { this(1, 2); } BearPredicate(int n, int m) { this(n + m, m, 3); } BearPredicate(String s) { this.n = 7; } BearPredicate(int n, int m, int k) { this.n = n; }";
    let text = |made: &str, own: &str| {
        let java = card("Bear", &format!("FilterCard f = new FilterCard(\"x\"); f.add({made}); this.addAbility(new EntersAbility(new CardsEffect(f)));"), &format!("class BearPredicate<T> implements Predicate<Card> {{ int n; {own} public boolean apply(Card c) {{ return n > 0; }} }}"));
        text_of("Bear", &java)
    };
    assert_eq!(text("new BearPredicate()", hands), text("new BearPredicate(1 + 2, 2, 3)", "BearPredicate(int n, int m, int k) { this.n = n; }"));
    // Wherever it is called, in a class without a name or for a field.
    let size = "BearPredicate(int n) { this.n = n; } BearPredicate(int n, int m) { this.n = m; }";
    let nameless = text("new Predicate<Card>() { public boolean apply(Card c) { return new BearPredicate(1).apply(c); } }", size);
    let field = text("new BearPredicate.Inside()", &format!("{size} static class Inside implements Predicate<Card> {{ BearPredicate p = new BearPredicate(1); public boolean apply(Card c) {{ return p.apply(c); }} }}"));
    for text in [nameless, field] {
        assert!(text.contains("part2(1)") && text.contains("part2(a: int) = ") && text.contains("my1 = a"), "{text}");
    }
    // One without a name is none of those that have one.
    let made = "class Made1 implements Predicate<Card> { public boolean apply(Card c) { return false; } }";
    let two = "FilterCard f = new FilterCard(\"x\"); f.add(new Made1()); f.add(new Predicate<Card>() { public boolean apply(Card c) { return true; } }); this.addAbility(new EntersAbility(new CardsEffect(f)));";
    let two = text_of("Bear", &card("Bear", two, made));
    assert!(two.contains("give yes") && two.contains("give no"), "{two}");
    // Nor is the next one, also if it had to be looked up in between which constructors are called.
    let nameless = |gives: &str| format!("new Predicate<Card>() {{ public boolean apply(Card c) {{ return {gives}; }} }}");
    let calf = |name: &str, gives: &str| format!("class {name} implements Predicate<Card> {{ int n; {name}(int n) {{ this.n = n; }} {name}(int n, int m) {{ this.n = m; }} public boolean apply(Card c) {{ {gives} }} }}");
    let first = calf("Calf", &format!("Predicate<Card> p = {}; return p.apply(c);", nameless("false")));
    let made = format!("FilterCard f = new FilterCard(\"x\"); f.add({}); f.add(new Calf(1)); this.addAbility(new EntersAbility(new CardsEffect(f)));", nameless("true"));
    let two = text_of("Bear", &card("Bear", &made, &first));
    assert!(two.contains("give yes") && two.contains("give no"), "{two}");
    // What its method is given is not what is called so around it.
    let first = |gives: &str| card("Bear", &made, &calf("Calf", &format!("Predicate<Card> p = {}; return p.apply(c);", nameless(gives))));
    let two = text_of("Bear", &first("c.size() > 5"));
    assert!(two.contains("give the_card.size() > 5"), "{two}");
    // A class inside of it would go by the same name as another one that is called so.
    let inside = first("new Inside().n > 5").replacen("return p.apply(c);", "return p.apply(c) || new Inside().n > 1;", 1) + "class Inside { int n = 1; }";
    assert_eq!(refused(&[("Bear", inside.clone())]), "it was converted");
    assert_eq!(refused(&[("Bear", inside.replacen("return new Inside", "return c == null || new Inside", 1).replacen("new Predicate<Card>() { public boolean apply(Card c) { return c == null", "new Predicate<Card>() { class Inside { int n = 9; } public boolean apply(Card c) { return c == null", 1))]), "Calf: a class made in the middle of an expression, from something or with one inside of it");
    // Nor is a field of a class without a name, when that is made in another one.
    let inside = nameless("n > 5").replacen("{ public", "{ int n = 1; public", 1);
    let outside = nameless("p.apply(c)").replacen("{ return", &format!("{{ Predicate<Card> p = {inside}; return"), 1);
    let both = text_of("Bear", &card("Bear", &format!("int n = 3; {made}").replace(&nameless("true"), &outside), &calf("Calf", "return false;")));
    assert!(both.contains("my1: int = 1\n  on apply_card\n    give my1 > 5"), "{both}");
    // A case can be a value of an enum and called like a constant that the class has from XMage's.
    let which = |case: &str| {
        let own = format!("static final int few = 1; static class Mid extends AsksFirst {{ int get(Game game) {{ switch (game.getTurn()) {{ case {case}: return 1; default: return 2; }} }} }} public boolean apply(Game game, Ability source) {{ return new Mid().get(game) > 1; }}");
        refused(&[("Bear", card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", &own)))])
    };
    assert_eq!([which("few"), which("least")], ["it was converted", "Mid: least, a case that could be two things"]);
    // It is a value if an enum has all the cases that there are and nothing else here is called so, and a constant of
    // the card's own if none has them all.
    let which = |own: &str, first: &str, cases: &str| {
        let own = format!("{own} public boolean apply(Game game, Ability source) {{ {first} switch (game.getTurn()) {{ {cases} return true; default: return false; }} }}");
        card("Bear", "this.addAbility(new EntersAbility(new BearEffect()));", &effect("Bear", "", &own))
    };
    let fixed = "static final int BEAR = 1, ELF = 2, HARE = 3, LARGE = 4;";
    let hare = which(fixed, "", "case HARE:");
    let pet = "enum Pet { HARE, LYNX }";
    for (java, case) in [
        (which("", "", "case ELF: case BEAR:"), "case ELF, BEAR\n"),
        (which("", "", "case LYNX:") + pet, "case LYNX\n"),
        (hare.clone(), "case 3\n"),
        (which(fixed, "", "case BEAR: case HARE:") + pet, "case 1, 3\n"),
        (which(fixed, "", "case BEAR: case 7:"), "case 1, 7\n"),
    ] {
        let text = text_of("Bear", &java);
        assert!(text.contains(case), "{java}\n{text}");
    }
    let asks = |case: &str| format!("Predicate<Card> p = new Predicate<Card>() {{ public boolean apply(Card c) {{ switch (c.size()) {{ case {case}: return true; default: return false; }} }} }};");
    for (java, why) in [
        (which(fixed, "", "case BEAR:"), "BearEffect: BEAR"),
        (which(fixed, "", "case ELF: case BEAR:"), "BearEffect: ELF"),
        (which(fixed, "", "case LARGE:"), "BearEffect: LARGE"),
        (hare + pet, "BearEffect: HARE"),
        (which("", "final int BEAR = 1;", "case BEAR:"), "BearEffect: BEAR"),
        (which("final int BEAR = 1;", "", "case BEAR:"), "BearEffect: BEAR"),
        (which("", "", "case BEAR:").replacen("import ", "import static mage.Pets.BEAR; import ", 1), "BearEffect: BEAR"),
        (which("final int BEAR = 1;", &asks("BEAR"), "case 7:"), "Made 1: BEAR"),
        (which("", &format!("final int BEAR = 4; {}", asks("BEAR")), "case 7:"), "Made 1: BEAR"),
        (which(fixed, &format!("final int HARE = 4; {}", asks("HARE")), "case 7:"), "Made 1: HARE"),
        (which("", "", "case HARE:"), "BearEffect: HARE"),
    ] {
        assert_eq!(refused(&[("Bear", java.clone())]), format!("{why}, a case that could be two things"), "{java}");
    }
    // The one value of an enum is written as `instance`, so one that is called something else would change its name.
    let of = |value: &str| predicate(&format!("Small.{value}"), &format!("int of() {{ return 1; }} }} enum Small implements Predicate<Card> {{ {value}; public String called() {{ return name(); }} public boolean apply(Card c) {{ return false; }} int n;"));
    assert_eq!([of("instance"), of("ONE")], ["it was converted", "Small: an enum whose value is not called instance"]);
    // What one has from what it is built on comes before what is around it, here too.
    let first = |gives: &str| format!("AsksFirst a = new AsksFirst() {{ public Object first() {{ {gives} }} }}; return a.got == null;");
    let has = |gives: &str| calf("Calf", &first(gives)).replacen("{ int n;", "{ static final Object got = null; int n;", 1) + "class Inside { int n; Inside() { this.n = 1; } Inside(int n) { this.n = n; } }";
    let of = |gives: &str| refused(&[("Bear", card("Bear", &made.replace("new Calf(1)", "new Calf(new Inside(1).n)"), &has(gives)))]);
    assert_eq!(["got = 1; return null;", "return new Inside();"].map(of), ["it was converted"; 2]);
    // It can set what it has itself, also where the class around it has a constant called so.
    let sets = nameless("n > 5").replacen("{ public", "{ int m = 1; public", 1).replacen("{ return n", "{ m = 2; return m", 1);
    let holds = |gives: &str| card("Bear", &made, &calf("Calf", gives).replacen("{ int n;", "{ static final int m = 4; int n;", 1));
    let both = text_of("Bear", &holds(&format!("Predicate<Card> p = {sets}; return p.apply(c);")));
    assert!(both.contains("my1 = 2"), "{both}");
    // A local around it is not there for it.
    assert_eq!(refused(&[("Bear", holds(&format!("int k = c.size(); Predicate<Card> p = {}; return p.apply(c);", nameless("k > 5"))))]), "Made 2: a class made in the middle of an expression that uses the k around it");
    let other = "} class OtherPredicate implements Predicate<Card> { public boolean apply(Card c) { Predicate<Card> p = new Predicate<Card>() { public boolean apply(Card c) { return new BearPredicate(1, 2).apply(c); } }; return p.apply(c); }";
    let both = predicate("new BearPredicate(1)); f.add(new OtherPredicate()", &format!("{size} public boolean apply(Card c) {{ return n > 1; }} {other} int n;"));
    assert_eq!(both, "BearPredicate: more than one constructor");
    let block = "} class OtherPredicate implements Predicate<Card> { final Predicate<Card> p; { p = new BearPredicate(1, 2); } public boolean apply(Card c) { return p.apply(c); }";
    assert_eq!(predicate("new BearPredicate(1)); f.add(new OtherPredicate()", &format!("{size} public boolean apply(Card c) {{ return n > 1; }} {block} int n;")), both);
    assert_eq!(predicate("new BearPredicate(this.size() + 0)", "BearPredicate(int n) { this(n, n); } BearPredicate(int n, int m) { this.n = n; }"), "a constructor that does more than hand on what it is given");
    assert_eq!(predicate("new BearPredicate(5)", "BearPredicate(int n) { this(\"x\" + n); } BearPredicate(String s) { this.n = s.length(); }"), "which constructor of BearPredicate is meant?");
    // One of two that take as many things, if only one of them needs no one to do it.
    let twice = |more: &str| predicate("new BearPredicate()", &format!("static int twice(int n) {{ return 2 * n; }} {more} int of() {{ return twice(3); }}"));
    let more = ["int twice(String s) { return n; }", "int twice(int n, int m) { return n; }", "static int twice(String s) { return 1; }"];
    assert_eq!(more.map(twice), ["BearPredicate: which twice is meant?", "it was converted", "it was converted"]);
    // One for any number of things gives the next one something else than it was given, and is followed no further.
    let many = "BearPredicate(int... all) { this(all.length, \"x\", 1); } BearPredicate(int n, String of, int more) { this.n = n; }";
    for given in ["3, 4", "3"] {
        assert_eq!(predicate(&format!("new BearPredicate({given})"), many), "BearPredicate: a constructor for any number of things");
    }
    let many = "BearPredicate(int... all) { this(all.length, \"x\"); } BearPredicate(int n, String of) { this.n = n; }";
    assert_eq!(predicate("new BearPredicate(3, 4)", many), "BearPredicate: more than one constructor");
    assert_eq!(predicate("new BearPredicate(3, \"y\")", many), "BearPredicate: more than one constructor");
    // A function has names of its own.
    let inside = "BearPredicate(int n) { this(c -> c.size() > n, 1); } BearPredicate(Predicate<Card> p, int n) { this.n = n; }";
    assert_eq!(predicate("new BearPredicate(3)", inside), "a constructor that does more than hand on what it is given");
    // A comma between types is none between things.
    let (one, two) = ("BearPredicate(Map<String, Integer> m) { this.n = m.size(); }", "BearPredicate(int n, int m) { this.n = m; }");
    assert_eq!(text("new BearPredicate(new HashMap<String, Integer>())", &format!("{one} {two}")), text("new BearPredicate(new HashMap<String, Integer>())", one));
    // What a function is given is its own, wherever that goes.
    let size = "BearPredicate(java.util.function.Predicate<Card> p) { this.n = p == null ? 1 : 2; }";
    let text = text("new BearPredicate()", &format!("BearPredicate() {{ this(c -> c.size() > 1); }} {size}"));
    assert!(text.contains("part1((a) => a.size() > 1)"), "{text}");
    let asks = "BearPredicate: a copy that nothing it is built on asks for";
    assert_eq!(predicate("new BearPredicate(1)", "BearPredicate(int n) { this.n = n; } BearPredicate(BearPredicate p) { this.n = p.n; } public BearPredicate copy() { return new BearPredicate(this); }"), asks);
    assert_eq!(predicate("new BearPredicate(1)", "BearPredicate(int n) { this.n = n; } public BearPredicate copy() { return new BearPredicate(n); }"), asks);
    assert_eq!(with("this.addAbility(new EntersAbility(new OtherEffect()));", &(effect("Bear", "", "public boolean apply(Game game, Ability source) { return true; }") + "class OtherEffect extends BearEffect { }")), "OtherEffect: built on a class of the card's own");
    // Nor can one without a name be built on one.
    let other = "} class OtherPredicate implements Predicate<Card> { public boolean apply(Card c) { Predicate<Card> p = new BearPredicate() { public boolean apply(Card c) { return false; } }; return p.apply(c); } int n;";
    assert_eq!(predicate("new BearPredicate()); f.add(new OtherPredicate()", other), "Made 1: built on a class of the card's own");
    // One that is called like what it is built on is none of them.
    let same = with("Object f = new FilterCard();", "class FilterCard extends mage.filter.FilterCard { FilterCard() { super(\"x\"); } }");
    assert_eq!(same, "it was converted");
    // One inside of another class is not what the whole name of a card says.
    let sole = "class Sole { static class Calf { } static Object get() { return new Calf(); } }";
    assert_eq!(["Sole.Calf", "mage.cards.b.Calf"].map(|c| with(&format!("FilterCard f = new FilterCard(\"x\"); f.add(new {c}()); this.addAbility(new EntersAbility(new CardsEffect(f)));"), sole)), ["it was converted", "which Calf is meant?"]);
    // The rules cannot ask for a class of the card's own.
    let asked = effect("Bear", "", "public boolean apply(Game game, Ability source) { return true; } @Override public int compareTo(BearEffect o) { return 0; }").replacen("extends OneShotEffect", "extends OneShotEffect implements Comparable<BearEffect>", 1);
    assert_eq!(with("this.addAbility(new EntersAbility(new BearEffect()));", &asked), "BearEffect: compareTo, which the rules call with a class of the card's own");
    for brings in ["import mage.cards.b.Bear.Inside;", "import mage.cards.b.Bear.*;", "import static mage.cards.b.Bear.one;"] {
        let java = card("Bear", "", "").replace("import java.util.*;", &format!("import java.util.*; {brings}"));
        assert_eq!(refused(&[("Bear", java)]), "an import of something in the same file", "{brings}");
    }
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
fn the_definitions_that_come_with_the_engine_are_written_in_the_one_way() {
    // Whether they are what the tool writes now, only `convert --check` can tell, which needs XMage's Java.
    let all = crate::vm::ours::definitions();
    let shown = all.iter().find(|d| d.0.ends_with(".Mulldrifter")).unwrap().1;
    assert!(include_str!("../../cards/xmage/README.md").contains(&format!("```\n{shown}```")));
    assert!(all.len() >= 37, "{}", all.len());
    // WordsTest has a word changed in the filter of this one, which a method looks with.
    let nissa = all.iter().find(|d| d.0.ends_with(".NissaRevane")).unwrap().1;
    assert!(nissa.contains(".count_4(shared3, ") && nissa.ends_with("\nshared3 = filter_controlled_permanent_1(elf)\n"), "{nissa}");
    for (class, def) in all {
        let card = text::read(table(), def).unwrap_or_else(|e| panic!("{class}: {e}"));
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
    let source = include_str!("text.rs");
    let after = |how: &'static str| source.split(how).skip(1).filter_map(|s| s.split('"').next());
    let said: Vec<&str> = [".eat(\"", ".need(\"", ".word(\"", "op == \""].into_iter().flat_map(after).chain(text::OPS.iter().map(|o| o.1)).filter(|s| s.starts_with(|c: char| c.is_ascii_lowercase())).collect();
    assert!(["own_copy", "then", "with", "is", "and"].iter().all(|w| said.contains(w)) && said.len() > 30, "{said:?}");
    assert_eq!(said.into_iter().filter(|s| *s != "static" && !propose::unfit(s)).collect::<Vec<_>>(), Vec::<&str>::new());
}
