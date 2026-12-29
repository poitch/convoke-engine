package convoke.attractions;

import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.effects.ContinuousRuleModifyingEffectImpl;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.game.Game;
import mage.game.events.GameEvent;

/** Keeps something phased out for as long as it is on the Ferris Wheel. */
class StayPhasedOutEffect extends ContinuousRuleModifyingEffectImpl {

    private final MageObjectReference rider;

    StayPhasedOutEffect(MageObjectReference rider) {
        super(Duration.Custom, Outcome.Neutral, false, false);
        this.rider = rider;
    }

    private StayPhasedOutEffect(final StayPhasedOutEffect effect) {
        super(effect);
        this.rider = effect.rider;
    }

    @Override
    public StayPhasedOutEffect copy() {
        return new StayPhasedOutEffect(this);
    }

    @Override
    public boolean checksEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.PHASE_IN;
    }

    @Override
    public boolean applies(GameEvent event, Ability source, Game game) {
        if (!rider.refersTo(event.getTargetId(), game)) {
            return false;
        }
        if (Attractions.isRiding(rider, game)) {
            return true;
        }
        discard();
        return false;
    }
}
