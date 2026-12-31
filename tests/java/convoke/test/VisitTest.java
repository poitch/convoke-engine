package convoke.test;

import mage.abilities.keyword.FlyingAbility;
import mage.abilities.keyword.HorsemanshipAbility;
import mage.abilities.keyword.VigilanceAbility;
import mage.constants.PhaseStep;
import mage.constants.Zone;
import mage.counters.CounterType;
import org.junit.Assert;
import org.junit.Test;

/** Each Attraction, once or for each thing it can do. */
public class VisitTest extends AttractionTestBase {

    @Test
    public void testInformationBooth() {
        ready();
        visit("Information Booth");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertHandCount(playerA, 1);
    }

    @Test
    public void testConcessionStand() {
        ready();
        visit("Concession Stand");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Food Token", 1);
    }

    @Test
    public void testClownExtruder() {
        ready();
        visit("Clown Extruder");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Clown Robot Token", 1);
    }

    @Test
    public void testFortuneTeller() {
        ready();
        removeAllCardsFromLibrary(playerA);
        skipInitShuffling();
        addCard(Zone.LIBRARY, playerA, "Memnite");
        addCard(Zone.LIBRARY, playerA, "Ornithopter");
        visit("Fortune Teller");
        addTarget(playerA, "Ornithopter");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        Assert.assertEquals("Memnite", playerA.getLibrary().getFromTop(currentGame).getName());
        assertLibraryCount(playerA, 2);
    }

    @Test
    public void testKiddieCoaster() {
        ready();
        visit("Kiddie Coaster");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Grizzly Bears", 3, 2);
        assertPowerToughness(playerB, "Memnite", 1, 1);
    }

    @Test
    public void testRollerCoaster() {
        ready();
        visit("Roller Coaster");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Grizzly Bears", 4, 2);
    }

    @Test
    public void testCostumeShop() {
        ready();
        convoke.stickers.Stickers.bring(playerA.getId(), java.util.Collections.singletonList("Ancestral Hot Dog Minotaur"));
        visit("Costume Shop");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        setChoice(playerA, "Grizzly Bears");
        setChoice(playerA, "Ancestral");
        setChoice(playerA, "Ancestral Grizzly Bears");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Ancestral Grizzly Bears", 1);
    }

    @Test
    public void testBumperCars() {
        ready();
        visit("Bumper Cars");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        addTarget(playerA, "Grizzly Bears");
        attack(1, playerA, "Grizzly Bears");
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertLife(playerB, 20);
        assertGraveyardCount(playerB, "Memnite", 1);
    }

    @Test
    public void testSpinnyRide() {
        ready();
        visit("Spinny Ride");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        addTarget(playerA, "Memnite");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertTapped("Memnite", true);
    }

    @Test
    public void testDropTower() {
        ready();
        visit("Drop Tower");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite");
        addTarget(playerA, "Memnite");
        checkAbility("flies", 1, PhaseStep.END_TURN, playerA, "Memnite", FlyingAbility.class, true);
        stopAt(2, PhaseStep.UPKEEP);

        assertAbility(playerA, "Memnite", FlyingAbility.getInstance(), false);
    }

    /** Down it comes, as soon as anybody rolls a 1. */
    @Test
    public void testDropTowerDrops() {
        ready();
        visit("Drop Tower");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite");
        addCard(Zone.HAND, playerA, "Line Cutter");
        addTarget(playerA, "Memnite");
        checkAbility("flies", 1, MAIN, playerA, "Memnite", FlyingAbility.class, false);
        resolve();
        checkAbility("flies", 1, MAIN, playerA, "Memnite", FlyingAbility.class, true);
        cast("Line Cutter");
        setDieRollResult(playerA, 1);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Line Cutter", 1);
        assertAbility(playerA, "Memnite", FlyingAbility.getInstance(), false);
    }

    @Test
    public void testFoamWeaponsKiosk() {
        ready();
        visit("Foam Weapons Kiosk");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite");
        addTarget(playerA, "Memnite");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Memnite", 2, 2);
        assertAbility(playerA, "Memnite", VigilanceAbility.getInstance(), true);
    }

    /** A balloon first, which is given away with the second visit. */
    @Test
    public void testBalloonStand() {
        ready();
        visit("Balloon Stand");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite");
        addCard(Zone.HAND, playerA, "Line Cutter");
        setModeChoice(playerA, "1");
        checkPermanentCount("balloon", 1, MAIN, playerA, "Balloon Token", 0);
        waitStackResolved(1, MAIN);
        checkPT("balloon", 1, MAIN, playerA, "Balloon Token", 1, 1);
        checkAbility("balloon", 1, MAIN, playerA, "Balloon Token", FlyingAbility.class, true);
        cast("Line Cutter");
        setDieRollResult(playerA, 6);
        setModeChoice(playerA, "2");
        addTarget(playerA, "Memnite");
        setChoice(playerA, "Balloon Token");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Balloon Token", 0);
        assertAbility(playerA, "Memnite", FlyingAbility.getInstance(), true);
    }

    @Test
    public void testBalloonStandWithoutABalloon() {
        ready();
        visit("Balloon Stand");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite");
        setModeChoice(playerA, "2");
        addTarget(playerA, "Memnite");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertAbility(playerA, "Memnite", FlyingAbility.getInstance(), false);
    }

    /** Whoever is small as it resolves rides, and stays on when they grow. */
    @Test
    public void testMerryGoRound() {
        ready();
        visit("Merry-Go-Round");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.HAND, playerA, "Giant Growth");
        waitStackResolved(1, MAIN);
        castSpell(1, MAIN, playerA, "Giant Growth", "Grizzly Bears");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Grizzly Bears", 5, 5);
        assertAbility(playerA, "Grizzly Bears", HorsemanshipAbility.getInstance(), true);
        assertAbility(playerA, "Hill Giant", HorsemanshipAbility.getInstance(), false);
    }

    @Test
    public void testTrashBin() {
        ready();
        removeAllCardsFromLibrary(playerA);
        addCard(Zone.LIBRARY, playerA, "Memnite", 3);
        visit("Trash Bin");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertLibraryCount(playerA, 1);
        assertGraveyardCount(playerA, 1);
        assertHandCount(playerA, 1);
    }

    @Test
    public void testHauntedHouse() {
        ready();
        visit("Haunted House");
        addCard(Zone.GRAVEYARD, playerA, "Hill Giant");
        addTarget(playerA, "Hill Giant");
        attack(1, playerA, "Hill Giant");
        checkPermanentCount("still there", 1, PhaseStep.POSTCOMBAT_MAIN, playerA, "Hill Giant", 1);
        stopAt(2, PhaseStep.UPKEEP);

        assertLife(playerB, 17);
        assertExileCount(playerA, "Hill Giant", 1);
    }

    @Test
    public void testBounceChamber() {
        ready();
        visit("Bounce Chamber");
        addCard(Zone.BATTLEFIELD, playerA, "Ornithopter");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Runeclaw Bear");
        setChoice(playerA, "Runeclaw Bear");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertHandCount(playerB, "Runeclaw Bear", 1);
        assertPermanentCount(playerB, "Grizzly Bears", 1);
        assertPermanentCount(playerA, "Memnite", 1);
    }

    /** Two legends of one name would not both stay. */
    @Test
    public void testHallOfMirrors() {
        ready();
        visit("Hall of Mirrors");
        addCard(Zone.BATTLEFIELD, playerA, "Isamaru, Hound of Konda");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite", 2);
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        addTarget(playerA, "Isamaru, Hound of Konda");
        checkPermanentCount("all of them", 1, PhaseStep.BEGIN_COMBAT, playerA, "Isamaru, Hound of Konda", 3);
        runCode("one legend", 1, PhaseStep.BEGIN_COMBAT, playerA, (info, player, game) -> {
            long legends = game.getBattlefield().getAllActivePermanents(player.getId()).stream()
                    .filter(permanent -> permanent.isLegendary(game)).count();
            Assert.assertEquals(info, 1, legends);
        });
        stopAt(2, PhaseStep.UPKEEP);

        assertPermanentCount(playerA, "Memnite", 2);
        assertPermanentCount(playerB, "Memnite", 1);
    }

    /** The test player attacks only once a turn, but what attacked is untapped for the second combat. */
    @Test
    public void testSwingingShip() {
        ready();
        visit("Swinging Ship");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.HAND, playerA, "Memnite");
        castSpell(1, PhaseStep.POSTCOMBAT_MAIN, playerA, "Memnite");
        attack(1, playerA, "Hill Giant");
        stopAt(1, PhaseStep.END_TURN);

        assertLife(playerB, 20 - 3);
        assertPermanentCount(playerA, "Memnite", 1);
        assertTapped("Hill Giant", false);
    }

    /** After the first combat phase it is too late. */
    @Test
    public void testSwingingShipTooLate() {
        ready("231a");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.HAND, playerA, "Rad Rascal");
        addCard(Zone.HAND, playerA, "Line Cutter");
        cast("Rad Rascal");
        attack(1, playerA, "Hill Giant");
        castSpell(1, PhaseStep.POSTCOMBAT_MAIN, playerA, "Line Cutter");
        setDieRollResult(playerA, 2);
        stopAt(1, PhaseStep.END_TURN);

        assertLife(playerB, 20 - 3);
        assertTapped("Hill Giant", true);
    }

    /** Two were visited, so there are two cards: one is played and the other goes back. */
    @Test
    public void testStorybookRide() {
        ready();
        removeAllCardsFromLibrary(playerA);
        skipInitShuffling();
        addCard(Zone.LIBRARY, playerA, "Hill Giant");
        addCard(Zone.LIBRARY, playerA, "Memnite");
        addCard(Zone.LIBRARY, playerA, "Wastes");
        addCard(Zone.BATTLEFIELD, playerA, "Clown Extruder");
        visit("Storybook Ride");
        setChoice(playerA, "Visit");
        waitStackResolved(1, MAIN);
        checkExileCount("two", 1, MAIN, playerA, "Wastes", 1);
        checkExileCount("two", 1, MAIN, playerA, "Memnite", 1);
        playLand(1, MAIN, playerA, "Wastes");
        stopAt(2, PhaseStep.UPKEEP);

        assertPermanentCount(playerA, "Wastes", 1);
        assertExileCount(playerA, 0);
        assertLibraryCount(playerA, 2);
        Assert.assertEquals("Hill Giant", playerA.getLibrary().getFromTop(currentGame).getName());
    }

    @Test
    public void testTunnelOfLoveExiles() {
        ready();
        visit("Tunnel of Love");
        setChoice(playerA, playerB.getName());
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        addCard(Zone.BATTLEFIELD, playerB, "Ornithopter");
        setChoice(playerB, "Memnite");
        setChoice(playerA, "Hill Giant");
        setChoice(playerA, true);
        checkExileCount("gone", 1, PhaseStep.BEGIN_COMBAT, playerA, "Hill Giant", 1);
        checkExileCount("gone", 1, PhaseStep.BEGIN_COMBAT, playerB, "Memnite", 1);
        stopAt(2, PhaseStep.UPKEEP);

        assertPermanentCount(playerA, "Hill Giant", 1);
        assertPermanentCount(playerB, "Memnite", 1);
    }

    @Test
    public void testTunnelOfLoveFights() {
        ready();
        visit("Tunnel of Love");
        setChoice(playerA, playerB.getName());
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        setChoice(playerB, "Memnite");
        setChoice(playerA, "Hill Giant");
        setChoice(playerA, false);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Memnite", 1);
        assertDamageReceived(playerA, "Hill Giant", 1);
    }

    /** Off it at the first 3 or less, not in its controller's untap step, and never on it again. */
    @Test
    public void testFerrisWheel() {
        ready();
        visit("Ferris Wheel");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        addTarget(playerA, "Memnite");
        checkPermanentCount("up", 1, PhaseStep.BEGIN_COMBAT, playerB, "Memnite", 0);
        checkPermanentCount("still up", 2, PhaseStep.POSTCOMBAT_MAIN, playerB, "Memnite", 0);
        // A 5, and nobody else to take.
        setDieRollResult(playerA, 5);
        checkPermanentCount("still up", 3, PhaseStep.BEGIN_COMBAT, playerB, "Memnite", 0);
        setDieRollResult(playerA, 3);
        checkPermanentCount("down", 5, PhaseStep.BEGIN_COMBAT, playerB, "Memnite", 1);
        // It has had its ride, so there is still nobody to take.
        setDieRollResult(playerA, 6);
        stopAt(7, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerB, "Memnite", 1);
    }

    /** Five, and then one more is six. */
    @Test
    public void testPickABeeble() {
        ready("218a");
        addCard(Zone.BATTLEFIELD, playerA, "The Most Dangerous Gamer");
        addCard(Zone.BATTLEFIELD, playerB, "Wastes");
        visit("Pick-a-Beeble");
        setDieRollResult(playerA, 5);
        checkPermanentCounters("five", 1, PhaseStep.BEGIN_COMBAT, playerA, "Pick-a-Beeble", CounterType.LUCK, 5);
        checkPermanentCount("one", 1, PhaseStep.BEGIN_COMBAT, playerA, "Treasure Token", 1);
        setDieRollResult(playerA, 6);
        setDieRollResult(playerA, 1);
        // The gamer sees the prize and the opening, and wants to know which is first.
        setChoice(playerA, "Whenever you open an Attraction");
        addTarget(playerA, "Wastes");
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Treasure Token", 1 + 1 + 2);
        assertPermanentCount(playerA, "Pick-a-Beeble", 0);
        assertPermanentCount(playerA, "Information Booth", 1);
        assertCounterCount(playerA, "The Most Dangerous Gamer", CounterType.P1P1, 1);
        assertPermanentCount(playerB, "Wastes", 0);
    }

    /** The turn ends before there is a combat phase in it. The next one has the one it always has. */
    @Test
    public void testSwingingShipIsForThisTurn() {
        ready();
        visit("Swinging Ship");
        addCard(Zone.BATTLEFIELD, playerA, "Goblin Rabblemaster");
        addCard(Zone.HAND, playerA, "Time Stop");
        // Player B would wait as well, and has no time to.
        waitStackResolved(1, MAIN, playerA);
        cast("Time Stop");
        setDieRollResult(playerA, 1);
        stopAt(3, PhaseStep.END_TURN);

        assertPermanentCount(playerA, "Goblin Token", 1);
    }
}
