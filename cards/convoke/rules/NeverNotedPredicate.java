package convoke.rules;

import mage.MageObject;
import mage.filter.predicate.Predicate;
import mage.game.Game;

/** What was noted while drafting. Nobody drafts here, so it fits nothing. */
public enum NeverNotedPredicate implements Predicate<MageObject> {
    instance;

    @Override
    public boolean apply(MageObject input, Game game) {
        return false;
    }

    @Override
    public String toString() {
        return "Noted while drafting";
    }
}
