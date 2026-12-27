package convoke.rules;

import mage.abilities.StaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.permanent.Permanent;

/** If this creature's power is negative, it assigns combat damage as though its power were positive. */
public class NegativePowerAbility extends StaticAbility {

    public NegativePowerAbility() {
        super(Zone.BATTLEFIELD, new InfoEffect("If {this}'s power is negative, he assigns combat damage as though his power were positive."));
    }

    private NegativePowerAbility(final NegativePowerAbility ability) {
        super(ability);
    }

    @Override
    public NegativePowerAbility copy() {
        return new NegativePowerAbility(this);
    }

    /** The power a creature fights with: CombatGroup asks here as it assigns combat damage. */
    public static int power(Permanent permanent, Game game) {
        Masks.lift(permanent, game);
        int power = permanent.getPower().getValue();
        return power < 0 && permanent.getAbilities(game).containsClass(NegativePowerAbility.class) ? -power : power;
    }
}
