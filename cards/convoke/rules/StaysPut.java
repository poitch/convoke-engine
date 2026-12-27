package convoke.rules;

import java.util.UUID;
import mage.game.Game;

/** Creatures whose damage can't be dealt to something else instead this turn. RedirectionEffect asks here. */
public final class StaysPut {

    private StaysPut() {
    }

    private static String key(UUID id, Game game) {
        return "damage stays " + id + " " + game.getState().getZoneChangeCounter(id);
    }

    public static void add(UUID permanentId, Game game) {
        game.getState().setValue(key(permanentId, game), game.getTurnNum());
    }

    public static boolean is(UUID targetId, Game game) {
        Object turn = game.getState().getValue(key(targetId, game));
        return turn != null && (Integer) turn == game.getTurnNum();
    }
}
