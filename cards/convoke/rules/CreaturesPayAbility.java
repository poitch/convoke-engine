package convoke.rules;

import java.util.Set;
import java.util.UUID;
import mage.MageIdentifier;
import mage.abilities.Ability;
import mage.abilities.common.ActivateAsSorceryActivatedAbility;
import mage.abilities.costs.Cost;
import mage.abilities.costs.CostAdjuster;
import mage.abilities.effects.Effect;
import mage.constants.Outcome;
import mage.filter.common.FilterControlledCreaturePermanent;
import mage.filter.common.FilterControlledPermanent;
import mage.filter.predicate.mageobject.AnotherPredicate;
import mage.filter.predicate.permanent.TappedPredicate;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.target.TargetPermanent;
import mage.target.common.TargetControlledPermanent;
import mage.util.CardUtil;

/** For each mana in this ability's activation cost, you may tap an untapped creature you control rather than pay it. */
public class CreaturesPayAbility extends ActivateAsSorceryActivatedAbility {

    private boolean paying = false;

    public CreaturesPayAbility(Effect effect, Cost cost) {
        super(effect, cost);
        setCostAdjuster(CreaturesPayAdjuster.instance);
    }

    private CreaturesPayAbility(final CreaturesPayAbility ability) {
        super(ability);
    }

    @Override
    public CreaturesPayAbility copy() {
        return new CreaturesPayAbility(this);
    }

    @Override
    public boolean activate(Game game, Set<MageIdentifier> allowedIdentifiers, boolean noMana) {
        paying = true;
        try {
            return super.activate(game, allowedIdentifiers, noMana);
        } finally {
            paying = false;
        }
    }

    boolean isPaying() {
        return paying;
    }

    @Override
    public String getRule() {
        return super.getRule().replace("Activate only", "For each mana in this ability's activation cost, "
                + "you may tap an untapped creature you control rather than pay that mana. Activate only");
    }
}

enum CreaturesPayAdjuster implements CostAdjuster {
    instance;

    private static final FilterControlledPermanent filter = new FilterControlledCreaturePermanent("untapped creatures you control to tap instead of paying mana");

    static {
        filter.add(TappedPredicate.UNTAPPED);
        filter.add(AnotherPredicate.instance);
    }

    @Override
    public void reduceCost(Ability ability, Game game) {
        Player player = game.getPlayer(ability.getControllerId());
        int most = Math.min(
                ability.getManaCostsToPay().manaValue(),
                game.getBattlefield().count(filter, ability.getControllerId(), ability, game)
        );
        if (player == null || most < 1) {
            return;
        }
        if (!((CreaturesPayAbility) ability).isPaying()) {
            // Nobody pays yet: this is only whether they could.
            CardUtil.reduceCost(ability, most);
            return;
        }
        TargetPermanent target = new TargetControlledPermanent(0, most, filter, true);
        player.choose(Outcome.Tap, target, ability, game);
        int tapped = 0;
        for (UUID creatureId : target.getTargets()) {
            Permanent creature = game.getPermanent(creatureId);
            if (creature != null && creature.tap(ability, game)) {
                tapped++;
            }
        }
        CardUtil.reduceCost(ability, tapped);
    }
}
