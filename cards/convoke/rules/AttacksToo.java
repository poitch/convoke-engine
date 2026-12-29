package convoke.rules;

import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.Set;
import java.util.UUID;
import mage.constants.Outcome;
import mage.game.Game;
import mage.game.events.DeclareAttackerEvent;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.target.common.TargetDefender;

/** Creatures that attack because another one does. */
public final class AttacksToo {

    private AttacksToo() {
    }

    /** After attackers were chosen, and before any of them attacks: Combat asks here. */
    public static void pull(Player player, Game game) {
        Set<UUID> asked = new HashSet<>();
        for (boolean again = true; again; ) {
            again = false;
            for (Permanent creature : player.getAvailableAttackers(game)) {
                if (!game.getCombat().getAttackers().contains(creature.getId())
                        && (MagnetAbility.pulls(creature, game) || FollowsAttackersAbility.pulls(creature, game))
                        && asked.add(creature.getId())) {
                    // It may pull others in turn.
                    again |= attack(player, creature, game);
                }
            }
        }
    }

    private static boolean attack(Player player, Permanent creature, Game game) {
        // Nobody has to pay for it.
        Set<UUID> defenders = new LinkedHashSet<>();
        for (UUID defenderId : game.getCombat().getDefenders()) {
            if (creature.canAttack(defenderId, game) && !game.getContinuousEffects().checkIfThereArePayCostToAttackBlockEffects(
                    new DeclareAttackerEvent(defenderId, creature.getId(), creature.getControllerId()), game)) {
                defenders.add(defenderId);
            }
        }
        if (defenders.isEmpty()) {
            return false;
        }
        UUID defenderId = defenders.iterator().next();
        if (defenders.size() > 1) {
            TargetDefender target = new TargetDefender(defenders);
            target.setRequired(true);
            target.withTargetName("permanent or player for " + creature.getLogName() + " to attack");
            if (player.chooseTarget(Outcome.Damage, target, null, game) && target.getFirstTarget() != null) {
                defenderId = target.getFirstTarget();
            }
        }
        player.declareAttacker(creature.getId(), defenderId, game, false);
        return true;
    }
}
