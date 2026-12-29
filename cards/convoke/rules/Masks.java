package convoke.rules;

import java.util.UUID;
import mage.game.Game;
import mage.game.permanent.Permanent;

/** Creatures that lie face down because of Illusionary Mask. They show themselves as soon as they do anything. */
public final class Masks {

    private Masks() {
    }

    private static String key(UUID id, int zcc) {
        return "masked " + id + " " + zcc;
    }

    static void put(UUID cardId, int zcc, Game game) {
        game.getState().setValue(key(cardId, zcc), Boolean.TRUE);
    }

    public static boolean masked(Permanent permanent, Game game) {
        return permanent != null && permanent.isFaceDown(game)
                && game.getState().getValue(key(permanent.getId(), permanent.getZoneChangeCounter(game))) != null;
    }

    /** Turns it face up, if it is one of those. */
    public static void lift(Permanent permanent, Game game) {
        if (masked(permanent, game)) {
            permanent.turnFaceUp(null, game, permanent.getControllerId());
            game.applyEffects();
        }
    }
}
