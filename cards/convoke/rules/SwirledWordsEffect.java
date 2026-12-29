package convoke.rules;

import java.util.HashMap;
import java.util.Map;
import java.util.UUID;
import mage.ObjectColor;
import mage.abilities.Ability;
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
        Words words = Words.everyColor(color);
        for (Permanent permanent : game.getBattlefield().getAllActivePermanents()) {
            // It may have come back with another color.
            UUID key = CardUtil.getExileZoneId(permanent.getId() + " " + permanent.getZoneChangeCounter(game) + " " + color.getDescription(), game);
            words.change(permanent, changed.computeIfAbsent(key, x -> new HashMap<>()), source, game);
        }
        // What this has done to a spell stays, even if this goes before it resolves.
        for (StackObject object : game.getStack()) {
            if (object instanceof Spell) {
                change((Spell) object, words, game);
            }
        }
        return true;
    }

    private static void change(Spell spell, Words words, Game game) {
        String key = "swirled words " + spell.getId();
        if (game.getState().getValue(key) == null) {
            game.getState().setValue(key, Boolean.TRUE);
            words.change(spell, game);
        }
    }

    /** A spell is about to be cast. Its targets are chosen by the words it has now. */
    public static void see(Spell spell, Game game) {
        for (Permanent permanent : game.getBattlefield().getAllActivePermanents(CardType.ENCHANTMENT)) {
            if (permanent.getAbilities(game).stream().anyMatch(ability -> ability.getEffects().stream().anyMatch(SwirledWordsEffect.class::isInstance))) {
                ObjectColor color = (ObjectColor) game.getState().getValue(permanent.getId() + "_color");
                if (color != null) {
                    change(spell, Words.everyColor(color), game);
                }
            }
        }
    }
}
