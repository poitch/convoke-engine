package convoke.attractions;

import mage.abilities.TriggeredAbilityImpl;
import mage.abilities.effects.Effect;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.events.GameEvent;

/** Whenever you do something with an Attraction. */
public class AttractionTriggeredAbility extends TriggeredAbilityImpl {

    private final AttractionEvent what;
    private final int roll;

    public AttractionTriggeredAbility(AttractionEvent what, Effect effect, boolean optional) {
        this(Zone.BATTLEFIELD, what, 0, effect, optional);
    }

    /** @param roll the result it takes, or 0 for any */
    public AttractionTriggeredAbility(Zone zone, AttractionEvent what, int roll, Effect effect, boolean optional) {
        super(zone, effect, optional);
        this.what = what;
        this.roll = roll;
        setTriggerPhrase(what.getPhrase() + (roll == 0 ? "" : "if you roll a " + roll + ", "));
    }

    private AttractionTriggeredAbility(final AttractionTriggeredAbility ability) {
        super(ability);
        this.what = ability.what;
        this.roll = ability.roll;
    }

    @Override
    public AttractionTriggeredAbility copy() {
        return new AttractionTriggeredAbility(this);
    }

    @Override
    public boolean checkEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.CUSTOM_EVENT;
    }

    @Override
    public boolean checkTrigger(GameEvent event, Game game) {
        return what.is(event) && isControlledBy(event.getPlayerId()) && (roll == 0 || roll == event.getAmount());
    }
}
