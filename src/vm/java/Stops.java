package convoke;

import mage.constants.PhaseStep;
import mage.players.Player;
import mage.players.net.SkipPrioritySteps;
import mage.players.net.UserSkipPrioritySteps;

/**
 * The steps in which a player gets priority although nothing is on the stack, one bit for each by its
 * index. XMage's own has a switch for only some of them, and stops at all the others.
 */
public class Stops extends SkipPrioritySteps {
    private final int steps;

    public Stops(int steps) {
        this.steps = steps;
    }

    @Override
    public SkipPrioritySteps copy() {
        return this;
    }

    @Override
    public boolean isPhaseStepSet(PhaseStep step) {
        return (steps >> step.getIndex() & 1) != 0;
    }

    public static void set(Player player, int mine, int theirs) {
        player.getUserData().setUserSkipPrioritySteps(new Both(new Stops(mine), new Stops(theirs)));
    }

    public static class Both extends UserSkipPrioritySteps {
        private final Stops mine;
        private final Stops theirs;

        public Both(Stops mine, Stops theirs) {
            this.mine = mine;
            this.theirs = theirs;
        }

        @Override
        public UserSkipPrioritySteps copy() {
            return this;
        }

        @Override
        public SkipPrioritySteps getYourTurn() {
            return mine;
        }

        @Override
        public SkipPrioritySteps getOpponentTurn() {
            return theirs;
        }
    }
}
