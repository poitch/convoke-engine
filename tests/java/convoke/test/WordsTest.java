package convoke.test;

import convoke.rules.ChangedWordsEffect;
import convoke.rules.Words;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import mage.ObjectColor;
import mage.abilities.Ability;
import mage.constants.Duration;
import mage.constants.PhaseStep;
import mage.constants.SubType;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.game.permanent.PermanentToken;
import mage.game.stack.Spell;
import mage.players.Player;
import org.junit.Assert;
import org.junit.Test;
import org.mage.test.player.TestPlayer;

/** Cards that change words in the text of others. */
public class WordsTest extends RichTestBase {

    private void change(String from, String to) {
        setChoice(playerA, from);
        setChoice(playerA, to);
    }

    private void change(String card, String target, String from, String to) {
        cast(card, target);
        change(from, to);
    }

    private void assertText(TestPlayer player, String name, String text) {
        Permanent permanent = permanent(player, name);
        Assert.assertTrue(permanent.getRules(currentGame).toString(), permanent.getRules(currentGame).toString().contains(text));
    }

    @Test
    public void testColorOfAFilter() {
        ready();
        addCard(Zone.HAND, playerA, "Sleight of Mind");
        addCard(Zone.BATTLEFIELD, playerA, "Bad Moon");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Walking Corpse");
        change("Sleight of Mind", "Bad Moon", "Black", "Green");
        // It lasts.
        stopAt(3, MAIN);

        assertPowerToughness(playerA, "Grizzly Bears", 3, 3);
        assertPowerToughness(playerA, "Walking Corpse", 2, 2);
        assertText(playerA, "Bad Moon", "Green creatures get +1/+1");
    }

    @Test
    public void testNoSuchWord() {
        ready();
        addCard(Zone.HAND, playerA, "Sleight of Mind");
        addCard(Zone.BATTLEFIELD, playerA, "Bad Moon");
        addCard(Zone.BATTLEFIELD, playerA, "Walking Corpse");
        change("Sleight of Mind", "Bad Moon", "Red", "Green");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Walking Corpse", 3, 3);
    }

    @Test
    public void testOneAfterAnother() {
        ready();
        addCard(Zone.HAND, playerA, "Sleight of Mind", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Bad Moon");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        change("Sleight of Mind", "Bad Moon", "Black", "Green");
        resolve();
        change("Sleight of Mind", "Bad Moon", "Green", "Red");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Grizzly Bears", 2, 2);
        assertPowerToughness(playerA, "Hill Giant", 4, 4);
    }

    @Test
    public void testLandwalk() {
        ready();
        addCard(Zone.HAND, playerA, "Magical Hack");
        addCard(Zone.BATTLEFIELD, playerA, "Bog Wraith");
        addCard(Zone.BATTLEFIELD, playerB, "Snow-Covered Forest");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        change("Magical Hack", "Bog Wraith", "Swamp", "Forest");
        attack(1, playerA, "Bog Wraith");
        stopAt(1, PhaseStep.DECLARE_BLOCKERS);

        assertText(playerA, "Bog Wraith", "orestwalk");
        Assert.assertFalse(permanent(playerB, "Hill Giant").canBlock(permanent(playerA, "Bog Wraith").getId(), currentGame));
    }

    @Test
    public void testLandwalkNoMore() {
        ready();
        addCard(Zone.HAND, playerA, "Magical Hack");
        addCard(Zone.BATTLEFIELD, playerA, "Bog Wraith");
        addCard(Zone.BATTLEFIELD, playerB, "Snow-Covered Swamp");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        change("Magical Hack", "Bog Wraith", "Swamp", "Forest");
        attack(1, playerA, "Bog Wraith");
        block(1, playerB, "Hill Giant", "Bog Wraith");
        stopAt(1, PhaseStep.DECLARE_BLOCKERS);

        Assert.assertEquals(1, permanent(playerB, "Hill Giant").getBlocking());
    }

    @Test
    public void testBasicLand() {
        setStrictChooseMode(true);
        addCard(Zone.HAND, playerA, "Magical Hack");
        addCard(Zone.HAND, playerA, "Raging Goblin");
        addCard(Zone.BATTLEFIELD, playerA, "Island");
        addCard(Zone.BATTLEFIELD, playerA, "Snow-Covered Swamp");
        change("Magical Hack", "Snow-Covered Swamp", "Swamp", "Mountain");
        resolve();
        cast("Raging Goblin");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Raging Goblin", 1);
        assertSubtype("Snow-Covered Swamp", SubType.MOUNTAIN);
        assertNotSubtype("Snow-Covered Swamp", SubType.SWAMP);
    }

    @Test
    public void testSpellOnTheStack() {
        ready();
        addCard(Zone.HAND, playerA, "Doom Blade");
        addCard(Zone.HAND, playerA, "Sleight of Mind");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        cast("Doom Blade", "Grizzly Bears");
        change("Sleight of Mind", "Doom Blade", "Black", "Green");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        // It is nongreen creatures now that can be destroyed.
        assertPermanentCount(playerB, "Grizzly Bears", 1);
        assertGraveyardCount(playerA, "Doom Blade", 1);
    }

    @Test
    public void testPermanentSpell() {
        ready();
        addCard(Zone.HAND, playerA, "Bad Moon");
        addCard(Zone.HAND, playerA, "Sleight of Mind");
        addCard(Zone.HAND, playerA, "Boomerang");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Walking Corpse");
        cast("Bad Moon");
        change("Sleight of Mind", "Bad Moon", "Black", "Green");
        resolve();
        checkPT("the enchantment keeps it", 1, MAIN, playerA, "Grizzly Bears", 3, 3);
        cast("Boomerang", "Bad Moon");
        resolve();
        cast("Bad Moon");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        // It is another object now.
        assertPowerToughness(playerA, "Grizzly Bears", 2, 2);
        assertPowerToughness(playerA, "Walking Corpse", 3, 3);
    }

    @Test
    public void testAuraFallsOff() {
        ready();
        addCard(Zone.HAND, playerA, "Spreading Algae");
        addCard(Zone.HAND, playerA, "Magical Hack");
        addCard(Zone.BATTLEFIELD, playerB, "Snow-Covered Swamp");
        cast("Spreading Algae", "Snow-Covered Swamp");
        resolve();
        change("Magical Hack", "Spreading Algae", "Swamp", "Island");
        resolve();
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Spreading Algae", 0);
        assertPermanentCount(playerB, "Snow-Covered Swamp", 1);
    }

    @Test
    public void testProtection() {
        ready();
        addCard(Zone.HAND, playerA, "Mind Bend");
        addCard(Zone.HAND, playerA, "Disfigure");
        addCard(Zone.HAND, playerA, "Flame Slash");
        addCard(Zone.BATTLEFIELD, playerB, "White Knight");
        // There is no other creature that either of the two could be cast at.
        checkPlayableAbility("a red spell can", 1, MAIN, playerA, "Cast Flame Slash", true);
        checkPlayableAbility("a black one cannot", 1, MAIN, playerA, "Cast Disfigure", false);
        change("Mind Bend", "White Knight", "Black", "Red");
        resolve();
        checkPlayableAbility("a red spell cannot", 1, MAIN, playerA, "Cast Flame Slash", false);
        cast("Disfigure", "White Knight");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "White Knight", 1);
    }

    @Test
    public void testCircleOfProtection() {
        ready();
        addCard(Zone.HAND, playerA, "Glamerdye");
        addCard(Zone.HAND, playerA, "Sleight of Mind");
        addCard(Zone.HAND, playerA, "Swamp");
        addCard(Zone.BATTLEFIELD, playerA, "Circle of Protection: Red");
        addCard(Zone.BATTLEFIELD, playerB, "Walking Corpse");
        change("Glamerdye", "Circle of Protection: Red", "Red", "Green");
        resolve();
        // Again, out of the graveyard.
        cast("Glamerdye with retrace", "Circle of Protection: Red");
        setChoice(playerA, "Swamp");
        change("Green", "Black");
        activateAbility(2, PhaseStep.DECLARE_ATTACKERS, playerA, "{1}: ");
        setChoice(playerA, "Walking Corpse");
        attack(2, playerB, "Walking Corpse");
        stopAt(2, PhaseStep.END_COMBAT);

        assertLife(playerA, 20);
        assertGraveyardCount(playerA, "Glamerdye", 1);
        assertGraveyardCount(playerA, "Swamp", 1);
    }

    @Test
    public void testCreatureTypes() {
        ready();
        addCard(Zone.HAND, playerA, "Artificial Evolution");
        addCard(Zone.BATTLEFIELD, playerA, "Goblin King");
        addCard(Zone.BATTLEFIELD, playerA, "Raging Goblin");
        addCard(Zone.BATTLEFIELD, playerA, "Llanowar Elves");
        change("Artificial Evolution", "Goblin King", "Goblin", "Elf");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Llanowar Elves", 2, 2);
        assertPowerToughness(playerA, "Raging Goblin", 1, 1);
        assertPowerToughness(playerA, "Goblin King", 2, 2);
        assertSubtype("Goblin King", SubType.ELF);
        assertNotSubtype("Goblin King", SubType.GOBLIN);
        assertText(playerA, "Goblin King", "Other Elves get +1/+1");
    }

    @Test
    public void testTokensOfAnotherType() {
        ready();
        addCard(Zone.HAND, playerA, "Dragon Fodder");
        addCard(Zone.HAND, playerA, "Artificial Evolution");
        cast("Dragon Fodder");
        change("Artificial Evolution", "Dragon Fodder", "Goblin", "Elf");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Elf Token", 2);
        assertSubtype("Elf Token", SubType.ELF);
        assertNotSubtype("Elf Token", SubType.GOBLIN);
    }

    @Test
    public void testCreatureSpellOfAnotherType() {
        ready();
        addCard(Zone.HAND, playerA, "Raging Goblin");
        addCard(Zone.HAND, playerA, "Artificial Evolution");
        addCard(Zone.BATTLEFIELD, playerA, "Elvish Archdruid");
        cast("Raging Goblin");
        change("Artificial Evolution", "Raging Goblin", "Goblin", "Elf");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Raging Goblin", 2, 2);
    }

    @Test
    public void testCrystalSpray() {
        ready();
        removeAllCardsFromHand(playerA);
        addCard(Zone.HAND, playerA, "Crystal Spray");
        addCard(Zone.BATTLEFIELD, playerA, "Bad Moon");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        change("Crystal Spray", "Bad Moon", "Black", "Green");
        checkPT("this turn", 1, PhaseStep.BEGIN_COMBAT, playerA, "Grizzly Bears", 3, 3);
        stopAt(2, PhaseStep.UPKEEP);

        assertPowerToughness(playerA, "Grizzly Bears", 2, 2);
        assertHandCount(playerA, 1);
    }

    @Test
    public void testWhimOfVolrathWithBuyback() {
        ready();
        addCard(Zone.HAND, playerA, "Whim of Volrath");
        addCard(Zone.BATTLEFIELD, playerA, "Bog Wraith");
        cast("Whim of Volrath", "Bog Wraith");
        setChoice(playerA, true);
        change("Swamp", "Forest");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertHandCount(playerA, "Whim of Volrath", 1);
        assertText(playerA, "Bog Wraith", "orestwalk");
    }

    @Test
    public void testTraitDoctoring() {
        ready();
        addCard(Zone.HAND, playerA, "Trait Doctoring");
        addCard(Zone.BATTLEFIELD, playerA, "Bog Wraith");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite");
        cast("Trait Doctoring", "Bog Wraith");
        change("Swamp", "Forest");
        setChoice(playerA, true);
        addTarget(playerA, "Memnite");
        attack(1, playerA, "Memnite");
        setChoice(playerA, true);
        addTarget(playerA, "Bog Wraith");
        change("Forest", "Island");
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertExileCount(playerA, "Trait Doctoring", 1);
        assertText(playerA, "Bog Wraith", "slandwalk");
    }

    @Test
    public void testSpectralShiftEntwined() {
        ready();
        addCard(Zone.HAND, playerA, "Spectral Shift");
        addCard(Zone.BATTLEFIELD, playerA, "Bad Moon");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Bog Wraith");
        cast("Spectral Shift", "mode=1Bog Wraith^mode=2Bad Moon");
        setChoice(playerA, true);
        change("Swamp", "Forest");
        change("Black", "Green");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertText(playerA, "Bog Wraith", "orestwalk");
        assertPowerToughness(playerA, "Grizzly Bears", 3, 3);
    }

    @Test
    public void testAlterRealityTwice() {
        ready();
        addCard(Zone.HAND, playerA, "Alter Reality");
        addCard(Zone.BATTLEFIELD, playerA, "Bad Moon");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        change("Alter Reality", "Bad Moon", "Black", "Green");
        resolve();
        activateAbility(1, MAIN, playerA, "Flashback {1}{U}", "Bad Moon");
        change("Green", "Red");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Hill Giant", 4, 4);
        assertExileCount(playerA, "Alter Reality", 1);
    }

    @Test
    public void testBalduvianShaman() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Balduvian Shaman");
        addCard(Zone.BATTLEFIELD, playerA, "Circle of Protection: Red");
        activateAbility(1, MAIN, playerA, "{T}: Change", "Circle of Protection: Red");
        change("Red", "Black");
        setChoice(playerA, false);
        stopAt(3, PhaseStep.DRAW);

        // Its upkeep was not paid.
        assertGraveyardCount(playerA, "Circle of Protection: Red", 1);
    }

    @Test
    public void testBalduvianShamanPaid() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Balduvian Shaman");
        addCard(Zone.BATTLEFIELD, playerA, "Circle of Protection: Red");
        activateAbility(1, MAIN, playerA, "{T}: Change", "Circle of Protection: Red");
        change("Red", "Black");
        setChoice(playerA, true);
        checkPlayableAbility("only once", 3, MAIN, playerA, "{T}: Change the text", false);
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertText(playerA, "Circle of Protection: Red", "a black source");
    }

    @Test
    public void testSwirlTheMists() {
        ready();
        addCard(Zone.HAND, playerA, "Swirl the Mists");
        addCard(Zone.HAND, playerA, "Doom Blade");
        addCard(Zone.BATTLEFIELD, playerA, "Bad Moon");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Walking Corpse");
        cast("Swirl the Mists");
        setChoice(playerA, "Green");
        resolve();
        checkPT("green creatures", 1, MAIN, playerA, "Grizzly Bears", 3, 3);
        // "Destroy target nongreen creature."
        cast("Doom Blade", "Walking Corpse");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Walking Corpse", 1);
    }

    @Test
    public void testSwirlTheMistsLeaves() {
        ready();
        addCard(Zone.HAND, playerA, "Swirl the Mists");
        addCard(Zone.HAND, playerA, "Disenchant");
        addCard(Zone.BATTLEFIELD, playerA, "Bad Moon");
        addCard(Zone.BATTLEFIELD, playerA, "Walking Corpse");
        cast("Swirl the Mists");
        setChoice(playerA, "Green");
        resolve();
        checkPT("not green", 1, MAIN, playerA, "Walking Corpse", 2, 2);
        cast("Disenchant", "Swirl the Mists");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Walking Corpse", 3, 3);
    }

    @Test
    public void testFilterThatKarmasShare() {
        ready();
        addCard(Zone.HAND, playerA, "Magical Hack");
        addCard(Zone.BATTLEFIELD, playerA, "Karma", 2);
        addCard(Zone.BATTLEFIELD, playerB, "Snow-Covered Swamp", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Snow-Covered Forest", 3);
        setChoice(playerA, "At the beginning");
        change("Magical Hack", "Karma", "Swamp", "Forest");
        setChoice(playerA, "At the beginning");
        stopAt(2, PhaseStep.DRAW);

        // One counts Forests now, and the other still Swamps.
        assertLife(playerB, 20 - 3 - 1);
        // In its upkeep nothing was changed yet: eight Swamps, twice.
        assertLife(playerA, 20 - 8 - 8);
    }

    /** This filter is a constant that nothing is added to. The card is played from our definition of it. */
    @Test
    public void testFilterThatIsMadeWhole() {
        ready();
        addCard(Zone.HAND, playerA, "Artificial Evolution");
        addCard(Zone.BATTLEFIELD, playerA, "Nissa Revane");
        addCard(Zone.BATTLEFIELD, playerA, "Llanowar Elves", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Raging Goblin", 3);
        change("Artificial Evolution", "Nissa Revane", "Elf", "Goblin");
        resolve();
        activateAbility(1, MAIN, playerA, "+1: You gain");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertLife(playerA, 20 + 2 * 3);
    }

    @Test
    public void testTokenOfItsOwnCode() {
        ready();
        addCard(Zone.HAND, playerA, "Syphon Flesh");
        addCard(Zone.HAND, playerA, "Sleight of Mind");
        addCard(Zone.HAND, playerA, "Artificial Evolution");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        cast("Syphon Flesh");
        cast("Sleight of Mind", "Syphon Flesh");
        cast("Artificial Evolution", "Syphon Flesh");
        change("Zombie", "Elf");
        change("Black", "Green");
        setChoice(playerB, "Memnite");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Elf Token", 1);
        assertColor(playerA, "Elf Token", "G", true);
        assertColor(playerA, "Elf Token", "B", false);
    }

    /** A copy of a creature spell becomes a token, and that is still what was changed. */
    @Test
    public void testCopiedSpell() {
        ready();
        addCard(Zone.HAND, playerA, "White Knight");
        addCard(Zone.HAND, playerA, "Double Major");
        cast("White Knight");
        cast("Double Major", "White Knight");
        waitStackResolved(1, MAIN, true);
        runCode("change the copy", 1, MAIN, playerA, (info, player, game) -> {
            Assert.assertTrue(game.getStack().getFirst().isCopy());
            Assert.assertTrue(ChangedWordsEffect.change(game.getStack().getFirst().getId(), Words.everyColor(ObjectColor.RED),
                    Duration.EndOfGame, anyAbility(game), game));
        });
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        List<String> texts = new ArrayList<>();
        for (Permanent permanent : currentGame.getBattlefield().getAllActivePermanents(playerA.getId())) {
            if (permanent.getName().equals("White Knight")) {
                texts.add((permanent instanceof PermanentToken) + " " + permanent.getRules(currentGame));
            }
        }
        Collections.sort(texts);
        Assert.assertEquals(2, texts.size());
        Assert.assertTrue(texts.get(0), texts.get(0).contains("from black"));
        Assert.assertTrue(texts.get(1), texts.get(1).startsWith("true") && texts.get(1).contains("from red"));
    }

    /** Whichever of the two was changed, and whenever: a copy has the words that are printed. */
    private void copiedKnight(boolean changedFirst) {
        ready();
        addCard(Zone.HAND, playerA, "White Knight");
        addCard(Zone.HAND, playerA, "Double Major");
        addCard(Zone.HAND, playerA, "Sleight of Mind");
        cast("White Knight");
        if (changedFirst) {
            change("Sleight of Mind", "White Knight", "Black", "Red");
            waitStackResolved(1, MAIN, true);
        }
        cast("Double Major", "White Knight");
        waitStackResolved(1, MAIN, true);
        if (!changedFirst) {
            runCode("change the first", 1, MAIN, playerA, (info, player, game) -> {
                Assert.assertFalse(game.getStack().getLast().isCopy());
                Assert.assertTrue(ChangedWordsEffect.change(game.getStack().getLast().getId(), Words.everyColor(ObjectColor.RED),
                        Duration.EndOfGame, anyAbility(game), game));
            });
        }
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        for (Permanent permanent : currentGame.getBattlefield().getAllActivePermanents(playerA.getId())) {
            if (permanent.getName().equals("White Knight")) {
                String text = permanent.getRules(currentGame).toString();
                Assert.assertTrue(text, text.contains(permanent instanceof PermanentToken ? "from black" : "from red"));
            }
        }
        assertPermanentCount(playerA, "White Knight", 2);
    }

    @Test
    public void testCopyOfAChangedSpell() {
        copiedKnight(true);
    }

    @Test
    public void testChangedAfterItWasCopied() {
        copiedKnight(false);
    }

    /** The copy of a spell is changed for the turn, and so is what it becomes. A copy of that is not. */
    @Test
    public void testCopiedSpellThisTurn() {
        ready();
        addCard(Zone.HAND, playerA, "White Knight");
        addCard(Zone.HAND, playerA, "Double Major");
        addCard(Zone.HAND, playerA, "Cackling Counterpart");
        cast("White Knight");
        cast("Double Major", "White Knight");
        waitStackResolved(1, MAIN, true);
        runCode("change the copy", 1, MAIN, playerA, (info, player, game) ->
                Assert.assertTrue(ChangedWordsEffect.change(game.getStack().getFirst().getId(), Words.everyColor(ObjectColor.RED),
                        Duration.EndOfTurn, anyAbility(game), game)));
        waitStackResolved(1, MAIN, true);
        cast("Cackling Counterpart", "White Knight");
        waitStackResolved(1, MAIN, true);
        runCode("this turn", 1, MAIN, playerA, (info, player, game) -> Assert.assertEquals(1, knights(player, "from red", game)));
        stopAt(2, PhaseStep.UPKEEP);

        Assert.assertEquals(0, knights(playerA, "from red", currentGame));
        Assert.assertEquals(3, knights(playerA, "from black", currentGame));
    }

    private static int knights(Player player, String text, Game game) {
        int found = 0;
        for (Permanent permanent : game.getBattlefield().getAllActivePermanents(player.getId())) {
            found += permanent.getName().equals("White Knight") && permanent.getRules(game).toString().contains(text) ? 1 : 0;
        }
        return found;
    }

    /** "Destroy target nonblack creature" destroys nongreen ones now, and its copy nonblack ones. */
    @Test
    public void testCopyOfAChangedInstant() {
        ready();
        addCard(Zone.HAND, playerA, "Doom Blade");
        addCard(Zone.HAND, playerA, "Sleight of Mind");
        addCard(Zone.HAND, playerA, "Twincast");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        cast("Doom Blade", "Hill Giant");
        change("Sleight of Mind", "Doom Blade", "Black", "Green");
        waitStackResolved(1, MAIN, true);
        cast("Twincast", "Doom Blade");
        setChoice(playerA, true);
        addTarget(playerA, "Grizzly Bears");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Hill Giant", 1);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
    }

    /** The copy has the targets that the spell has by then, not those it had when its words were changed. */
    @Test
    public void testCopyOfAChangedInstantWithAnotherTarget() {
        ready();
        addCard(Zone.HAND, playerA, "Doom Blade");
        addCard(Zone.HAND, playerA, "Sleight of Mind");
        addCard(Zone.HAND, playerA, "Redirect");
        addCard(Zone.HAND, playerA, "Twincast");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        cast("Doom Blade", "Hill Giant");
        change("Sleight of Mind", "Doom Blade", "Black", "Green");
        waitStackResolved(1, MAIN, true);
        cast("Redirect", "Doom Blade");
        setChoice(playerA, true);
        addTarget(playerA, "Memnite");
        waitStackResolved(1, MAIN, true);
        cast("Twincast", "Doom Blade");
        setChoice(playerA, false);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerB, "Hill Giant", 1);
        assertGraveyardCount(playerB, "Memnite", 1);
    }

    /** Back in the hand it has the words that are printed, and is cast with those. */
    @Test
    public void testCastAgain() {
        ready();
        addCard(Zone.HAND, playerA, "Doom Blade", 1);
        addCard(Zone.HAND, playerA, "Sleight of Mind");
        addCard(Zone.HAND, playerA, "Remand");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        cast("Doom Blade", "Grizzly Bears");
        change("Sleight of Mind", "Doom Blade", "Black", "Green");
        waitStackResolved(1, MAIN, true);
        cast("Remand", "Doom Blade");
        resolve();
        cast("Doom Blade", "Grizzly Bears");
        runCode("what it says", 1, MAIN, playerA, (info, player, game) -> {
            String text = ((Spell) game.getStack().getFirst()).getRules(game).toString();
            Assert.assertTrue(text, text.contains("nonblack"));
        });
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Grizzly Bears", 1);
    }

    /** What Swirl the Mists did to a spell it does again when that is cast again. */
    @Test
    public void testSwirlTheMistsAgain() {
        ready();
        addCard(Zone.BATTLEFIELD, playerB, "Walking Corpse");
        addCard(Zone.HAND, playerA, "Swirl the Mists");
        addCard(Zone.HAND, playerA, "Doom Blade");
        addCard(Zone.HAND, playerA, "Remand");
        cast("Swirl the Mists");
        setChoice(playerA, "Green");
        resolve();
        cast("Doom Blade", "Walking Corpse");
        cast("Remand", "Doom Blade");
        resolve();
        checkPermanentCount("not yet", 1, MAIN, playerA, playerB, "Walking Corpse", 1);
        cast("Doom Blade");
        addTarget(playerA, "Walking Corpse");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Walking Corpse", 1);
    }

    /** What it was the last time does not come back with a copy: that is kicked, as the spell is now. */
    @Test
    public void testCopyOfASpellCastAgain() {
        ready();
        addCard(Zone.HAND, playerA, "Agonizing Demise");
        addCard(Zone.HAND, playerA, "Sleight of Mind");
        addCard(Zone.HAND, playerA, "Remand");
        addCard(Zone.HAND, playerA, "Twincast");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        cast("Agonizing Demise", "Hill Giant");
        setChoice(playerA, false); // kicked
        change("Sleight of Mind", "Agonizing Demise", "Black", "Green");
        waitStackResolved(1, MAIN, true);
        cast("Remand", "Agonizing Demise");
        resolve();
        cast("Agonizing Demise", "Hill Giant");
        setChoice(playerA, true); // kicked
        cast("Twincast", "Agonizing Demise");
        setChoice(playerA, true); // another target
        addTarget(playerA, "Grizzly Bears");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, 2);
        assertLife(playerB, 20 - 3 - 2);
    }

    /** The Zombies of Syphon Flesh are made where its effect says so. Its copy still makes Zombies. */
    @Test
    public void testCopyWithATokenOfItsOwnCode() {
        ready();
        addCard(Zone.HAND, playerA, "Syphon Flesh");
        addCard(Zone.HAND, playerA, "Artificial Evolution");
        addCard(Zone.HAND, playerA, "Twincast");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite", 2);
        cast("Syphon Flesh");
        change("Artificial Evolution", "Syphon Flesh", "Zombie", "Elf");
        waitStackResolved(1, MAIN, true);
        cast("Twincast", "Syphon Flesh");
        setChoice(playerB, "Memnite", 2);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Zombie Token", 1);
        assertPermanentCount(playerA, "Elf Token", 1);
    }

    /** The newest one counts for a spell, and for its copy. */
    @Test
    public void testTwoOfSwirlTheMists() {
        ready();
        addCard(Zone.HAND, playerA, "Swirl the Mists", 2);
        addCard(Zone.HAND, playerA, "Doom Blade");
        addCard(Zone.HAND, playerA, "Twincast");
        addCard(Zone.BATTLEFIELD, playerB, "Walking Corpse");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        cast("Swirl the Mists");
        setChoice(playerA, "Green");
        resolve();
        cast("Swirl the Mists");
        setChoice(playerA, "Red");
        resolve();
        // "Destroy target nonred creature."
        cast("Doom Blade");
        addTarget(playerA, "Walking Corpse");
        cast("Twincast", "Doom Blade");
        setChoice(playerA, true);
        addTarget(playerA, "Grizzly Bears");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Walking Corpse", 1);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
        assertPermanentCount(playerB, "Hill Giant", 1);
    }

    /** What is spliced onto a spell is changed as well. */
    @Test
    public void testSwirlTheMistsAndSplice() {
        ready();
        addCard(Zone.HAND, playerA, "Swirl the Mists");
        addCard(Zone.HAND, playerA, "Horobi's Whisper");
        addCard(Zone.HAND, playerA, "Reach Through Mists");
        addCard(Zone.GRAVEYARD, playerA, "Memnite", 4);
        addCard(Zone.BATTLEFIELD, playerB, "Walking Corpse");
        cast("Swirl the Mists");
        setChoice(playerA, "Green");
        resolve();
        cast("Reach Through Mists");
        setChoice(playerA, true); // splice
        addTarget(playerA, "Horobi's Whisper");
        setChoice(playerA, "Memnite", 4);
        addTarget(playerA, "Walking Corpse");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Walking Corpse", 1);
        assertHandCount(playerA, "Horobi's Whisper", 1);
    }

    /** One door is cast, and the Room that enters has its words. */
    @Test
    public void testRoom() {
        ready();
        addCard(Zone.HAND, playerA, "Unholy Annex // Ritual Chamber");
        addCard(Zone.HAND, playerA, "Artificial Evolution");
        addCard(Zone.BATTLEFIELD, playerA, "Llanowar Elves");
        cast("Unholy Annex");
        change("Artificial Evolution", "Unholy Annex", "Demon", "Elf");
        stopAt(2, PhaseStep.UPKEEP);

        assertLife(playerA, 20 + 2);
        assertLife(playerB, 20 - 2);
    }

    /** Both halves of a fused spell are changed. */
    @Test
    public void testFused() {
        ready();
        addCard(Zone.HAND, playerA, "Alive // Well");
        addCard(Zone.HAND, playerA, "Artificial Evolution");
        cast("fused Alive // Well");
        change("Artificial Evolution", "Alive // Well", "Centaur", "Elf");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Elf Token", 1);
        assertLife(playerA, 20 + 2);
    }

    /** "If you control an Island": the code of what was spliced looks into what all of its kind share. */
    @Test
    public void testSpliced() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "Island", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Memnite");
        addCard(Zone.HAND, playerA, "Reach Through Mists");
        addCard(Zone.HAND, playerA, "Roar of Jukai");
        addCard(Zone.HAND, playerA, "Magical Hack");
        addCard(Zone.BATTLEFIELD, playerB, "Ornithopter");
        attack(1, playerA, "Memnite");
        block(1, playerB, "Ornithopter", "Memnite");
        castSpell(1, PhaseStep.DECLARE_BLOCKERS, playerA, "Reach Through Mists");
        setChoice(playerA, true); // splice
        addTarget(playerA, "Roar of Jukai");
        addTarget(playerA, playerB); // gains the life
        castSpell(1, PhaseStep.DECLARE_BLOCKERS, playerA, "Magical Hack", "Reach Through Mists", "Reach Through Mists");
        change("Forest", "Island");
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertLife(playerB, 20 + 5);
        assertPowerToughness(playerA, "Memnite", 1 + 2, 1 + 2);
    }

    /** Something that did it. */
    private static Ability anyAbility(Game game) {
        return game.getBattlefield().getAllActivePermanents().get(0).getAbilities(game).get(0);
    }

    /** Ertai's Meddling makes it a copy of the original, which destroys green creatures as it says on the card. */
    private void meddled(boolean swirl) {
        ready();
        addCard(Zone.HAND, playerA, swirl ? "Swirl the Mists" : "Sleight of Mind");
        addCard(Zone.HAND, playerA, "Perish");
        addCard(Zone.HAND, playerA, "Ertai's Meddling");
        addCard(Zone.HAND, playerA, "Disenchant");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        if (swirl) {
            cast("Swirl the Mists");
            setChoice(playerA, "Red");
            resolve();
            cast("Perish");
        } else {
            cast("Perish");
            change("Sleight of Mind", "Perish", "Green", "Red");
            waitStackResolved(1, MAIN, true);
        }
        cast("Ertai's Meddling", "Perish");
        setChoice(playerA, "X=1");
        resolve();
        checkExileCount("not yet", 1, MAIN, playerA, "Perish", 1);
        if (swirl) {
            cast("Disenchant", "Swirl the Mists");
        }
        stopAt(3, MAIN);

        assertGraveyardCount(playerA, "Perish", 1);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
        assertPermanentCount(playerB, "Hill Giant", 1);
    }

    @Test
    public void testErtaisMeddlingWithAChangedSpell() {
        meddled(false);
    }

    @Test
    public void testErtaisMeddlingAfterSwirlTheMists() {
        meddled(true);
    }

    /** It comes onto the stack without being cast, and has the words that all spells have. */
    @Test
    public void testErtaisMeddlingUnderSwirlTheMists() {
        ready();
        addCard(Zone.HAND, playerA, "Swirl the Mists");
        addCard(Zone.HAND, playerA, "Perish");
        addCard(Zone.HAND, playerA, "Ertai's Meddling");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        cast("Perish");
        cast("Ertai's Meddling", "Perish");
        setChoice(playerA, "X=1");
        resolve();
        cast("Swirl the Mists");
        setChoice(playerA, "Red");
        stopAt(3, MAIN);

        assertGraveyardCount(playerB, "Hill Giant", 1);
        assertPermanentCount(playerB, "Grizzly Bears", 1);
    }

    /** The copy is made when Swirl the Mists is gone, and destroys green creatures. */
    @Test
    public void testCopyAfterSwirlTheMists() {
        ready();
        addCard(Zone.HAND, playerA, "Swirl the Mists");
        addCard(Zone.HAND, playerA, "Perish");
        addCard(Zone.HAND, playerA, "Disenchant");
        addCard(Zone.HAND, playerA, "Twincast");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        cast("Swirl the Mists");
        setChoice(playerA, "Red");
        resolve();
        cast("Perish");
        cast("Disenchant", "Swirl the Mists");
        waitStackResolved(1, MAIN, true);
        cast("Twincast", "Perish");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Hill Giant", 1);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
    }

    /** The copy of "destroy target nongreen creature" says the same, so it can have another black creature as its target. */
    @Test
    public void testCopyUnderSwirlTheMists() {
        ready();
        addCard(Zone.HAND, playerA, "Swirl the Mists");
        addCard(Zone.HAND, playerA, "Doom Blade");
        addCard(Zone.HAND, playerA, "Twincast");
        addCard(Zone.BATTLEFIELD, playerB, "Walking Corpse");
        addCard(Zone.BATTLEFIELD, playerB, "Bog Wraith");
        cast("Swirl the Mists");
        setChoice(playerA, "Green");
        resolve();
        cast("Doom Blade", "Walking Corpse");
        cast("Twincast", "Doom Blade");
        setChoice(playerA, true);
        addTarget(playerA, "Bog Wraith");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Walking Corpse", 1);
        assertGraveyardCount(playerB, "Bog Wraith", 1);
    }

    /** Whoever takes something back has the game as it was before, and in that a spell is still one that was cast. */
    @Test
    public void testSwirlTheMistsAfterTakingBack() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Leyline of Anticipation");
        addCard(Zone.HAND, playerA, "Swirl the Mists");
        addCard(Zone.HAND, playerA, "Perish");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        cast("Perish");
        runCode("take back", 1, MAIN, playerA, (info, player, game) -> game.restoreState(game.bookmarkState(), "nothing"));
        cast("Swirl the Mists");
        setChoice(playerA, "Red");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Hill Giant", 1);
        assertPermanentCount(playerB, "Grizzly Bears", 1);
    }

    /** It says "red" when it goes, and again when it comes back. */
    @Test
    public void testErtaisMeddlingWhileSwirlTheMistsStays() {
        ready();
        addCard(Zone.HAND, playerA, "Swirl the Mists");
        addCard(Zone.HAND, playerA, "Perish");
        addCard(Zone.HAND, playerA, "Ertai's Meddling");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        cast("Swirl the Mists");
        setChoice(playerA, "Red");
        resolve();
        cast("Perish");
        cast("Ertai's Meddling", "Perish");
        setChoice(playerA, "X=1");
        stopAt(3, MAIN);

        assertGraveyardCount(playerB, "Hill Giant", 1);
        assertPermanentCount(playerB, "Grizzly Bears", 1);
    }

    private void swirled(String color, String... cards) {
        ready();
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.HAND, playerA, "Swirl the Mists");
        addCard(Zone.HAND, playerA, "Twincast");
        for (String card : cards) {
            addCard(Zone.HAND, playerA, card);
        }
        cast("Swirl the Mists");
        setChoice(playerA, color);
        resolve();
    }

    /** What was decided as the spell was cast holds for the copy as well: X here. */
    @Test
    public void testCopyUnderSwirlTheMistsHasX() {
        swirled("Red", "Blaze");
        castSpell(1, MAIN, playerA, "Blaze", playerB);
        setChoice(playerA, "X=5");
        cast("Twincast", "Blaze");
        setChoice(playerA, false);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertLife(playerB, 10);
    }

    /** With the kicker it has a second target. */
    @Test
    public void testCopyUnderSwirlTheMistsIsKicked() {
        swirled("Red", "Jilt");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        addCard(Zone.BATTLEFIELD, playerB, "Ornithopter");
        cast("Jilt");
        setChoice(playerA, true);
        addTarget(playerA, "Memnite");
        addTarget(playerA, "Grizzly Bears");
        cast("Twincast", "Jilt");
        setChoice(playerA, true);
        addTarget(playerA, "Hill Giant");
        setChoice(playerA, true);
        addTarget(playerA, "Ornithopter");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertHandCount(playerB, "Memnite", 1);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
        assertHandCount(playerB, "Hill Giant", 1);
        assertGraveyardCount(playerB, "Ornithopter", 1);
    }

    /** A mode that was chosen twice is there twice. */
    @Test
    public void testCopyUnderSwirlTheMistsHasTheModes() {
        swirled("Red", "Mystic Confluence");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        skipInitShuffling();
        addCard(Zone.LIBRARY, playerA, "Forest", 20);
        cast("Mystic Confluence");
        setModeChoice(playerA, "2");
        setModeChoice(playerA, "3");
        setModeChoice(playerA, "3");
        addTarget(playerA, "Hill Giant");
        cast("Twincast", "Mystic Confluence");
        setChoice(playerA, true);
        addTarget(playerA, "Grizzly Bears");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertHandCount(playerB, 2);
        assertHandCount(playerA, "Forest", 4);
    }

    /** "Destroy target green permanent", and the copy says "blue" as Swirl the Mists is gone. */
    @Test
    public void testCopyOfAModeAfterSwirlTheMists() {
        swirled("Green", "Red Elemental Blast", "Disenchant");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Coral Merfolk");
        cast("Red Elemental Blast", "Grizzly Bears");
        setModeChoice(playerA, "2");
        cast("Disenchant", "Swirl the Mists");
        waitStackResolved(1, MAIN, true);
        cast("Twincast", "Red Elemental Blast");
        setChoice(playerA, true);
        addTarget(playerA, "Coral Merfolk");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Grizzly Bears", 1);
        assertGraveyardCount(playerB, "Coral Merfolk", 1);
    }

    /** One copy each upkeep, and none of them has epic. */
    @Test
    public void testEpicUnderSwirlTheMists() {
        swirled("Red", "Enduring Ideal");
        skipInitShuffling();
        addCard(Zone.LIBRARY, playerA, "Glorious Anthem", 10);
        cast("Enduring Ideal");
        for (int i = 0; i < 4; i++) {
            addTarget(playerA, "Glorious Anthem");
        }
        stopAt(7, MAIN);

        assertPermanentCount(playerA, "Glorious Anthem", 1 + 3);
    }

    /** The kicker lets it destroy anything, and so does the copy. */
    @Test
    public void testCopyUnderSwirlTheMistsWithTargetsOfAKicker() {
        swirled("Red", "Bloodchief's Thirst");
        addCard(Zone.BATTLEFIELD, playerB, "Craw Wurm");
        cast("Bloodchief's Thirst");
        setChoice(playerA, true);
        addTarget(playerA, "Hill Giant");
        cast("Twincast", "Bloodchief's Thirst");
        setChoice(playerA, true);
        addTarget(playerA, "Craw Wurm");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Hill Giant", 1);
        assertGraveyardCount(playerB, "Craw Wurm", 1);
    }

    /** A mode that was chosen twice makes white Knights both times once the words are as they were. */
    @Test
    public void testCopyOfAModeChosenTwiceAfterSwirlTheMists() {
        swirled("Green", "Righteous Confluence", "Disenchant");
        cast("Righteous Confluence");
        setModeChoice(playerA, "1");
        setModeChoice(playerA, "1");
        setModeChoice(playerA, "3");
        cast("Disenchant", "Swirl the Mists");
        waitStackResolved(1, MAIN, true);
        cast("Twincast", "Righteous Confluence");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertLife(playerA, 30);
        int white = 0;
        int green = 0;
        for (Permanent permanent : currentGame.getBattlefield().getAllActivePermanents(playerA.getId())) {
            if (permanent.getName().equals("Knight Token")) {
                white += permanent.getColor(currentGame).isWhite() ? 1 : 0;
                green += permanent.getColor(currentGame).isGreen() ? 1 : 0;
            }
        }
        Assert.assertEquals("of the copy", 2, white);
        Assert.assertEquals("of the spell", 2, green);
    }

    /** The cost says which creature it was, and the copy deals as much. */
    @Test
    public void testCopyUnderSwirlTheMistsKnowsTheCost() {
        swirled("Red", "Monstrous Emergence");
        addCard(Zone.BATTLEFIELD, playerA, "Air Elemental");
        addCard(Zone.BATTLEFIELD, playerB, "Gray Ogre");
        cast("Monstrous Emergence", "Hill Giant");
        setChoice(playerA, "Air Elemental");
        cast("Twincast", "Monstrous Emergence");
        setChoice(playerA, true);
        addTarget(playerA, "Gray Ogre");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Hill Giant", 1);
        assertGraveyardCount(playerB, "Gray Ogre", 1);
    }

    /** The type was chosen as it was cast, and nobody is asked for it again. */
    @Test
    public void testCopyUnderSwirlTheMistsHasTheType() {
        swirled("Red", "Selective Snare");
        addCard(Zone.BATTLEFIELD, playerB, "Stone Giant");
        cast("Selective Snare");
        setChoice(playerA, "X=1");
        setChoice(playerA, "Giant");
        addTarget(playerA, "Hill Giant");
        cast("Twincast", "Selective Snare");
        setChoice(playerA, true);
        addTarget(playerA, "Stone Giant");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertHandCount(playerB, "Hill Giant", 1);
        assertHandCount(playerB, "Stone Giant", 1);
    }

    /** The copy of a copy can destroy what is red once Swirl the Mists is gone. */
    @Test
    public void testCopyOfACopyAfterSwirlTheMists() {
        swirled("Red", "Dregs of Sorrow", "Disenchant", "Reverberate");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        cast("Dregs of Sorrow");
        setChoice(playerA, "X=1");
        addTarget(playerA, "Grizzly Bears");
        cast("Twincast", "Dregs of Sorrow");
        setChoice(playerA, false);
        waitStackResolved(1, MAIN, true);
        cast("Disenchant", "Swirl the Mists");
        waitStackResolved(1, MAIN, true);
        cast("Reverberate", "Dregs of Sorrow");
        setChoice(playerA, true);
        addTarget(playerA, "Hill Giant");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Hill Giant", 1);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
    }

    /** Without the kicker the copy can target no more than the spell could. */
    @Test
    public void testCopyUnderSwirlTheMistsWithoutAKicker() {
        swirled("Red", "Bloodchief's Thirst");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        addCard(Zone.BATTLEFIELD, playerB, "Ornithopter");
        cast("Bloodchief's Thirst");
        setChoice(playerA, false);
        addTarget(playerA, "Memnite");
        cast("Twincast", "Bloodchief's Thirst");
        setChoice(playerA, false);
        waitStackResolved(1, MAIN, true);
        runCode("of the copy", 1, MAIN, playerA, (info, player, game) -> {
            Spell copy = (Spell) game.getStack().getFirst();
            Assert.assertTrue(copy.isCopy());
            List<String> names = new ArrayList<>();
            copy.getSpellAbility().getTargets().get(0).possibleTargets(player.getId(), copy.getSpellAbility(), game)
                    .forEach(id -> names.add(game.getPermanent(id).getName()));
            Assert.assertEquals("besides Memnite", "[Ornithopter]", names.toString());
        });
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Memnite", 1);
    }

    /** The spell has the target that it had, and what left and came back is another creature. */
    @Test
    public void testErtaisMeddlingAndATargetThatCameBack() {
        swirled("Red", "Shock", "Ertai's Meddling", "Cloudshift");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        cast("Shock", "Grizzly Bears");
        cast("Ertai's Meddling", "Shock");
        setChoice(playerA, "X=1");
        resolve();
        cast("Cloudshift", "Grizzly Bears");
        stopAt(3, MAIN);

        assertGraveyardCount(playerA, "Shock", 1);
        assertPermanentCount(playerA, "Grizzly Bears", 1);
    }
}
