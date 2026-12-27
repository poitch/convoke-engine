package convoke.rules;

import mage.abilities.Ability;
import mage.abilities.costs.CostAdjuster;
import mage.game.Game;
import mage.util.CardUtil;

/** A spell that says "choose X" of its modes. */
public enum ModesOfX implements CostAdjuster {
    instance;

    /** X is known now, and the modes are about to be chosen: AbilityImpl asks here. */
    public static void count(Ability ability, Game game) {
        if (ability.getCostAdjuster() == instance) {
            int x = CardUtil.getSourceCostsTag(game, ability, "X", 0);
            ability.getModes().setMinModes(x);
            ability.getModes().setMaxModes(x);
        }
    }
}
