package convoke.rules;

import java.util.Set;
import java.util.UUID;
import mage.ApprovingObject;
import mage.abilities.ActivatedAbility;
import mage.abilities.SpellAbility;
import mage.abilities.effects.AsThoughEffect;
import mage.cards.Card;
import mage.game.Game;

/**
 * Cards in other players' graveyards that somebody may cast as though they were in their own. An ability like
 * flashback asks the spell of the card as well, and that must know that it is asked for this and not on its own.
 */
public final class Lent {

    private Lent() {
    }

    public static boolean is(UUID cardId, Game game) {
        return game.getState().getValue("lent " + cardId) != null;
    }

    public static ActivatedAbility.ActivationStatus canActivate(SpellAbility spell, UUID playerId, Game game) {
        Card card = game.getCard(spell.getSourceId());
        if (card == null || card.isOwnedBy(playerId)) {
            return spell.canActivate(playerId, game);
        }
        String key = "lent " + card.getMainCard().getId();
        game.getState().setValue(key, Boolean.TRUE);
        try {
            return spell.canActivate(playerId, game);
        } finally {
            game.getState().setValue(key, null);
        }
    }

    /** An effect that allows nothing by itself, but asks others whether they do. */
    public interface PassesOn {

        /** Those that allowed it when it last applied, if not the effect itself. */
        Set<ApprovingObject> approving();
    }

    /** ContinuousEffects asks here who allows something: whatever does has to know, to count it. */
    public static boolean passedOn(AsThoughEffect effect, Set<ApprovingObject> approving) {
        if (!(effect instanceof PassesOn)) {
            return false;
        }
        Set<ApprovingObject> found = ((PassesOn) effect).approving();
        approving.addAll(found);
        return !found.isEmpty();
    }
}
