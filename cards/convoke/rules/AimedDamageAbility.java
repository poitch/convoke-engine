package convoke.rules;

import java.util.List;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.StaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.constants.Outcome;
import mage.constants.Zone;
import mage.filter.FilterPermanent;
import mage.filter.common.FilterCreaturePermanent;
import mage.filter.predicate.permanent.ControllerIdPredicate;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.target.TargetPermanent;

/** If this creature is unblocked, you may have it assign its combat damage to a creature defending player controls. */
public class AimedDamageAbility extends StaticAbility {

    public AimedDamageAbility() {
        super(Zone.BATTLEFIELD, new InfoEffect("If {this} is unblocked, you may have it assign its combat damage "
                + "to a creature defending player controls"));
    }

    private AimedDamageAbility(final AimedDamageAbility ability) {
        super(ability);
    }

    @Override
    public AimedDamageAbility copy() {
        return new AimedDamageAbility(this);
    }

    private static String key(UUID attackerId) {
        return "aimed" + attackerId;
    }

    /** Whether the damage goes to a creature instead: CombatGroup asks here for an attacker that is unblocked. */
    public static boolean aim(Permanent attacker, int damage, UUID defenderId, Game game) {
        Player player = game.getPlayer(attacker.getControllerId());
        Player defender = game.getPlayer(defenderId);
        Ability source = null;
        for (Ability ability : attacker.getAbilities(game)) {
            if (ability instanceof AimedDamageAbility) {
                source = ability;
            }
        }
        if (source == null || player == null || defender == null || damage < 1) {
            return false;
        }
        FilterPermanent filter = new FilterCreaturePermanent("creature " + defender.getName() + " controls");
        filter.add(new ControllerIdPredicate(defenderId));
        if (!game.getBattlefield().contains(filter, player.getId(), source, game, 1) || !player.chooseUse(
                Outcome.Damage, "Have " + attacker.getLogName() + " deal its combat damage to a creature that " + defender.getName() + " controls?", source, game
        )) {
            return false;
        }
        TargetPermanent target = new TargetPermanent(1, 1, filter, true);
        player.choose(Outcome.Damage, target, source, game);
        Permanent creature = game.getPermanent(target.getFirstTarget());
        if (creature == null) {
            return false;
        }
        creature.markDamage(damage, attacker.getId(), null, game, true, true);
        game.getState().setValue(key(attacker.getId()), creature.getId());
        return true;
    }

    /** The damage is dealt when all of it is. */
    public static void deal(List<UUID> attackers, Game game) {
        for (UUID attackerId : attackers) {
            Object creatureId = game.getState().getValue(key(attackerId));
            if (creatureId != null) {
                game.getState().setValue(key(attackerId), null);
                Permanent creature = game.getPermanent((UUID) creatureId);
                if (creature != null) {
                    creature.applyDamage(game);
                }
            }
        }
    }
}
