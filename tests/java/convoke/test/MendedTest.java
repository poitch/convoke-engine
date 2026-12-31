package convoke.test;

import mage.constants.PhaseStep;
import mage.constants.Zone;
import org.junit.Test;

/** Cards of XMage that use some corner of Java which the engine did not have, or have a mistake that is mended. */
public class MendedTest extends RichTestBase {

    @Test
    public void testIllicitAuction() {
        ready();
        addCard(Zone.HAND, playerA, "Illicit Auction");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        cast("Illicit Auction", "Hill Giant");
        setChoice(playerB, true);
        setChoice(playerB, "X=3");
        setChoice(playerA, true);
        setChoice(playerA, "X=5");
        setChoice(playerB, false);
        stopAt(3, PhaseStep.PRECOMBAT_MAIN);

        assertPermanentCount(playerA, "Hill Giant", 1);
        assertLife(playerA, 15);
        assertLife(playerB, 20);
    }

    @Test
    public void testIllicitAuctionOutbid() {
        ready();
        addCard(Zone.HAND, playerA, "Illicit Auction");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        cast("Illicit Auction", "Hill Giant");
        setChoice(playerB, true);
        setChoice(playerB, "X=3");
        setChoice(playerA, false);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerB, "Hill Giant", 1);
        assertLife(playerA, 20);
        assertLife(playerB, 17);
    }

    @Test
    public void testSceptreOfEternalGlory() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "Sceptre of Eternal Glory");
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.HAND, playerA, "Forest");
        addCard(Zone.HAND, playerA, "Phyrexian Arena");
        checkPlayableAbility("two Forests", 1, MAIN, playerA, "{T}: Add three mana", false);
        playLand(1, MAIN, playerA, "Forest");
        activateManaAbility(1, MAIN, playerA, "{T}: Add three mana");
        setChoice(playerA, "Black");
        cast("Phyrexian Arena");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Phyrexian Arena", 1);
        assertTappedCount("Forest", false, 3);
    }

    @Test
    public void testDermotaxi() {
        ready();
        addCard(Zone.GRAVEYARD, playerB, "Serra Angel");
        setChoice(playerA, "Serra Angel");
        ride();
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Serra Angel", 1);
        assertExileCount(playerB, "Serra Angel", 1);
    }

    /** With no creature in any graveyard there is nothing to become a copy of. */
    @Test
    public void testDermotaxiThatExiledNothing() {
        ready();
        ride();
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Dermotaxi", 1);
        assertTapped("Grizzly Bears", true);
        assertTapped("Hill Giant", true);
    }

    private void ride() {
        addCard(Zone.HAND, playerA, "Dermotaxi");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        cast("Dermotaxi");
        resolve();
        activateAbility(1, MAIN, playerA, "Tap two untapped creatures");
        setChoice(playerA, "Grizzly Bears^Hill Giant");
    }

    /** A test is dealt at midnight. */
    @Test
    public void testElvishHouseParty() {
        addCard(Zone.BATTLEFIELD, playerA, "Elvish House Party");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Elvish House Party", 12, 12);
    }
}
