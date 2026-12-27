package convoke.rules;

import mage.abilities.StaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.permanent.Permanent;

/** If a creature you control attacks, this creature also attacks if able. */
public class FollowsAttackersAbility extends StaticAbility {

    public FollowsAttackersAbility() {
        super(Zone.BATTLEFIELD, new InfoEffect("If a creature you control attacks, {this} also attacks if able"));
    }

    private FollowsAttackersAbility(final FollowsAttackersAbility ability) {
        super(ability);
    }

    @Override
    public FollowsAttackersAbility copy() {
        return new FollowsAttackersAbility(this);
    }

    static boolean pulls(Permanent creature, Game game) {
        return !game.getCombat().getAttackers().isEmpty()
                && creature.getAbilities(game).containsClass(FollowsAttackersAbility.class);
    }
}
