package convoke.rules;

import mage.abilities.Ability;
import mage.abilities.effects.Effect;
import mage.abilities.effects.common.RollPlanarDieEffect;
import mage.game.Game;
import mage.game.command.Plane;
import mage.players.Player;

/** Chaos ensues without anybody rolling the planar die. */
public final class Chaos {

    private static final String ENSUES = "chaos ensues";

    private Chaos() {
    }

    /** RollPlanarDieEffect asks here before it has the die rolled. */
    public static boolean ensues(Effect effect) {
        return effect.getValue(ENSUES) != null;
    }

    public static void ensue(Player player, Game game) {
        Plane plane = game.getState().getCurrentPlane();
        if (plane == null) {
            return;
        }
        for (Ability ability : plane.getAbilities()) {
            Ability chaos = ability.copy();
            chaos.setControllerId(player.getId());
            for (Effect effect : chaos.getEffects()) {
                if (effect instanceof RollPlanarDieEffect) {
                    effect.setValue(ENSUES, true);
                    effect.apply(game, chaos);
                }
            }
        }
    }
}
