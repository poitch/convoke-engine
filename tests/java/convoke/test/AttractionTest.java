package convoke.test;

import convoke.attractions.Attractions;
import mage.abilities.keyword.IndestructibleAbility;
import mage.constants.PhaseStep;
import mage.constants.Zone;
import org.junit.Assert;
import org.junit.Test;

/** Attraction decks, opening them, visiting them, and the junkyard. */
public class AttractionTest extends AttractionTestBase {

    @Test
    public void testOpenAndVisitTheTurnAfter() {
        ready("218a");
        addCard(Zone.HAND, playerA, "Rad Rascal");
        cast("Rad Rascal");
        // Nothing is rolled in the turn it is opened, and nothing in the turn of someone else.
        setDieRollResult(playerA, 2);
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Information Booth", 1);
        assertAttractionsLeft(playerA, 0);
        // One drawn for the turn, one for the visit.
        assertHandCount(playerA, 2);
        assertJunkyard(playerA);
    }

    /** The four printings of the booth differ in the number that is lit beside the 6. */
    @Test
    public void testOnlyLitNumbersVisit() {
        ready("218d");
        addCard(Zone.HAND, playerA, "Rad Rascal");
        cast("Rad Rascal");
        setDieRollResult(playerA, 2);
        setDieRollResult(playerA, 5);
        stopAt(5, PhaseStep.BEGIN_COMBAT);

        // Two for two turns and one for the 5.
        assertHandCount(playerA, 3);
        Assert.assertTrue(permanent(playerA, "Information Booth").getRules(currentGame).toString(),
                permanent(playerA, "Information Booth").getRules(currentGame).get(0).contains("Visit (5, 6) &mdash; Draw a card."));
    }

    /** All of them are visited with one roll, and which of the two is first is for their controller to say. */
    @Test
    public void testOneRollForAll() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Information Booth");
        addCard(Zone.BATTLEFIELD, playerA, "Clown Extruder");
        setDieRollResult(playerA, 6);
        setChoice(playerA, "Visit");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertHandCount(playerA, 1);
        assertPermanentCount(playerA, "Clown Robot Token", 1);
        Assert.assertEquals(2, Attractions.visited(playerA.getId(), currentGame));
        Assert.assertEquals(0, Attractions.visited(playerB.getId(), currentGame));
    }

    @Test
    public void testNothingToOpen() {
        ready();
        addCard(Zone.HAND, playerA, "Step Right Up");
        cast("Step Right Up");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerA, "Step Right Up", 1);
        assertAttractionsLeft(playerA, -1);
    }

    /** The third is not opened, as there are only two. */
    @Test
    public void testAnAttractionDeckRunsOut() {
        ready("218a", "204a");
        addCard(Zone.HAND, playerA, "Step Right Up");
        addCard(Zone.HAND, playerA, "Rad Rascal");
        cast("Step Right Up");
        resolve();
        cast("Rad Rascal");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Information Booth", 1);
        assertPermanentCount(playerA, "Clown Extruder", 1);
        assertAttractionsLeft(playerA, 0);
    }

    /** It goes to the junkyard and not to the graveyard, however it goes. */
    @Test
    public void testJunkyard() {
        ready("218a", "204a", "232a");
        addCard(Zone.HAND, playerA, "Step Right Up", 1);
        addCard(Zone.HAND, playerA, "Rad Rascal", 1);
        addCard(Zone.HAND, playerA, "Shatter");
        addCard(Zone.HAND, playerA, "Unsummon");
        addCard(Zone.HAND, playerA, "Repulse");
        addCard(Zone.HAND, playerA, "Hurkyl's Recall");
        cast("Step Right Up");
        resolve();
        cast("Rad Rascal");
        resolve();
        castSpell(1, MAIN, playerA, "Shatter", "Clown Extruder");
        resolve();
        castSpell(1, MAIN, playerA, "Hurkyl's Recall", playerA);
        // Which of the two is first in the junkyard is not asked.
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Clown Extruder", 0);
        assertPermanentCount(playerA, "Information Booth", 0);
        assertPermanentCount(playerA, "Trash Bin", 0);
        assertGraveyardCount(playerA, "Clown Extruder", 0);
        // Three spells, and the two that were not cast are still held.
        assertGraveyardCount(playerA, 3);
        assertHandCount(playerA, 2);
        Attractions all = (Attractions) currentGame.getState().getValue("attractions");
        Assert.assertEquals(3, all.getJunkyard().size());
        Assert.assertTrue(currentGame.getState().getCommand().isEmpty());
    }

    @Test
    public void testExiledIsExiled() {
        ready("218a");
        addCard(Zone.HAND, playerA, "Rad Rascal");
        addCard(Zone.HAND, playerA, "Revoke Existence");
        cast("Rad Rascal");
        resolve();
        castSpell(1, MAIN, playerA, "Revoke Existence", "Information Booth");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertExileCount(playerA, "Information Booth", 1);
        assertJunkyard(playerA);
    }

    /** Both would put it somewhere else, and its owner says which of the two does. */
    private void leyline(String first) {
        ready("218a");
        addCard(Zone.HAND, playerA, "Rad Rascal");
        addCard(Zone.HAND, playerA, "Shatter");
        addCard(Zone.BATTLEFIELD, playerB, "Leyline of the Void");
        cast("Rad Rascal");
        resolve();
        castSpell(1, MAIN, playerA, "Shatter", "Information Booth");
        setChoice(playerA, first);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Information Booth", 0);
    }

    @Test
    public void testLeylineOfTheVoid() {
        leyline("Leyline of the Void");
        assertExileCount(playerA, "Information Booth", 1);
        assertJunkyard(playerA);
    }

    @Test
    public void testJunkyardBeforeLeylineOfTheVoid() {
        leyline("Information Booth");
        assertExileCount(playerA, "Information Booth", 0);
        assertJunkyard(playerA, "Information Booth");
    }

    /** It leaves the battlefield, but nothing is put into a graveyard. */
    @Test
    public void testWhatWaitsForAGraveyard() {
        ready("218a");
        addCard(Zone.HAND, playerA, "Rad Rascal");
        addCard(Zone.HAND, playerA, "Shatter");
        addCard(Zone.BATTLEFIELD, playerA, "Disciple of the Vault");
        cast("Rad Rascal");
        resolve();
        castSpell(1, MAIN, playerA, "Shatter", "Information Booth");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertJunkyard(playerA, "Information Booth");
        assertLife(playerB, 20);
    }

    /** A copy has the same numbers lit, and whoever is no Attraction card dies like anyone. */
    @Test
    public void testACopyIsVisitedToo() {
        ready("218d");
        addCard(Zone.HAND, playerA, "Rad Rascal");
        addCard(Zone.HAND, playerA, "Copy Artifact");
        addCard(Zone.HAND, playerA, "Shatter");
        cast("Rad Rascal");
        resolve();
        cast("Copy Artifact");
        setChoice(playerA, true);
        setChoice(playerA, "Information Booth");
        setDieRollResult(playerA, 5);
        setChoice(playerA, "Visit");
        castSpell(3, PhaseStep.BEGIN_COMBAT, playerA, "Shatter", "Information Booth[only copy]");
        stopAt(3, PhaseStep.DECLARE_ATTACKERS);

        // One for the turn, two for the visits.
        assertHandCount(playerA, 3);
        assertGraveyardCount(playerA, "Copy Artifact", 1);
        assertPermanentCount(playerA, "Information Booth", 1);
        assertJunkyard(playerA);
    }

    /** Whose turn it is rolls, and only for their own. */
    @Test
    public void testEverybodyHasTheirOwn() {
        ready();
        addCard(Zone.BATTLEFIELD, playerB, "Clown Extruder");
        setDieRollResult(playerB, 6);
        stopAt(2, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerB, "Clown Robot Token", 1);
        Assert.assertEquals(1, Attractions.visited(playerB.getId(), currentGame));
    }

    /** The turn's visits are forgotten with the turn. */
    @Test
    public void testVisitsAreOfOneTurn() {
        ready();
        visit("Clown Extruder");
        addCard(Zone.BATTLEFIELD, playerA, "Soul Swindler");
        runCode("visited", 1, PhaseStep.BEGIN_COMBAT, playerA, (info, player, game) -> {
            Assert.assertEquals(info, 1, Attractions.visited(player.getId(), game));
            Assert.assertTrue(info, permanent(playerA, "Soul Swindler").getAbilities(game).contains(IndestructibleAbility.getInstance()));
        });
        stopAt(2, PhaseStep.UPKEEP);

        Assert.assertEquals(0, Attractions.visited(playerA.getId(), currentGame));
        assertAbility(playerA, "Soul Swindler", IndestructibleAbility.getInstance(), false);
    }

    /** What is added to a roll counts for the visit. */
    @Test
    public void testARollThatIsChanged() {
        ready("218c");
        addCard(Zone.HAND, playerA, "Rad Rascal");
        addCard(Zone.BATTLEFIELD, playerA, "Snickering Squirrel");
        cast("Rad Rascal");
        // XMage asks before there is a result.
        setChoice(playerA, true);
        setDieRollResult(playerA, 3);
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertHandCount(playerA, 2);
        assertTapped("Snickering Squirrel", true);
    }
}
