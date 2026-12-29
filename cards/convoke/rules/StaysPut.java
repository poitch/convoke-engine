package convoke.rules;

import java.util.UUID;
import mage.abilities.effects.ReplacementEffect;
import mage.constants.Outcome;
import mage.game.Game;
import mage.game.events.GameEvent;

/** Creatures whose damage can't be dealt to something else instead this turn. */
public final class StaysPut {

    private StaysPut() {
    }

    private static String key(UUID id, Game game) {
        return "damage stays " + id + " " + game.getState().getZoneChangeCounter(id);
    }

    public static void add(UUID permanentId, Game game) {
        game.getState().setValue(key(permanentId, game), game.getTurnNum());
    }

    /** Whether an effect doesn't apply for that reason. Those that move damage are marked as such. */
    public static boolean from(ReplacementEffect effect, GameEvent event, Game game) {
        if (event.getType() != GameEvent.EventType.DAMAGE_PERMANENT || effect.getOutcome() != Outcome.RedirectDamage) {
            return false;
        }
        Object turn = game.getState().getValue(key(event.getTargetId(), game));
        return turn != null && (Integer) turn == game.getTurnNum();
    }
}
