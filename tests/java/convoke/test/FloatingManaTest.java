package convoke.test;

import mage.constants.PhaseStep;
import mage.constants.Zone;
import org.junit.Test;
import org.mage.test.serverside.base.CardTestPlayerBase;

/**
 * Mana that may only be spent on some things, a lot of it, each from another ability. XMage has an
 * option with and one without every single one, twice as many each time.
 */
public class FloatingManaTest extends CardTestPlayerBase {
    private void floating(int times) {
        // Exile a creature you control: Add X mana of any one color, where X is 1 plus its mana value.
        // Spend this mana only to cast creature spells.
        addCard(Zone.BATTLEFIELD, playerA, "Food Chain");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite", times);
        addCard(Zone.HAND, playerA, "Grizzly Bears", 1);
        addCard(Zone.HAND, playerA, "Lightning Bolt", 1);
        for (int i = 0; i < times; i++) {
            activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Exile a creature you control");
            setChoice(playerA, "Memnite");
            setChoice(playerA, i % 2 == 0 ? "Green" : "Red");
        }
        checkPlayableAbility("creature", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Grizzly Bears", true);
        checkPlayableAbility("no creature", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Lightning Bolt", false);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertPermanentCount(playerA, "Grizzly Bears", 1);
        assertHandCount(playerA, "Lightning Bolt", 1);
    }

    @Test
    public void testFew() {
        floating(5);
    }

    @Test
    public void testMany() {
        floating(24);
    }

    /** Three mana each, only for artifacts. */
    @Test
    public void testWorkshops() {
        addCard(Zone.BATTLEFIELD, playerA, "Mishra's Workshop", 20);
        addCard(Zone.HAND, playerA, "Darksteel Colossus");
        addCard(Zone.HAND, playerA, "Ulamog's Crusher");
        checkPlayableAbility("artifact", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Darksteel Colossus", true);
        checkPlayableAbility("no artifact", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Ulamog's Crusher", false);
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
    }

    /** One mana of any color each, only for creatures. */
    @Test
    public void testLands() {
        addCard(Zone.BATTLEFIELD, playerA, "Ancient Ziggurat", 16);
        addCard(Zone.HAND, playerA, "Colossal Dreadmaw");
        addCard(Zone.HAND, playerA, "Lava Axe");
        checkPlayableAbility("creature", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Colossal Dreadmaw", true);
        checkPlayableAbility("no creature", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Lava Axe", false);
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
    }

    /** Mana with one limit and mana with another do not add up. */
    @Test
    public void testTwoKinds() {
        addCard(Zone.BATTLEFIELD, playerA, "Ancient Ziggurat", 3);
        addCard(Zone.BATTLEFIELD, playerA, "Mishra's Workshop", 1);
        addCard(Zone.HAND, playerA, "Colossal Dreadmaw");
        addCard(Zone.HAND, playerA, "Trained Armodon");
        addCard(Zone.HAND, playerA, "Juggernaut");
        addCard(Zone.HAND, playerA, "Worn Powerstone");
        addCard(Zone.HAND, playerA, "Thran Dynamo");
        checkPlayableAbility("three for a creature", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Trained Armodon", true);
        checkPlayableAbility("not six", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Colossal Dreadmaw", false);
        checkPlayableAbility("three for an artifact", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Worn Powerstone", true);
        checkPlayableAbility("not four", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Thran Dynamo", false);
        checkPlayableAbility("an artifact creature takes both", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Juggernaut", true);
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
    }
}
