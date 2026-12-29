package convoke.rules;

import java.util.HashMap;
import java.util.Map;
import java.util.UUID;
import mage.ObjectColor;
import mage.abilities.Ability;
import mage.abilities.SpellAbility;
import mage.abilities.effects.ContinuousEffectImpl;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Layer;
import mage.constants.Outcome;
import mage.constants.SubLayer;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.game.stack.Spell;
import mage.game.stack.StackObject;
import mage.util.CardUtil;

/** All instances of color words in the text of spells and permanents are changed to the chosen color word. */
public class SwirledWordsEffect extends ContinuousEffectImpl {

    /** Where a game keeps which color was put into a spell. */
    private static final String KEY = "swirled words ";
    /** Set once there was one of these in a game. */
    private static final String ANY = "swirled words";

    /** For each permanent what became of its abilities. As in ChangedWordsEffect, copies have the same. */
    private final Map<UUID, Map<UUID, Ability>> changed;

    public SwirledWordsEffect() {
        super(Duration.WhileOnBattlefield, Layer.TextChangingEffects_3, SubLayer.NA, Outcome.Neutral);
        this.changed = new HashMap<>();
        staticText = "All instances of color words in the text of spells and permanents are changed to the chosen color word";
    }

    private SwirledWordsEffect(final SwirledWordsEffect effect) {
        super(effect);
        this.changed = effect.changed;
    }

    @Override
    public SwirledWordsEffect copy() {
        return new SwirledWordsEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        ObjectColor color = (ObjectColor) game.getState().getValue(source.getSourceId() + "_color");
        if (color == null) {
            return false;
        }
        if (game.getState().getValue(ANY) == null) {
            game.getState().setValue(ANY, Boolean.TRUE);
        }
        Words words = Words.everyColor(color);
        for (Permanent permanent : game.getBattlefield().getAllActivePermanents()) {
            // It may have come back with another color.
            UUID key = CardUtil.getExileZoneId(permanent.getId() + " " + permanent.getZoneChangeCounter(game) + " " + color.getDescription(), game);
            words.change(permanent, changed.computeIfAbsent(key, x -> new HashMap<>()), source, game);
        }
        // What this has done to a spell stays, even if this goes before it resolves.
        ObjectColor newest = now(game);
        for (StackObject object : game.getStack()) {
            if (object instanceof Spell) {
                change((Spell) object, newest, game);
            }
        }
        return true;
    }

    private static void change(Spell spell, ObjectColor color, Game game) {
        if (color != null && !color.getDescription().equals(game.getState().getValue(KEY + spell.getId()))) {
            game.getState().setValue(KEY + spell.getId(), color.getDescription());
            Words.everyColor(color).change(spell, game);
        }
    }

    /** A spell is being cast, and all that is spliced onto it is there. Its targets are chosen by the words it has now. */
    public static void see(Spell spell, Game game) {
        if (spell == null) {
            return;
        }
        Words.forget(spell, game);
        if (game.getState().getValue(KEY + spell.getId()) != null) {
            game.getState().setValue(KEY + spell.getId(), null);
        }
        change(spell, now(game), game);
    }

    /** What a card would be as a spell: this decides whether it has a target, and so whether it can be cast. */
    public static SpellAbility cast(SpellAbility ability, Game game) {
        ObjectColor color = now(game);
        return color == null ? ability : (SpellAbility) Words.everyColor(color).in(ability);
    }

    /** The color of the newest of these, which is the one that counts for a spell, or null if there is none. */
    private static ObjectColor now(Game game) {
        if (game.getState().getValue(ANY) == null) {
            return null;
        }
        ObjectColor color = null;
        for (Permanent permanent : game.getBattlefield().getAllActivePermanents(CardType.ENCHANTMENT, game)) {
            if (permanent.getAbilities(game).stream().anyMatch(ability -> ability.getEffects().stream().anyMatch(SwirledWordsEffect.class::isInstance))) {
                ObjectColor chosen = (ObjectColor) game.getState().getValue(permanent.getId() + "_color");
                color = chosen == null ? color : chosen;
            }
        }
        return color;
    }
}
