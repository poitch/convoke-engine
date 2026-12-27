package convoke.rules;

import java.util.UUID;
import mage.abilities.ActivatedAbility;
import mage.abilities.SpellAbility;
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
}
