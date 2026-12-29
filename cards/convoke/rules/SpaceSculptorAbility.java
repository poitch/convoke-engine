package convoke.rules;

import mage.abilities.StaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.constants.Zone;

/** Space sculptor: while this is on the battlefield, every creature is in one of three sectors. */
public class SpaceSculptorAbility extends StaticAbility {

    public SpaceSculptorAbility() {
        super(Zone.BATTLEFIELD, new InfoEffect("Space sculptor <i>({this} divides the battlefield into alpha, beta, and gamma sectors. "
                + "If a creature isn't assigned to a sector, its controller assigns it to one. Opponents assign first.)</i>"));
    }

    private SpaceSculptorAbility(final SpaceSculptorAbility ability) {
        super(ability);
    }

    @Override
    public SpaceSculptorAbility copy() {
        return new SpaceSculptorAbility(this);
    }
}
