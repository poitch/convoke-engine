package convoke.test;

import mage.constants.PhaseStep;
import mage.constants.Zone;
import org.junit.Test;

/** Cards whose filter asks a method of their watcher: `filter.add(Watcher::check)`. */
public class WatchedFilterTest extends RichTestBase {

    private void fight(String blocker) {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "Maarika, Brutal Gladiator");
        addCard(Zone.BATTLEFIELD, playerB, blocker);
        addCard(Zone.BATTLEFIELD, playerB, "Fellwar Stone");
        attack(1, playerA, "Maarika, Brutal Gladiator");
        block(1, playerB, blocker, "Maarika, Brutal Gladiator");
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);
    }

    @Test
    public void testMaarikaWithMoreDamageThanItTakes() {
        setChoice(playerB, "Fellwar Stone");
        fight("Hill Giant");

        assertGraveyardCount(playerB, "Hill Giant", 1);
        assertGraveyardCount(playerB, "Fellwar Stone", 1);
    }

    @Test
    public void testMaarikaWithNoneTooMuch() {
        fight("Indomitable Ancients");

        assertPermanentCount(playerB, "Indomitable Ancients", 1);
        assertPermanentCount(playerB, "Fellwar Stone", 1);
    }

    /** Of two that are cast, only the first sets it off. */
    @Test
    public void testArcaneBombardment() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Arcane Bombardment");
        addCard(Zone.GRAVEYARD, playerA, "Angel's Mercy");
        addCard(Zone.HAND, playerA, "Shock", 2);
        castSpell(1, MAIN, playerA, "Shock", playerB);
        setChoice(playerA, "Angel's Mercy");
        resolve();
        castSpell(1, MAIN, playerA, "Shock", playerB);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertExileCount(playerA, "Angel's Mercy", 1);
        assertGraveyardCount(playerA, "Shock", 2);
        assertLife(playerA, 27);
        assertLife(playerB, 16);
    }

    private void mill(String card, int n) {
        setStrictChooseMode(true);
        skipInitShuffling();
        addCard(Zone.BATTLEFIELD, playerA, "Captain N'ghathrod");
        addCard(Zone.GRAVEYARD, playerB, "Hill Giant");
        addCard(Zone.LIBRARY, playerB, card, n);
        attack(1, playerA, "Captain N'ghathrod");
        stopAt(2, PhaseStep.UPKEEP);
    }

    @Test
    public void testCaptainNghathrod() {
        addTarget(playerA, "Serra Angel");
        mill("Serra Angel", 1);

        assertPermanentCount(playerA, "Serra Angel", 1);
        assertGraveyardCount(playerB, 3);
    }

    /** What was in the graveyard before is not to be had: nobody is asked for a target. */
    @Test
    public void testCaptainNghathrodWithNothingNew() {
        mill("Mountain", 3);

        assertGraveyardCount(playerB, "Hill Giant", 1);
        assertGraveyardCount(playerB, "Mountain", 3);
    }
}
