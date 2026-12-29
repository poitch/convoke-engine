package convoke.rules;

import java.util.UUID;
import mage.abilities.StaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.permanent.Permanent;

/** If a creature with a magnet counter on it attacks, all creatures with magnet counters on them attack if able. */
public class MagnetAbility extends StaticAbility {

    public MagnetAbility() {
        super(Zone.BATTLEFIELD, new InfoEffect("If a creature with a magnet counter on it attacks, all creatures with magnet counters on them attack if able"));
    }

    private MagnetAbility(final MagnetAbility ability) {
        super(ability);
    }

    @Override
    public MagnetAbility copy() {
        return new MagnetAbility(this);
    }

    public static boolean magnetic(Permanent permanent, Game game) {
        return permanent != null && permanent.isCreature(game) && permanent.getCounters(game).getCount("magnet") > 0;
    }

    static boolean pulls(Permanent creature, Game game) {
        if (!magnetic(creature, game)) {
            return false;
        }
        boolean web = false;
        for (Permanent permanent : game.getBattlefield().getAllActivePermanents()) {
            web |= permanent.getAbilities(game).containsClass(MagnetAbility.class);
        }
        boolean attacks = false;
        for (UUID attackerId : game.getCombat().getAttackers()) {
            attacks |= magnetic(game.getPermanent(attackerId), game);
        }
        return web && attacks;
    }
}
