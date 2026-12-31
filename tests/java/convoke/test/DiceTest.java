package convoke.test;

import mage.abilities.Ability;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.PhaseStep;
import mage.constants.PlanarDieRollResult;
import mage.constants.SubType;
import mage.constants.Zone;
import mage.counters.CounterType;
import org.junit.Assert;
import org.junit.Test;
import org.mage.test.player.TestPlayer;

/** The cards that change what a die came to, and those that count dice. Neverwinter Hydra rolls X of them. */
public class DiceTest extends RichTestBase {

    private void roll(int... results) {
        addCard(Zone.HAND, playerA, "Neverwinter Hydra");
        castSpell(1, MAIN, playerA, "Neverwinter Hydra");
        setChoiceAmount(playerA, results.length);
        for (int result : results) {
            setDieRollResult(playerA, result);
        }
    }

    private void assertHydra(int total) {
        assertCounterCount(playerA, "Neverwinter Hydra", CounterType.P1P1, total);
    }

    /** The card that had the die rolled gets the result with everything that is added to it. */
    @Test
    public void testModifierReachesWhatRolled() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Squirrel-Powered Scheme");
        roll(3, 1);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertHydra(3 + 2 + 1 + 2);
    }

    @Test
    public void testNightShift() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Night Shift of the Living Dead");
        roll(5, 5);
        setChoice(playerA, true);
        setChoice(playerA, true); // increase it
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertHydra(6 + 5);
        assertLife(playerA, 19);
        assertPermanentCount(playerA, "Zombie Employee Token", 1);
    }

    @Test
    public void testXenosquirrels() {
        ready();
        addCard(Zone.HAND, playerA, "Xenosquirrels");
        cast("Xenosquirrels");
        resolve();
        roll(4, 2, 1);
        setChoice(playerA, true);
        setChoice(playerA, false); // decrease it
        setChoice(playerA, false);
        setChoice(playerA, false);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertHydra(3 + 2 + 1);
        assertPowerToughness(playerA, "Xenosquirrels", 1, 1);
    }

    @Test
    public void testSquirrelWhacker() {
        ready();
        addCard(Zone.HAND, playerA, "Vedalken Squirrel-Whacker");
        cast("Vedalken Squirrel-Whacker");
        setDieRollResult(playerA, 4);
        setDieRollResult(playerA, 1);
        resolve();
        roll(2, 6);
        setChoice(playerA, true);
        setChoice(playerA, "Die 2: 6");
        setChoice(playerA, false); // not with its power
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertHydra(2 + 1);
        assertPowerToughness(playerA, "Vedalken Squirrel-Whacker", 4, 6);
    }

    /** Another object, with results of its own. */
    @Test
    public void testSquirrelWhackerComesBack() {
        ready();
        addCard(Zone.HAND, playerA, "Vedalken Squirrel-Whacker");
        addCard(Zone.HAND, playerA, "Cloudshift");
        cast("Vedalken Squirrel-Whacker");
        setDieRollResult(playerA, 4);
        setDieRollResult(playerA, 5);
        resolve();
        cast("Cloudshift", "Vedalken Squirrel-Whacker");
        setDieRollResult(playerA, 2);
        setDieRollResult(playerA, 3);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Vedalken Squirrel-Whacker", 2, 3);
    }

    @Test
    public void testBamboozlingBeeble() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Bamboozling Beeble");
        activateAbility(1, MAIN, playerA, "{1}, {T}: ", playerA);
        resolve();
        roll(2);
        setDieRollResult(playerA, 5);
        setChoice(playerA, "2");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertHydra(5);
    }

    @Test
    public void testCentaurOfAttention() {
        ready();
        addCard(Zone.HAND, playerA, "Centaur of Attention");
        cast("Centaur of Attention");
        for (int result : new int[]{6, 3, 6, 2, 1}) {
            setDieRollResult(playerA, result);
        }
        resolve();
        checkPT("two of a kind", 1, MAIN, playerA, "Centaur of Attention", 5, 5);

        setChoice(playerA, "Stored result 2: 3");
        setChoice(playerA, "Stored result 3: 2");
        setChoice(playerA, TestPlayer.CHOICE_SKIP);
        setDieRollResult(playerA, 6);
        setDieRollResult(playerA, 6);
        stopAt(1, PhaseStep.DECLARE_ATTACKERS);

        assertPowerToughness(playerA, "Centaur of Attention", 3 + 4, 3 + 4);
    }

    /** It is a creature no more until it is crewed, and dies of the die. */
    @Test
    public void testCaptainRexNebula() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Captain Rex Nebula");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addTarget(playerA, "Hill Giant");
        waitStackResolved(1, PhaseStep.BEGIN_COMBAT);
        activateAbility(1, PhaseStep.BEGIN_COMBAT, playerA, "Crew 2");
        setChoice(playerA, "Captain Rex Nebula");
        runCode("a vehicle", 1, PhaseStep.DECLARE_ATTACKERS, playerA, (info, player, game) -> {
            mage.game.permanent.Permanent giant = game.getBattlefield().getAllActivePermanents(player.getId()).stream()
                    .filter(p -> p.getName().equals("Hill Giant")).findFirst().get();
            Assert.assertTrue(giant.hasSubtype(SubType.VEHICLE, game) && !giant.hasSubtype(SubType.GIANT, game));
            Assert.assertTrue(giant.isArtifact(game) && giant.isCreature(game));
            Assert.assertEquals(4, giant.getPower().getValue());
            Assert.assertEquals(4, giant.getToughness().getValue());
        });
        attack(1, playerA, "Hill Giant");
        addTarget(playerA, playerB);
        setDieRollResult(playerA, 4);
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertLife(playerB, 20 - 4 - 4);
        assertGraveyardCount(playerA, "Hill Giant", 1);
    }

    @Test
    public void testCaptainRexNebulaUntilEndOfTurn() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Captain Rex Nebula");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addTarget(playerA, "Hill Giant");
        runCode("no creature", 1, PhaseStep.POSTCOMBAT_MAIN, playerA, (info, player, game) -> {
            Assert.assertEquals(1, game.getBattlefield().getAllActivePermanents(player.getId()).stream().filter(p -> p.isCreature(game)).count());
        });
        stopAt(2, PhaseStep.UPKEEP);

        assertType("Hill Giant", CardType.CREATURE, SubType.GIANT);
        assertPowerToughness(playerA, "Hill Giant", 3, 3);
    }

    @Test
    public void testResoluteVeggiesaur() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Resolute Veggiesaur");
        roll(1, 2, 3, 4);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Resolute Veggiesaur", 4, 4);
    }

    @Test
    public void testEelectrocute() {
        ready();
        addCard(Zone.GRAVEYARD, playerA, "Eelectrocute");
        checkPlayableAbility("no 6 yet", 1, MAIN, playerA, "Cast Eelectrocute", false);
        roll(6);
        resolve();
        castSpell(1, MAIN, playerA, "Eelectrocute", playerB);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertLife(playerB, 18);
        assertExileCount(playerA, "Eelectrocute", 1);
    }

    @Test
    public void testEelectrocuteFromHand() {
        ready();
        addCard(Zone.HAND, playerA, "Eelectrocute");
        castSpell(1, MAIN, playerA, "Eelectrocute", playerB);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerA, "Eelectrocute", 1);
    }

    /** Its size was set as it entered, and stays when its abilities go. */
    @Test
    public void testSquirrelWhackerWithoutAbilities() {
        ready();
        addCard(Zone.HAND, playerA, "Vedalken Squirrel-Whacker");
        addCard(Zone.HAND, playerA, "Dress Down");
        cast("Vedalken Squirrel-Whacker");
        setDieRollResult(playerA, 4);
        setDieRollResult(playerA, 5);
        resolve();
        cast("Dress Down");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Vedalken Squirrel-Whacker", 4, 5);
    }

    /** What it has stored already stays. */
    @Test
    public void testCentaurOfAttentionStoresMore() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Panharmonicon");
        addCard(Zone.HAND, playerA, "Centaur of Attention");
        cast("Centaur of Attention");
        setChoice(playerA, "When {this} enters");
        for (int result : new int[]{6, 3, 6, 2, 1, 6, 6, 4, 4, 4}) {
            setDieRollResult(playerA, result);
        }
        resolve();
        checkPT("four of a kind", 1, MAIN, playerA, "Centaur of Attention", 3 + 4, 3 + 4);
        stopAt(1, MAIN);
    }

    /** It wasn't cast by its own permission. */
    @Test
    public void testEelectrocuteEscapes() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Underworld Breach");
        addCard(Zone.GRAVEYARD, playerA, "Eelectrocute");
        addCard(Zone.GRAVEYARD, playerA, "Forest", 3);
        castSpell(1, MAIN, playerA, "Eelectrocute with Escape", playerB);
        setChoice(playerA, "Forest^Forest^Forest");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertLife(playerB, 18);
        assertGraveyardCount(playerA, "Eelectrocute", 1);
    }

    /** The planar die is a die. A chooses which of B's rolls counts. */
    @Test
    public void testBamboozlingBeebleAndThePlanarDie() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Bamboozling Beeble");
        activateAbility(1, MAIN, playerA, "{1}, {T}: ", playerB);
        resolve();
        setDieRollResult(playerB, 1);
        setDieRollResult(playerB, 9);
        setChoice(playerA, PlanarDieRollResult.PLANAR_ROLL.toString());
        runCode("rolls", 1, MAIN, playerA, (info, player, game) -> {
            Ability source = new SimpleStaticAbility(new InfoEffect(""));
            source.setControllerId(playerB.getId());
            Assert.assertEquals(PlanarDieRollResult.PLANAR_ROLL, playerB.rollPlanarDie(Outcome.Neutral, source, game));
        });
        stopAt(1, PhaseStep.BEGIN_COMBAT);
    }

    /** Another card allows that one, and its own words are about a cast from the graveyard. */
    @Test
    public void testEelectrocuteFromExile() {
        ready();
        skipInitShuffling();
        addCard(Zone.LIBRARY, playerA, "Eelectrocute", 2);
        addCard(Zone.HAND, playerA, "Reckless Impulse");
        castSpell(1, MAIN, playerA, "Reckless Impulse");
        resolve();
        castSpell(1, MAIN, playerA, "Eelectrocute", playerB);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertExileCount(playerA, "Eelectrocute", 1);
        assertGraveyardCount(playerA, "Eelectrocute", 1);
    }
}
