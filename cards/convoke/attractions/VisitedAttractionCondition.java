package convoke.attractions;

import mage.abilities.Ability;
import mage.abilities.condition.Condition;
import mage.game.Game;

public enum VisitedAttractionCondition implements Condition {
    instance;

    @Override
    public boolean apply(Game game, Ability source) {
        return Attractions.visited(source.getControllerId(), game) > 0;
    }

    @Override
    public String toString() {
        return "you've visited an Attraction this turn";
    }
}
