package convoke.test;

import java.util.ArrayList;
import java.util.List;
import mage.constants.PhaseStep;
import mage.constants.Zone;
import mage.game.permanent.Permanent;
import org.mage.test.player.TestPlayer;
import org.mage.test.serverside.base.CardTestPlayerBase;

/** Player A has all the mana there could be a use for, and is asked about everything. */
abstract class RichTestBase extends CardTestPlayerBase {

    protected static final PhaseStep MAIN = PhaseStep.PRECOMBAT_MAIN;

    protected void ready() {
        setStrictChooseMode(true);
        for (String land : new String[]{"Plains", "Island", "Swamp", "Mountain", "Forest"}) {
            addCard(Zone.BATTLEFIELD, playerA, land, 8);
        }
    }

    protected void cast(String card) {
        castSpell(1, MAIN, playerA, card);
    }

    protected void cast(String card, String target) {
        castSpell(1, MAIN, playerA, card, target);
    }

    protected void resolve() {
        waitStackResolved(1, MAIN);
    }

    protected void stopAt(int turn, PhaseStep step) {
        setStopAt(turn, step);
        execute();
    }

    /** Plays the first turn up to combat, and says whether what is to be cast there was to be had. */
    protected boolean casts(String card) {
        try {
            stopAt(1, PhaseStep.BEGIN_COMBAT);
            return true;
        } catch (AssertionError e) {
            // Anything else that goes wrong is no answer.
            if (!String.valueOf(e.getMessage()).contains("Can't find ability to activate command: Cast " + card)) {
                throw e;
            }
            return false;
        }
    }

    /** What the players are told from here on. */
    protected List<String> listen(int turn, PhaseStep step) {
        List<String> told = new ArrayList<>();
        runCode("listen", turn, step, playerA, (info, player, game) ->
                game.addTableEventListener(event -> told.add(String.valueOf(event.getMessage()))));
        return told;
    }

    protected Permanent permanent(TestPlayer player, String name) {
        for (Permanent permanent : currentGame.getBattlefield().getAllActivePermanents(player.getId())) {
            if (permanent.getName().equals(name)) {
                return permanent;
            }
        }
        throw new AssertionError("no " + name);
    }
}
