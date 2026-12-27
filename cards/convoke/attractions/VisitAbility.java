package convoke.attractions;

import mage.abilities.Ability;
import mage.abilities.TriggeredAbilityImpl;
import mage.abilities.effects.Effect;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.permanent.Permanent;
import mage.util.CardUtil;

/**
 * Rule 702.159: whenever you roll to visit your Attractions and the result is lit on this one. The lit numbers
 * are kept here, so whatever becomes a copy of the Attraction has them too.
 */
public class VisitAbility extends TriggeredAbilityImpl {

    private final String lights;

    /** @param lights the lit numbers, from low to high */
    public VisitAbility(String lights, Effect effect) {
        super(Zone.BATTLEFIELD, effect, false);
        this.lights = lights;
    }

    private VisitAbility(final VisitAbility ability) {
        super(ability);
        this.lights = ability.lights;
    }

    @Override
    public VisitAbility copy() {
        return new VisitAbility(this);
    }

    static boolean isLit(Permanent permanent, int result, Game game) {
        for (Ability ability : permanent.getAbilities(game)) {
            if (ability instanceof VisitAbility && ((VisitAbility) ability).lights.contains(String.valueOf(result))) {
                return true;
            }
        }
        return false;
    }

    @Override
    public boolean checkEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.CUSTOM_EVENT;
    }

    @Override
    public boolean checkTrigger(GameEvent event, Game game) {
        return AttractionEvent.VISITED.is(event) && event.getTargetId().equals(getSourceId())
                && lights.contains(String.valueOf(event.getAmount()));
    }

    @Override
    public String getRule() {
        return "Visit (" + String.join(", ", lights.split("")) + ") &mdash; " + CardUtil.getTextWithFirstCharUpperCase(super.getRule());
    }
}
