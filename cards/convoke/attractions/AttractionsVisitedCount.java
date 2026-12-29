package convoke.attractions;

import mage.abilities.Ability;
import mage.abilities.dynamicvalue.DynamicValue;
import mage.abilities.effects.Effect;
import mage.game.Game;

/** The number of Attractions you've visited this turn. */
public enum AttractionsVisitedCount implements DynamicValue {
    instance;

    @Override
    public int calculate(Game game, Ability source, Effect effect) {
        return Attractions.visited(source.getControllerId(), game);
    }

    @Override
    public AttractionsVisitedCount copy() {
        return this;
    }

    @Override
    public String toString() {
        return "1";
    }

    @Override
    public String getMessage() {
        return "Attraction you've visited this turn";
    }
}
