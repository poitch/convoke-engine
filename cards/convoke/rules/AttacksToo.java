package convoke.rules;

import java.util.ArrayList;
import java.util.Collection;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.List;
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
        Set<UUID> pulled = new HashSet<>();
        // Those that attack may pull others in turn.
        for (List<Permanent> group = together(player, pulled, game); !group.isEmpty(); group = together(player, pulled, game)) {
            for (Permanent creature : group) {
                pulled.add(creature.getId());
                attack(player, creature, game);
            }
        }
        // Perhaps not all of them could. One that needed those stays at home.
        for (boolean again = true; again; ) {
            again = false;
            for (UUID attackerId : new ArrayList<>(game.getCombat().getAttackers())) {
                if (pulled.contains(attackerId) && !allowed(attackerId, game.getCombat().getAttackers().size(), game)) {
                    game.getCombat().removeAttacker(attackerId, game);
                    again = true;
                }
            }
        }
    }

    /** As many as may attack together with those that do already. Some only attack alone, or in company. */
    private static List<Permanent> together(Player player, Set<UUID> pulled, Game game) {
        Collection<UUID> attackers = game.getCombat().getAttackers();
        List<Permanent> group = new ArrayList<>();
        for (Permanent creature : player.getAvailableAttackers(game)) {
            if (!attackers.contains(creature.getId()) && !pulled.contains(creature.getId())
                    && (MagnetAbility.pulls(creature, game) || FollowsAttackersAbility.pulls(creature, game))
                    && !defenders(creature, game).isEmpty()) {
                group.add(creature);
            }
        }
        while (!group.isEmpty()) {
            int number = attackers.size() + group.size();
            if (!attackers.stream().allMatch(attackerId -> allowed(attackerId, number, game))) {
                group.clear();
            } else if (!group.removeIf(creature -> !allowed(creature.getId(), number, game))) {
                break;
            }
        }
        return group;
    }

    /** Whether a creature may attack when that many do. */
    private static boolean allowed(UUID attackerId, int number, Game game) {
        Permanent attacker = game.getPermanent(attackerId);
        return attacker == null || game.getContinuousEffects().getApplicableRestrictionEffects(attacker, game).entrySet().stream()
                .allMatch(restriction -> restriction.getValue().stream()
                        .allMatch(ability -> restriction.getKey().canAttackCheckAfter(number, ability, game, false)));
    }

    /** Whom it can attack. Nobody has to pay for it. */
    private static Set<UUID> defenders(Permanent creature, Game game) {
        Set<UUID> defenders = new LinkedHashSet<>();
        for (UUID defenderId : game.getCombat().getDefenders()) {
            if (creature.canAttack(defenderId, game) && !game.getContinuousEffects().checkIfThereArePayCostToAttackBlockEffects(
                    new DeclareAttackerEvent(defenderId, creature.getId(), creature.getControllerId()), game)) {
                defenders.add(defenderId);
            }
        }
        return defenders;
    }

    private static void attack(Player player, Permanent creature, Game game) {
        Set<UUID> defenders = defenders(creature, game);
        while (!defenders.isEmpty()) {
            UUID defenderId = defenders.iterator().next();
            if (defenders.size() > 1) {
                TargetDefender target = new TargetDefender(defenders);
                target.setRequired(true);
                target.withTargetName("permanent or player for " + creature.getLogName() + " to attack");
                if (player.chooseTarget(Outcome.Damage, target, null, game) && target.getFirstTarget() != null) {
                    defenderId = target.getFirstTarget();
                }
            }
            // As many as may attack that player may be attacking them already.
            if (game.getCombat().declareAttacker(creature.getId(), defenderId, creature.getControllerId(), game)) {
                return;
            }
            defenders.remove(defenderId);
        }
    }
}
