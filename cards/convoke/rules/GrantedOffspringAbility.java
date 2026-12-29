package convoke.rules;

import mage.abilities.Ability;
import mage.abilities.DelayedTriggeredAbility;
import mage.abilities.SpellAbility;
import mage.abilities.StaticAbility;
import mage.abilities.costs.Cost;
import mage.abilities.costs.OptionalAdditionalCost;
import mage.abilities.costs.OptionalAdditionalCostImpl;
import mage.abilities.costs.OptionalAdditionalSourceCosts;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.CreateTokenCopyTargetEffect;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.target.targetpointer.FixedTarget;

/**
 * Offspring that a spell gains as it is cast. The creature it becomes does not have it any more, so here what makes
 * the token is a delayed trigger, and not an ability of the creature.
 */
public class GrantedOffspringAbility extends StaticAbility implements OptionalAdditionalSourceCosts {

    private final OptionalAdditionalCost additionalCost;

    public GrantedOffspringAbility(Cost cost) {
        super(Zone.STACK, null);
        this.additionalCost = new OptionalAdditionalCostImpl("Offspring " + cost.getText(), "You may pay an additional " + cost.getText()
                + " as you cast this spell. If you do, when this creature enters, create a 1/1 token copy of it.", cost);
        this.additionalCost.setRepeatable(false);
        this.setRuleAtTheTop(true);
    }

    private GrantedOffspringAbility(final GrantedOffspringAbility ability) {
        super(ability);
        this.additionalCost = ability.additionalCost.copy();
    }

    @Override
    public GrantedOffspringAbility copy() {
        return new GrantedOffspringAbility(this);
    }

    @Override
    public void addOptionalAdditionalCosts(Ability ability, Game game) {
        Player player = game.getPlayer(ability.getControllerId());
        if (!(ability instanceof SpellAbility) || player == null) {
            return;
        }
        additionalCost.reset();
        if (additionalCost.canPay(ability, this, ability.getControllerId(), game)
                && player.chooseUse(Outcome.PutCreatureInPlay, "Pay " + additionalCost.getText(true) + " for offspring?", ability, game)) {
            additionalCost.activate();
            ability.addCost(additionalCost.copy());
            game.addDelayedTriggeredAbility(new OffspringTriggeredAbility(), ability);
        }
    }

    @Override
    public String getCastMessageSuffix() {
        return additionalCost.getCastSuffixMessage(0);
    }

    @Override
    public String getRule() {
        return additionalCost.getName() + ' ' + additionalCost.getReminderText();
    }

    private static class OffspringTriggeredAbility extends DelayedTriggeredAbility {

        private OffspringTriggeredAbility() {
            super(new OffspringTokenEffect(), Duration.Custom, true);
            setTriggerPhrase("When this creature enters, ");
        }

        private OffspringTriggeredAbility(final OffspringTriggeredAbility ability) {
            super(ability);
        }

        @Override
        public OffspringTriggeredAbility copy() {
            return new OffspringTriggeredAbility(this);
        }

        @Override
        public boolean checkEventType(GameEvent event, Game game) {
            return event.getType() == GameEvent.EventType.ENTERS_THE_BATTLEFIELD;
        }

        @Override
        public boolean checkTrigger(GameEvent event, Game game) {
            Permanent permanent = event.getTargetId().equals(getSourceId()) ? game.getPermanent(event.getTargetId()) : null;
            if (permanent == null) {
                return false;
            }
            getEffects().setTargetPointer(new FixedTarget(permanent, game));
            return true;
        }

        @Override
        public boolean isInactive(Game game) {
            return super.isInactive(game) || game.getStack().getSpell(getSourceId()) == null && game.getPermanent(getSourceId()) == null;
        }
    }

    private static class OffspringTokenEffect extends OneShotEffect {

        private OffspringTokenEffect() {
            super(Outcome.PutCreatureInPlay);
            staticText = "create a 1/1 token copy of it";
        }

        private OffspringTokenEffect(final OffspringTokenEffect effect) {
            super(effect);
        }

        @Override
        public OffspringTokenEffect copy() {
            return new OffspringTokenEffect(this);
        }

        @Override
        public boolean apply(Game game, Ability source) {
            Permanent permanent = getTargetPointer().getFirstTargetPermanentOrLKI(game, source);
            return permanent != null && new CreateTokenCopyTargetEffect(null, null, false, 1, false, false, null, 1, 1, false)
                    .setSavedPermanent(permanent).apply(game, source);
        }
    }
}
