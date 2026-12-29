package convoke.rules;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import mage.MageObject;
import mage.ObjectColor;
import mage.abilities.Ability;
import mage.abilities.AbilityImpl;
import mage.abilities.MageSingleton;
import mage.abilities.Mode;
import mage.abilities.SpellAbility;
import mage.abilities.effects.Effect;
import mage.abilities.effects.EffectImpl;
import mage.abilities.mana.BlackManaAbility;
import mage.abilities.mana.BlueManaAbility;
import mage.abilities.mana.GreenManaAbility;
import mage.abilities.mana.RedManaAbility;
import mage.abilities.mana.WhiteManaAbility;
import mage.choices.Choice;
import mage.choices.ChoiceCreatureType;
import mage.choices.ChoiceImpl;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.game.permanent.token.EmptyToken;
import mage.game.permanent.token.Token;
import mage.game.stack.Spell;
import mage.players.Player;
import mage.target.TargetImpl;
import mage.target.Targets;
import mage.target.targetadjustment.ConditionalTargetAdjuster;
import mage.target.targetadjustment.GenericTargetAdjuster;
import mage.target.targetadjustment.TargetAdjuster;
import mage.util.CardUtil;
import mage.util.Copyable;

/**
 * Some words in the text of a spell or permanent that become others: a color word another color word, a basic land
 * type another, or a creature type another. What a text says is found in what the abilities are made of, so a filter
 * for black creatures becomes one for green creatures. What a card does in code of its own, without saying it in a
 * filter, a token or the like, stays as it was: that a color is asked for by name, or what a continuous effect of its
 * own looks for.
 */
public final class Words implements Copyable<Words> {

    private static final List<String> COLORS = Arrays.asList("White", "Blue", "Black", "Red", "Green");
    private static final List<SubType> LANDS = Arrays.asList(SubType.PLAINS, SubType.ISLAND, SubType.SWAMP, SubType.MOUNTAIN, SubType.FOREST);
    private static final int ANY = 5;
    private static final int NONE = -1;
    /** Where a game keeps what was changed: this and the id of a spell or an ability. */
    private static final String KEY = "changed words ";
    /** This and the id of a spell's ability: the ability with the words it had. */
    private static final String BEFORE = "words before ";

    private final int from;
    private final int to;
    private final SubType fromType;
    private final SubType toType;
    private final List<String> words;

    private Words(int from, int to, SubType fromType, SubType toType) {
        this.from = from;
        this.to = to;
        this.fromType = fromType;
        this.toType = toType;
        this.words = new ArrayList<>();
        for (int color = 0; color < ANY; color++) {
            if (to != NONE && color != to && (from == ANY || from == color)) {
                words.addAll(Arrays.asList(COLORS.get(color), COLORS.get(color), COLORS.get(to), COLORS.get(to)));
            }
        }
        if (fromType != null) {
            words.addAll(Arrays.asList(fromType.getDescription(), plural(fromType), toType.getDescription(), plural(toType)));
        }
    }

    /** It never changes. */
    @Override
    public Words copy() {
        return this;
    }

    private static String plural(SubType type) {
        switch (type) {
            case PLAINS:
            case MERFOLK:
            case KITHKIN:
            case KOR:
            case ELDRAZI:
            case PHYREXIAN:
                return type == SubType.PHYREXIAN ? "Phyrexians" : type.getDescription();
            case ELF:
                return "Elves";
            case DWARF:
                return "Dwarves";
            case WOLF:
                return "Wolves";
            case WEREWOLF:
                return "Werewolves";
            case MOUSE:
                return "Mice";
            case OX:
                return "Oxen";
            case FOX:
                return "Foxes";
            case SPHINX:
                return "Sphinxes";
            case LEECH:
                return type.getDescription() + "es";
            default:
                return type.getPluralName();
        }
    }

    /** Every color word becomes this one. */
    public static Words everyColor(ObjectColor to) {
        return new Words(ANY, COLORS.indexOf(to.getDescription().substring(0, 1).toUpperCase(Locale.ENGLISH) + to.getDescription().substring(1)), null, null);
    }

    /** The player chooses among color words, basic land types or both, or among creature types. */
    public static Words choose(Player player, boolean colors, boolean lands, boolean creatures, Outcome outcome, Ability source, Game game) {
        if (creatures) {
            Choice choice = new ChoiceCreatureType(game, source, true, "Choose the creature type to replace");
            if (!player.choose(outcome, choice, game) || choice.getChoiceKey() == null) {
                return null;
            }
            SubType from = SubType.byDescription(choice.getChoiceKey());
            Set<SubType> others = new LinkedHashSet<>(SubType.getCreatureTypes());
            others.remove(from);
            others.remove(SubType.WALL);
            choice = new ChoiceCreatureType(game, source, true, "Replace " + from.getDescription() + " with", others);
            if (!player.choose(outcome, choice, game) || choice.getChoiceKey() == null) {
                return null;
            }
            return told(player, from.getDescription(), choice.getChoiceKey(), new Words(NONE, NONE, from, SubType.byDescription(choice.getChoiceKey())), source, game);
        }
        List<String> all = new ArrayList<>();
        if (colors) {
            all.addAll(COLORS);
        }
        if (lands) {
            LANDS.forEach(land -> all.add(land.getDescription()));
        }
        String from = choose(player, "Choose the word to replace", all, outcome, game);
        if (from == null) {
            return null;
        }
        boolean color = COLORS.contains(from);
        all.removeIf(word -> COLORS.contains(word) != color || word.equals(from));
        String to = choose(player, "Replace " + from + " with", all, outcome, game);
        if (to == null) {
            return null;
        }
        Words words = color ? new Words(COLORS.indexOf(from), COLORS.indexOf(to), null, null)
                : new Words(NONE, NONE, SubType.byDescription(from), SubType.byDescription(to));
        return told(player, from, to, words, source, game);
    }

    private static String choose(Player player, String message, List<String> words, Outcome outcome, Game game) {
        Choice choice = new ChoiceImpl(true);
        choice.setMessage(message);
        choice.setChoices(new LinkedHashSet<>(words));
        return player.choose(outcome, choice, game) ? choice.getChoice() : null;
    }

    private static Words told(Player player, String from, String to, Words words, Ability source, Game game) {
        game.informPlayers(player.getLogName() + " replaces " + from + " with " + to + CardUtil.getSourceLogName(game, source));
        return words;
    }

    /** The machine does this: see words.rs. */
    private static Object swap(Object what, boolean itself, int from, int to, SubType fromType, SubType toType, List<String> words) {
        throw new UnsupportedOperationException();
    }

    private static List<Object> shared(Effect effect, int from, int to, SubType fromType, SubType toType, List<String> words) {
        throw new UnsupportedOperationException();
    }

    private static void restore(List<Object> before) {
        throw new UnsupportedOperationException();
    }

    /** What has been changed in the text an ability comes from, or null. */
    private static List<Words> of(Ability ability, Game game) {
        Object changes = game.getState().getValue(KEY + ability.getId());
        // On the stack an ability has an id of its own. A spell has not, but its copy does, and is not changed with it.
        return (List<Words>) (changes == null && !(ability instanceof SpellAbility) ? game.getState().getValue(KEY + ability.getOriginalId()) : changes);
    }

    private void note(UUID id, List<Words> before, Game game) {
        List<Words> changes = before == null ? new ArrayList<>() : new ArrayList<>(before);
        changes.add(this);
        game.getState().setValue(KEY + id, changes);
    }

    /** An effect does what the changed text says also where its code looks into a filter that all such cards share. */
    public static boolean apply(Effect effect, Ability source, Game game) {
        List<Words> changes = of(source, game);
        if (changes == null) {
            return effect.apply(game, source);
        }
        List<List<Object>> before = new ArrayList<>();
        for (Words words : changes) {
            before.add(0, shared(effect, words.from, words.to, words.fromType, words.toType, words.words));
        }
        try {
            return effect.apply(game, source);
        } finally {
            before.forEach(Words::restore);
        }
    }

    /** A token is what the changed text says, unless it is a copy of something. */
    public static void change(Token token, Ability source, Game game) {
        List<Words> changes = source == null || token instanceof EmptyToken ? null : of(source, game);
        if (changes != null) {
            changes.forEach(words -> swap(token, true, words.from, words.to, words.fromType, words.toType, words.words));
        }
    }

    /** The same with the words changed, or the very same thing if none of them is in it. */
    Object in(Object what) {
        return swap(what, false, from, to, fromType, toType, words);
    }

    /** Before the words of a spell are changed for the first time: its copies will have the text it has now. */
    private static void keep(Spell spell, Game game) {
        for (SpellAbility ability : spell.getSpellAbilities()) {
            if (game.getState().getValue(BEFORE + ability.getId()) == null) {
                game.getState().setValue(BEFORE + ability.getId(), ability.copy());
            }
        }
    }

    /**
     * A spell is copied: what it is without the changes. What was decided as it was cast is as it is now: X, a kicker,
     * the modes and the targets. That may have come after the first change.
     */
    public static SpellAbility unchanged(SpellAbility ability, Game game) {
        SpellAbility before = (SpellAbility) game.getState().getValue(BEFORE + ability.getId());
        if (before == null) {
            return ability;
        }
        SpellAbility copy = ability.copy();
        // A card's own can ask the player for something, and asks once. It makes targets with the words that it has in its code.
        TargetAdjuster adjuster = before.getTargetAdjuster();
        boolean shared = adjuster instanceof GenericTargetAdjuster || adjuster instanceof ConditionalTargetAdjuster;
        ((AbilityImpl) copy).targetAdjuster = adjuster;
        for (UUID modeId : copy.getModes().getSelectedModes()) {
            Mode mode = copy.getModes().get(modeId);
            Mode was = was(mode, before);
            // Only those that it still has: epic takes itself away.
            mode.getEffects().replaceAll(now -> was.getEffects().stream().filter(effect -> effect.getId().equals(now.getId())).findFirst()
                    .map(effect -> was(effect, now)).orElse(now));
            if (adjuster != null && !shared) {
                continue;
            }
            Targets now = mode.getTargets().copy();
            mode.getTargets().clear();
            mode.getTargets().addAll(was.getTargets().copy());
            if (shared) {
                copy.getModes().setActiveMode(modeId);
                adjuster.adjustTargets(copy, game);
            }
            if (mode.getTargets().size() != now.size()) {
                // There can be one for each opponent, and somebody may have left the game.
                mode.getTargets().clear();
                mode.getTargets().addAll(now);
                continue;
            }
            for (int i = 0; i < now.size(); i++) {
                // One that has left since it was chosen is still that object, and no longer there.
                ((TargetImpl) mode.getTargets().get(i)).chosenAs((TargetImpl) now.get(i));
            }
        }
        return copy;
    }

    /** An effect as it was, but with what was noted on it since, such as what a cost was paid with. */
    private static Effect was(Effect before, Effect now) {
        Effect effect = before.copy();
        ((EffectImpl) effect).values = ((EffectImpl) now).values;
        return effect;
    }

    /** A mode as it was. One that is chosen a second time has another id then, but the same effects. */
    private static Mode was(Mode mode, SpellAbility before) {
        for (Mode each : before.getModes().values()) {
            if (each.getId().equals(mode.getId())
                    || each.getEffects().stream().anyMatch(effect -> mode.getEffects().stream().anyMatch(now -> now.getId().equals(effect.getId())))) {
                return each;
            }
        }
        return mode;
    }

    /**
     * A spell comes onto the stack. One that is cast goes by the id that its card had as a spell the last time, and has
     * none of what was changed then.
     */
    static void forget(Spell spell, Game game) {
        for (UUID id : ids(spell)) {
            drop(KEY + id, game);
            drop(BEFORE + id, game);
        }
    }

    private static void drop(String key, Game game) {
        if (game.getState().getValue(key) != null) {
            game.getState().setValue(key, null);
        }
    }

    /** Changes the text of a spell for good. */
    public void change(Spell spell, Game game) {
        keep(spell, game);
        for (SpellAbility ability : spell.getSpellAbilities()) {
            swap(ability, true, from, to, fromType, toType, words);
        }
        for (UUID id : ids(spell)) {
            note(id, (List<Words>) game.getState().getValue(KEY + id), game);
        }
    }

    /** That of the spell, and those of its parts: the halves of a fused one, and what was spliced onto it. */
    private static Set<UUID> ids(Spell spell) {
        Set<UUID> ids = new LinkedHashSet<>();
        ids.add(spell.getId());
        spell.getSpellAbilities().forEach(ability -> ids.add(ability.getId()));
        return ids;
    }

    /** What stands on a spell. */
    public static List<String> text(Spell spell, List<String> rules, Game game) {
        Object changes = game == null ? null : game.getState().getValue(KEY + spell.getId());
        if (changes == null) {
            return rules;
        }
        List<String> changed = new ArrayList<>();
        for (String rule : rules) {
            Object now = rule;
            for (Words words : (List<Words>) changes) {
                now = words.in(now);
            }
            changed.add((String) now);
        }
        return changed;
    }

    /** What is in the type line. */
    void changeTypes(MageObject object, Game game) {
        if (fromType != null && object.getSubtype(game).contains(fromType)) {
            object.removeSubType(game, fromType);
            object.addSubType(game, toType);
        }
    }

    /**
     * Changes the text of a permanent for now, as effects do that apply in the third layer.
     *
     * @param changed what became of each of its abilities the last time, or null for those that stay as they are
     */
    void change(Permanent permanent, Map<UUID, Ability> changed, Ability source, Game game) {
        boolean land = LANDS.contains(fromType) && permanent.getSubtype(game).contains(fromType);
        changeTypes(permanent, game);
        List<Ability> before = new ArrayList<>(permanent.getAbilities());
        boolean any = false;
        for (Ability ability : before) {
            if (!changed.containsKey(ability.getId())) {
                changed.put(ability.getId(), changed(ability, land));
            }
            any |= changed.get(ability.getId()) != null;
        }
        if (!any) {
            return;
        }
        permanent.removeAllAbilities(source.getSourceId(), game);
        permanent.setSpellAbility(null);
        for (Ability ability : before) {
            Ability after = changed.get(ability.getId());
            if (after != null) {
                if (of(after, game) == null) {
                    note(after.getOriginalId(), of(ability, game), game);
                }
                after = after.copy();
                after.setControllerId(permanent.getControllerId());
                after.setSourceId(permanent.getId());
                game.getState().addAbility(after, source.getSourceId(), permanent);
            }
            permanent.getAbilities().add(after == null ? ability : after);
        }
    }

    private Ability changed(Ability ability, boolean land) {
        if (ability instanceof MageSingleton) {
            // Fear is a word of its own. What it means is not in the text.
            return null;
        }
        if (land && ability.getClass() == mana(fromType).getClass()) {
            return mana(toType);
        }
        Object after = in(ability);
        if (after == ability) {
            return null;
        }
        Ability copy = ((Ability) after).copy();
        copy.newOriginalId();
        return copy;
    }

    private static Ability mana(SubType land) {
        switch (land) {
            case PLAINS:
                return new WhiteManaAbility();
            case ISLAND:
                return new BlueManaAbility();
            case SWAMP:
                return new BlackManaAbility();
            case MOUNTAIN:
                return new RedManaAbility();
            default:
                return new GreenManaAbility();
        }
    }
}
