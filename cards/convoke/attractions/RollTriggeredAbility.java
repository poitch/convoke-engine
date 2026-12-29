package convoke.attractions;

import mage.abilities.TriggeredAbilityImpl;
import mage.abilities.effects.Effect;
import mage.constants.RollDieType;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.events.DieRolledEvent;
import mage.game.events.GameEvent;

/** Whenever you roll a certain number, on whatever die and for whatever reason. */
public class RollTriggeredAbility extends TriggeredAbilityImpl {

    private final int roll;

    public RollTriggeredAbility(int roll, Effect effect) {
        super(Zone.BATTLEFIELD, effect, false);
        this.roll = roll;
        setTriggerPhrase("Whenever you roll a " + roll + ", ");
    }

    private RollTriggeredAbility(final RollTriggeredAbility ability) {
        super(ability);
        this.roll = ability.roll;
    }

    @Override
    public RollTriggeredAbility copy() {
        return new RollTriggeredAbility(this);
    }

    @Override
    public boolean checkEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.DIE_ROLLED;
    }

    @Override
    public boolean checkTrigger(GameEvent event, Game game) {
        DieRolledEvent rolled = (DieRolledEvent) event;
        return rolled.getRollDieType() == RollDieType.NUMERICAL && rolled.getResult() == roll && isControlledBy(event.getTargetId());
    }
}
