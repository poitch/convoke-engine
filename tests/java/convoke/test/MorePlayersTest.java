package convoke.test;

import mage.constants.PhaseStep;
import mage.constants.Zone;
import org.junit.Test;
import org.mage.test.serverside.base.CardTestMultiPlayerBaseWithRangeAll;

/** What only shows with more than two at the table. Turns go from A to D, C and B. */
public class MorePlayersTest extends CardTestMultiPlayerBaseWithRangeAll {

    private static final PhaseStep MAIN = PhaseStep.PRECOMBAT_MAIN;

    private void stopAt(int turn, PhaseStep step) {
        setStopAt(turn, step);
        execute();
    }

    /** Whoever has the Mirror says who is hit now. */
    @Test
    public void testReflectingMirror() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "Reflecting Mirror");
        addCard(Zone.BATTLEFIELD, playerA, "Island", 2);
        addCard(Zone.BATTLEFIELD, playerB, "Mountain");
        addCard(Zone.HAND, playerB, "Lightning Bolt");
        castSpell(1, MAIN, playerB, "Lightning Bolt", playerA);
        activateAbility(1, MAIN, playerA, "{X}, {T}: ", "Lightning Bolt", "Lightning Bolt");
        setChoice(playerA, "PlayerC");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertLife(playerA, 20);
        assertLife(playerB, 20);
        assertLife(playerC, 17);
        assertLife(playerD, 20);
    }

    /** D is gone, so the one to the left of A is C. */
    @Test
    public void testGrenzosRebuttalAfterSomebodyLeft() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 6);
        addCard(Zone.HAND, playerA, "Grenzo's Rebuttal");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerC, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerD, "Memnite");
        concede(1, PhaseStep.UPKEEP, playerD);
        castSpell(1, MAIN, playerA, "Grenzo's Rebuttal");
        setChoice(playerA, "Hill Giant");
        setChoice(playerC, "Grizzly Bears");
        setChoice(playerB, "Ogre Token");
        setChoice(playerB, "Mountain");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerC, "Hill Giant", 1);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
        assertPermanentCount(playerA, "Ogre Token", 0);
        assertPermanentCount(playerA, "Mountain", 5);
    }

    /** It had a target for D as well, who is gone when it is copied. The copy has the same targets. */
    @Test
    public void testCopyUnderSwirlTheMistsAfterSomebodyLeft() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "Swirl the Mists");
        setChoice(playerA, "Red");
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 3);
        addCard(Zone.HAND, playerA, "Dismantling Wave");
        addCard(Zone.BATTLEFIELD, playerC, "Island", 4);
        addCard(Zone.HAND, playerC, "Counterspell");
        addCard(Zone.HAND, playerC, "Twincast");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        addCard(Zone.BATTLEFIELD, playerC, "Ornithopter");
        addCard(Zone.BATTLEFIELD, playerD, "Darksteel Relic");
        castSpell(1, MAIN, playerA, "Dismantling Wave");
        addTarget(playerA, "Ornithopter");
        addTarget(playerA, "Memnite");
        addTarget(playerA, "Darksteel Relic");
        concede(1, MAIN, playerD);
        castSpell(1, MAIN, playerC, "Counterspell", "Dismantling Wave");
        castSpell(1, MAIN, playerC, "Twincast", "Dismantling Wave");
        setChoice(playerC, false, 3);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerA, "Dismantling Wave", 1);
        assertGraveyardCount(playerC, "Counterspell", 1);
        assertGraveyardCount(playerB, "Memnite", 1);
        assertGraveyardCount(playerC, "Ornithopter", 1);
    }
}
