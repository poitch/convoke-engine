package convoke.test;

import convoke.attractions.Attractions;
import mage.abilities.keyword.IndestructibleAbility;
import mage.abilities.keyword.MenaceAbility;
import mage.cards.repository.CardRepository;
import mage.constants.PhaseStep;
import mage.constants.Zone;
import mage.counters.CounterType;
import org.junit.Assert;
import org.junit.Test;
import org.mage.test.player.TestPlayer;

/** The cards that have to do with Attractions and are none themselves. */
public class AttractionCardsTest extends AttractionTestBase {

    @Test
    public void testThoseThatOpenOneAsTheyEnter() {
        String[] cards = {"Rad Rascal", "Ride Guide", "Deadbeat Attendant", "Seasoned Buttoneer", "Petting Zookeeper",
                "Squirrel Squatters", "Spinnerette, Arachnobat", "Complaints Clerk"};
        ready("200a", "201a", "202a", "204a", "205a", "206a", "209a", "210", "211a");
        for (String land : new String[]{"Plains", "Swamp", "Mountain", "Forest"}) {
            addCard(Zone.BATTLEFIELD, playerA, land, 6);
        }
        for (String card : cards) {
            addCard(Zone.HAND, playerA, card);
            cast(card);
            resolve();
        }
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertAttractionsLeft(playerA, 1);
    }

    @Test
    public void testComingAttraction() {
        ready("204a");
        addCard(Zone.HAND, playerA, "Coming Attraction");
        addCard(Zone.LIBRARY, playerA, "Snow-Covered Forest");
        cast("Coming Attraction");
        addTarget(playerA, "Snow-Covered Forest");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertTapped("Snow-Covered Forest", true);
        assertPermanentCount(playerA, "Clown Extruder", 1);
    }

    /** Two were visited, so there are two, and they attack with it. */
    @Test
    public void testSquirrelSquatters() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Clown Extruder");
        addCard(Zone.BATTLEFIELD, playerA, "Information Booth");
        addCard(Zone.BATTLEFIELD, playerA, "Squirrel Squatters");
        setDieRollResult(playerA, 6);
        setChoice(playerA, "Visit");
        attack(1, playerA, "Squirrel Squatters");
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertPermanentCount(playerA, "Squirrel Token", 2);
        assertTappedCount("Squirrel Token", true, 2);
        assertLife(playerB, 20 - 4 - 2);
    }

    @Test
    public void testDeeKay() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Dee Kay, Finder of the Lost");
        addCard(Zone.BATTLEFIELD, playerA, "Clown Extruder");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        addCard(Zone.GRAVEYARD, playerA, "Hill Giant");
        addCard(Zone.HAND, playerA, "Line Cutter");
        setDieRollResult(playerA, 6);
        // The visit and Dee Kay at once.
        setChoice(playerA, "Visit");
        addTarget(playerA, "Hill Giant");
        resolve();
        cast("Line Cutter");
        setDieRollResult(playerA, 4);
        addTarget(playerA, "Memnite");
        setChoice(playerA, true);
        resolve();
        checkPermanentTapped("tapped", 1, MAIN, playerA, playerB, "Memnite", true, 1);
        setDieRollResult(playerA, 2);
        setChoice(playerA, "Visit");
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertHandCount(playerA, "Hill Giant", 1);
        assertLife(playerA, 21);
        assertLife(playerB, 19);
    }

    @Test
    public void testTheMostDangerousGamer() {
        ready("204a", "218a");
        addCard(Zone.HAND, playerA, "The Most Dangerous Gamer");
        cast("The Most Dangerous Gamer");
        setDieRollResult(playerA, 1);
        attack(3, playerA, "The Most Dangerous Gamer");
        stopAt(3, PhaseStep.POSTCOMBAT_MAIN);

        assertAttractionsLeft(playerA, 0);
        assertPowerToughness(playerA, "The Most Dangerous Gamer", 4, 4);
        assertLife(playerB, 16);
    }

    @Test
    public void testSpinnerette() {
        ready("204a");
        addCard(Zone.BATTLEFIELD, playerA, "Spinnerette, Arachnobat");
        addCard(Zone.BATTLEFIELD, playerA, "Information Booth");
        addCard(Zone.BATTLEFIELD, playerA, "Roller Coaster");
        addCard(Zone.HAND, playerA, "Rad Rascal");
        setDieRollResult(playerA, 1);
        checkPT("two", 1, MAIN, playerA, "Spinnerette, Arachnobat", 2, 4);
        cast("Rad Rascal");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Spinnerette, Arachnobat", 4, 4);
        assertAbilityCount(playerA, "Spinnerette, Arachnobat", MenaceAbility.class, 1);
    }

    @Test
    public void testDraconianGateBot() {
        ready("204a");
        addCard(Zone.HAND, playerA, "Draconian Gate-Bot", 2);
        cast("Draconian Gate-Bot");
        setModeChoice(playerA, "1");
        resolve();
        checkPermanentCount("opened", 1, MAIN, playerA, "Clown Extruder", 1);
        cast("Draconian Gate-Bot");
        setModeChoice(playerA, "2");
        addTarget(playerA, "Clown Extruder");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertJunkyard(playerA, "Clown Extruder");
    }

    @Test
    public void testComplaintsClerk() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Complaints Clerk");
        addCard(Zone.HAND, playerA, "Line Cutter");
        cast("Line Cutter");
        setDieRollResult(playerA, 1);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Clown Robot Token", 1);
    }

    @Test
    public void testCommandPerformance() {
        ready("204a");
        addCard(Zone.HAND, playerA, "Command Performance", 2);
        cast("Command Performance");
        setModeChoice(playerA, "1");
        setModeChoice(playerA, "2");
        setDieRollResult(playerA, 6);
        resolve();
        convoke.stickers.Stickers.bring(playerA.getId(), java.util.Collections.singletonList("Ancestral Hot Dog Minotaur"));
        cast("Command Performance");
        setModeChoice(playerA, "3");
        setModeChoice(playerA, "4");
        setChoice(playerA, "Clown Robot Token");
        setChoice(playerA, "{TK}{TK}: 1/4");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Clown Extruder", 1);
        assertPowerToughness(playerA, "Clown Robot Token", 1, 4);
        assertCounterCount(playerA, CounterType.TICKET, 0);
    }

    /** The first roll never happened, so nobody sees the 1. */
    @Test
    public void testMonitorMonitor() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Monitor Monitor");
        addCard(Zone.BATTLEFIELD, playerA, "Complaints Clerk");
        addCard(Zone.BATTLEFIELD, playerA, "Information Booth");
        addCard(Zone.HAND, playerA, "Line Cutter");
        setDieRollResult(playerA, 1);
        setChoice(playerA, true);
        setDieRollResult(playerA, 6);
        resolve();
        cast("Line Cutter");
        // Once each turn, so nothing is asked about this one.
        setDieRollResult(playerA, 1);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Clown Robot Token", 1);
        assertHandCount(playerA, 1);
    }

    /** Two dice at once, of which the first is rolled again. */
    @Test
    public void testMonitorMonitorWithTwoDice() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Monitor Monitor");
        addCard(Zone.BATTLEFIELD, playerA, "Dee Kay, Finder of the Lost");
        addCard(Zone.HAND, playerA, "Maddening Hex");
        addCard(Zone.HAND, playerA, "Growth Spurt");
        addCard(Zone.BATTLEFIELD, playerA, "Barbarian Class");
        castSpell(1, MAIN, playerA, "Growth Spurt", "Monitor Monitor");
        setDieRollResult(playerA, 1);
        setDieRollResult(playerA, 3);
        setChoice(playerA, true);
        setChoice(playerA, "Die 1: 1");
        setChoice(playerA, org.mage.test.player.TestPlayer.CHOICE_SKIP);
        setDieRollResult(playerA, 5);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Monitor Monitor", 7, 10);
    }

    @Test
    public void testMotionSickness() {
        ready();
        addCard(Zone.HAND, playerA, "Motion Sickness");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerA, "Clown Extruder");
        setDieRollResult(playerA, 1);
        castSpell(1, MAIN, playerA, "Motion Sickness", "Grizzly Bears");
        attack(2, playerB, "Hill Giant");
        setDieRollResult(playerA, 6);
        setChoice(playerA, "Visit");
        addTarget(playerA, "Hill Giant");
        setChoice(playerA, true);
        stopAt(4, PhaseStep.PRECOMBAT_MAIN);

        assertAttachedTo(playerB, "Motion Sickness", "Hill Giant", true);
        assertTapped("Hill Giant", true);
        assertTapped("Grizzly Bears", false);
    }

    @Test
    public void testBlackHole() {
        ready();
        visit("Clown Extruder");
        addCard(Zone.HAND, playerA, "Black Hole");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        resolve();
        cast("Black Hole");
        addTarget(playerA, "Grizzly Bears^Hill Giant");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, 2);
        assertPermanentCount(playerB, "Memnite", 1);
    }

    @Test
    public void testDiscourtesyClerk() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Discourtesy Clerk");
        addCard(Zone.BATTLEFIELD, playerA, "Clown Extruder", 3);
        setDieRollResult(playerA, 1);
        stopAt(2, PhaseStep.UPKEEP);

        assertHandCount(playerA, 1);
        assertLife(playerA, 19);
    }

    /** The Attraction has to be that player's. */
    @Test
    public void testDownForRepairs() {
        ready();
        bring(playerB, "218a");
        addCard(Zone.BATTLEFIELD, playerA, "Clown Extruder");
        addCard(Zone.BATTLEFIELD, playerB, "Mountain", 4);
        addCard(Zone.HAND, playerB, "Rad Rascal");
        addCard(Zone.HAND, playerB, "Memnite");
        addCard(Zone.HAND, playerB, "Island");
        addCard(Zone.HAND, playerA, "Down for Repairs");
        setDieRollResult(playerA, 1);
        castSpell(2, MAIN, playerB, "Rad Rascal");
        setDieRollResult(playerA, 1);
        castSpell(3, MAIN, playerA, "Down for Repairs");
        addTarget(playerA, playerB);
        addTarget(playerA, "Information Booth");
        setChoice(playerA, "Memnite");
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Memnite", 1);
        assertJunkyard(playerB, "Information Booth");
        assertJunkyard(playerA);
        assertPermanentCount(playerA, "Clown Extruder", 1);
    }

    @Test
    public void testLifetimePassHolder() {
        ready("204a");
        addCard(Zone.HAND, playerA, "\"Lifetime\" Pass Holder");
        addCard(Zone.HAND, playerA, "Shock");
        cast("\"Lifetime\" Pass Holder");
        resolve();
        checkPermanentTapped("tapped", 1, MAIN, playerA, "\"Lifetime\" Pass Holder", true, 1);
        castSpell(1, MAIN, playerA, "Shock", "\"Lifetime\" Pass Holder");
        resolve();
        checkPermanentCount("opened", 1, MAIN, playerA, "Clown Extruder", 1);
        setDieRollResult(playerA, 6);
        setChoice(playerA, "Visit");
        setChoice(playerA, true);
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "\"Lifetime\" Pass Holder", 1);
        assertPermanentCount(playerA, "Clown Robot Token", 1);
    }

    @Test
    public void testQuickFixer() {
        ready("204a");
        addCard(Zone.BATTLEFIELD, playerA, "Quick Fixer");
        attack(1, playerA, "Quick Fixer");
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertPermanentCount(playerA, "Clown Extruder", 1);
        assertAbilityCount(playerA, "Quick Fixer", MenaceAbility.class, 1);
    }

    @Test
    public void testSoulSwindler() {
        ready();
        visit("Clown Extruder");
        addCard(Zone.HAND, playerA, "Soul Swindler");
        resolve();
        cast("Soul Swindler");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertAbility(playerA, "Soul Swindler", IndestructibleAbility.getInstance(), true);
    }

    /** The copy can be cast at every visit, with Myra or without. */
    @Test
    public void testMyra() {
        ready("204a");
        addCard(Zone.BATTLEFIELD, playerA, "Myra the Magnificent");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        addCard(Zone.HAND, playerA, "Murder");
        castSpell(1, MAIN, playerA, "Lightning Bolt", playerB);
        resolve();
        checkPermanentCount("opened", 1, MAIN, playerA, "Clown Extruder", 1);
        activateAbility(1, MAIN, playerA, "{X}, {T}: Exile");
        setChoice(playerA, "X=1");
        addTarget(playerA, "Lightning Bolt");
        setChoice(playerA, "Clown Extruder");
        resolve();
        castSpell(1, MAIN, playerA, "Murder", "Myra the Magnificent");
        setDieRollResult(playerA, 6);
        setChoice(playerA, "Visit");
        setChoice(playerA, true);
        addTarget(playerA, playerB);
        setDieRollResult(playerA, 6);
        setChoice(playerA, "Visit");
        setChoice(playerA, false);
        stopAt(5, PhaseStep.BEGIN_COMBAT);

        assertExileCount(playerA, "Lightning Bolt", 1);
        assertLife(playerB, 20 - 3 - 3);
        assertCounterCount(playerA, "Clown Extruder", "midway", 1);
        assertPermanentCount(playerA, "Clown Robot Token", 2);
        Assert.assertEquals(1, Attractions.visited(playerA.getId(), currentGame));
    }

    private void downForRepairs() {
        setStrictChooseMode(true);
        bring(playerA, "204a");
        bring(playerB, "218a");
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 3);
        addCard(Zone.BATTLEFIELD, playerB, "Mountain", 4);
        addCard(Zone.HAND, playerB, "Rad Rascal");
        addCard(Zone.HAND, playerB, "Memnite");
        addCard(Zone.HAND, playerA, "Down for Repairs");
        castSpell(2, MAIN, playerB, "Rad Rascal");
        castSpell(3, MAIN, playerA, "Down for Repairs");
        addTarget(playerA, playerB);
        addTarget(playerA, "Information Booth");
    }

    /** The player is no legal target any more, and the Attraction still is. */
    @Test
    public void testDownForRepairsWithoutThePlayer() {
        downForRepairs();
        addCard(Zone.BATTLEFIELD, playerB, "Plains");
        addCard(Zone.HAND, playerB, "Blossoming Calm");
        castSpell(3, MAIN, playerB, "Blossoming Calm", TestPlayer.NO_TARGET, "Down for Repairs");
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertHandCount(playerB, "Memnite", 1);
        assertJunkyard(playerB, "Information Booth");
    }

    /** The Attraction isn't that player's any more. */
    @Test
    public void testDownForRepairsWhenItChangesHands() {
        downForRepairs();
        addCard(Zone.BATTLEFIELD, playerA, "Vedalken Orrery");
        addCard(Zone.BATTLEFIELD, playerA, "Island", 6);
        addCard(Zone.HAND, playerA, "Confiscate");
        castSpell(3, MAIN, playerA, "Confiscate", "Information Booth", "Down for Repairs");
        setChoice(playerA, "Memnite");
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Memnite", 1);
        assertJunkyard(playerB);
        assertPermanentCount(playerA, "Information Booth", 1);
    }

    @Test
    public void testDownForRepairsIsNotForOnesOwn() {
        ready();
        bring(playerA, "204a");
        addCard(Zone.HAND, playerA, "Rad Rascal");
        addCard(Zone.HAND, playerA, "Down for Repairs");
        addCard(Zone.HAND, playerB, "Memnite");
        cast("Rad Rascal");
        resolve();
        cast("Down for Repairs");
        addTarget(playerA, playerB);
        addTarget(playerA, "Clown Extruder");
        setChoice(playerA, "Memnite");
        try {
            stopAt(1, PhaseStep.BEGIN_COMBAT);
        } catch (AssertionError e) {
            Assert.assertTrue(e.getMessage(), e.getMessage().contains("addTarget with [Clown Extruder], but not used"));
            return;
        }
        Assert.fail("it was a target");
    }

    /** What the copy can be cast as is the choice of whoever casts it. */
    private void myra(String card, String as) {
        ready("204a");
        addCard(Zone.BATTLEFIELD, playerA, "Myra the Magnificent");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        addCard(Zone.GRAVEYARD, playerA, card);
        castSpell(1, MAIN, playerA, "Lightning Bolt", playerB);
        resolve();
        activateAbility(1, MAIN, playerA, "{X}, {T}: Exile");
        setChoice(playerA, "X=" + CardRepository.instance.findCard(card).getManaValue());
        addTarget(playerA, card);
        setChoice(playerA, "Clown Extruder");
        setDieRollResult(playerA, 6);
        setChoice(playerA, "Visit");
        setChoice(playerA, true);
        setChoice(playerA, as);
    }

    @Test
    public void testMyraWithACardOfTwoHalves() {
        myra("Fire // Ice", "Cast Ice");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addTarget(playerA, "Hill Giant");
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertTapped("Hill Giant", true);
        assertExileCount(playerA, "Fire // Ice", 1);
    }

    /** Whether anybody has stickers is known only when what is in the Attraction decks is. */
    @Test
    public void testStickersForAnAttraction() {
        ready("206a");
        runCode("sheets", 1, PhaseStep.UPKEEP, playerA, (info, player, game) ->
                Assert.assertEquals(info, 3, convoke.stickers.Stickers.sheets(player.getId(), game).size()));
        stopAt(1, PhaseStep.DRAW);
    }

    @Test
    public void testNoStickersForAnother() {
        ready("204a");
        runCode("sheets", 1, PhaseStep.UPKEEP, playerA, (info, player, game) ->
                Assert.assertEquals(info, 0, convoke.stickers.Stickers.sheets(player.getId(), game).size()));
        stopAt(1, PhaseStep.DRAW);
    }
}
