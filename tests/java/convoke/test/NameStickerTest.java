package convoke.test;

import convoke.stickers.StickerFilters;
import convoke.stickers.Stickers;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import mage.constants.PhaseStep;
import mage.constants.Zone;
import mage.game.permanent.Permanent;
import org.junit.Assert;
import org.junit.Test;
import org.mage.test.player.TestPlayer;
import org.mage.test.serverside.base.CardTestPlayerBase;

public class NameStickerTest extends CardTestPlayerBase {

    private static final String goblin = "_____ Goblin";
    /** Ancestral has two different vowels, Hot Dog one, Minotaur four. */
    private static final String sheet = "Ancestral Hot Dog Minotaur";

    private void ready(int goblins) {
        setStrictChooseMode(true);
        Stickers.bring(playerA.getId(), Arrays.asList(sheet));
        addCard(Zone.HAND, playerA, goblin, goblins);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 3 * goblins);
    }

    private void end() {
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
    }

    @Test
    public void testMana() {
        ready(1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, goblin);
        setChoice(playerA, "Minotaur");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        checkManaPool("four vowels", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "R", 4);
        end();

        assertPermanentCount(playerA, "Minotaur Goblin", 1);
        assertPermanentCount(playerA, goblin, 0);
    }

    @Test
    public void testNoSticker() {
        ready(1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, goblin);
        setChoice(playerA, TestPlayer.CHOICE_SKIP);
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        checkManaPool("none", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "R", 0);
        end();

        assertPermanentCount(playerA, goblin, 1);
    }

    /** Three stickers on the sheet, so nothing is asked the fourth time. */
    @Test
    public void testEachOnce() {
        ready(4);
        for (String word : new String[]{"Minotaur", "Ancestral", "Hot Dog", null}) {
            castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, goblin);
            if (word != null) {
                setChoice(playerA, word);
            }
            waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        }
        end();

        assertPermanentCount(playerA, "Hot Dog Goblin", 1);
        assertPermanentCount(playerA, goblin, 1);
    }

    /** Rule 123.5: gone in a hand, and free to be used again. */
    @Test
    public void testReturnedToHand() {
        ready(1);
        addCard(Zone.BATTLEFIELD, playerA, "Island", 4);
        addCard(Zone.HAND, playerA, "Unsummon");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, goblin);
        setChoice(playerA, "Minotaur");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Unsummon", "Minotaur Goblin");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        // From the four red mana and the islands.
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, goblin);
        setChoice(playerA, "Minotaur");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        end();

        assertPermanentCount(playerA, "Minotaur Goblin", 1);
        assertGraveyardCount(playerA, "Unsummon", 1);
    }

    /** In exile everyone sees it, so it keeps the sticker, and gets a second one next to it. */
    @Test
    public void testExiledAndBack() {
        ready(1);
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 1);
        addCard(Zone.HAND, playerA, "Cloudshift");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, goblin);
        setChoice(playerA, "Minotaur");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cloudshift", "Minotaur Goblin");
        setChoice(playerA, "Hot Dog");
        setChoice(playerA, "Minotaur Hot Dog Goblin");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        checkManaPool("four and one", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "R", 5);
        end();

        assertPermanentCount(playerA, "Minotaur Hot Dog Goblin", 1);
    }

    @Test
    public void testDiedAndBack() {
        ready(1);
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 4);
        addCard(Zone.HAND, playerA, "Murder");
        addCard(Zone.HAND, playerA, "Reanimate");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, goblin);
        setChoice(playerA, "Minotaur");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Murder", "Minotaur Goblin");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Reanimate", goblin);
        setChoice(playerA, TestPlayer.CHOICE_SKIP);
        end();

        assertPermanentCount(playerA, "Minotaur Goblin", 1);
        assertLife(playerA, 20 - 3);
    }

    /** Rule 123.3b: never on what somebody else owns. */
    @Test
    public void testSomebodyElsesGoblin() {
        setStrictChooseMode(true);
        Stickers.bring(playerA.getId(), Arrays.asList(sheet));
        addCard(Zone.GRAVEYARD, playerB, goblin);
        addCard(Zone.HAND, playerA, "Reanimate");
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Reanimate", goblin);
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        checkManaPool("none", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "R", 0);
        end();

        assertPermanentCount(playerA, goblin, 1);
    }

    /** Rule 123.6b: anywhere between the words. */
    @Test
    public void testPlaceInAName() {
        setStrictChooseMode(true);
        Stickers.bring(playerA.getId(), Arrays.asList(sheet));
        addCard(Zone.HAND, playerA, "Baaallerina");
        addCard(Zone.BATTLEFIELD, playerA, "Island", 7);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Baaallerina");
        setChoice(playerA, "Grizzly Bears");
        setChoice(playerA, "Hot Dog");
        setChoice(playerA, "Grizzly Hot Dog Bears");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{2}{U}: Another", "Grizzly Hot Dog Bears");
        end();

        assertAbility(playerA, "Grizzly Hot Dog Bears", mage.abilities.keyword.FlyingAbility.getInstance(), true);
    }

    /** Nobody brought sheets, so everyone has three of all of them. */
    @Test
    public void testDealtSheets() {
        addCard(Zone.HAND, playerA, goblin);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 3);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, goblin);
        end();

        org.junit.Assert.assertEquals(3, Stickers.sheets(playerA.getId(), currentGame).size());
        org.junit.Assert.assertEquals(3, Stickers.sheets(playerB.getId(), currentGame).size());
    }

    /** A copy is of the card as it is printed, and what is stuck on that is not. */
    @Test
    public void testCopy() {
        ready(1);
        addCard(Zone.HAND, playerA, "Clone");
        addCard(Zone.BATTLEFIELD, playerA, "Island", 4);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, goblin);
        setChoice(playerA, "Minotaur");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Clone");
        setChoice(playerA, true);
        setChoice(playerA, "Minotaur Goblin");
        setChoice(playerA, "Hot Dog");
        end();

        assertPermanentCount(playerA, "Minotaur Goblin", 1);
        assertPermanentCount(playerA, "Hot Dog Goblin", 1);
    }

    /** What a sticker can go on, for player A. */
    private List<String> mine() {
        List<String> names = new ArrayList<>();
        for (Permanent permanent : currentGame.getBattlefield().getActivePermanents(StickerFilters.NONLAND, playerA.getId(), currentGame)) {
            names.add(permanent.getName());
        }
        return names;
    }

    /** Somebody else's creature under my control is still theirs. */
    @Test
    public void testOwnerCounts() {
        setStrictChooseMode(true);
        Stickers.bring(playerA.getId(), Arrays.asList(sheet));
        addCard(Zone.HAND, playerA, "Baaallerina");
        addCard(Zone.HAND, playerA, "Act of Treason");
        addCard(Zone.BATTLEFIELD, playerA, "Island", 4);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 3);
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Act of Treason", "Hill Giant");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Baaallerina");
        setChoice(playerA, "Baaallerina");
        setChoice(playerA, "Ancestral");
        setChoice(playerA, "Baaallerina Ancestral");
        end();

        assertPermanentCount(playerA, "Hill Giant", 1);
        assertPermanentCount(playerA, "Baaallerina Ancestral", 1);
        Assert.assertEquals(Arrays.asList("Baaallerina Ancestral"), mine());
    }

    /** And mine under theirs is still mine. Who controls it says where in its name the sticker goes. */
    @Test
    public void testOwnerCountsUnderAnother() {
        setStrictChooseMode(true);
        Stickers.bring(playerA.getId(), Arrays.asList(sheet));
        addCard(Zone.HAND, playerA, "Baaallerina");
        addCard(Zone.BATTLEFIELD, playerA, "Island", 4);
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.HAND, playerB, "Control Magic");
        addCard(Zone.BATTLEFIELD, playerB, "Island", 4);
        castSpell(2, PhaseStep.PRECOMBAT_MAIN, playerB, "Control Magic", "Hill Giant");
        castSpell(3, PhaseStep.PRECOMBAT_MAIN, playerA, "Baaallerina");
        setChoice(playerA, "Hill Giant");
        setChoice(playerA, "Ancestral");
        setChoice(playerB, "Hill Giant Ancestral");
        setStopAt(3, PhaseStep.BEGIN_COMBAT);
        execute();

        assertPermanentCount(playerB, "Hill Giant Ancestral", 1);
    }

    /** What is taken back is taken back whole. */
    @Test
    public void testRollBack() {
        ready(1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, goblin);
        setChoice(playerA, "Minotaur");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        rollbackTurns(1, PhaseStep.BEGIN_COMBAT, playerA, 0);
        rollbackAfterActionsStart();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, goblin);
        setChoice(playerA, "Minotaur");
        rollbackAfterActionsEnd();
        setStopAt(1, PhaseStep.END_TURN);
        execute();

        assertPermanentCount(playerA, "Minotaur Goblin", 1);
        org.junit.Assert.assertEquals(1, Stickers.all(convoke.stickers.StickerKind.NAME, currentGame).size());
    }

    /** A token copy is owned by who made it, so it gets a sticker of its own, and its mana. */
    @Test
    public void testTokenCopy() {
        ready(1);
        addCard(Zone.HAND, playerA, "Twinflame");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, goblin);
        setChoice(playerA, "Minotaur");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Twinflame", "Minotaur Goblin");
        setChoice(playerA, "Ancestral");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        // Four, less the two that Twinflame takes, and two for the token.
        checkManaPool("both", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "R", 4 - 2 + 2);
        end();

        assertPermanentCount(playerA, "Minotaur Goblin", 1);
        assertPermanentCount(playerA, "Ancestral Goblin", 1);
    }
}
