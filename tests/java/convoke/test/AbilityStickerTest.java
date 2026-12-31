package convoke.test;

import convoke.stickers.AbilityStickers;
import convoke.stickers.Sticker;
import convoke.stickers.StickerKind;
import convoke.stickers.StickerSheet;
import convoke.stickers.Stickers;
import java.util.Arrays;
import mage.abilities.Ability;
import mage.abilities.keyword.FlyingAbility;
import mage.abilities.keyword.HasteAbility;
import mage.abilities.keyword.MenaceAbility;
import mage.constants.PhaseStep;
import mage.constants.Zone;
import mage.counters.CounterType;
import org.junit.Assert;
import org.junit.Test;
import org.mage.test.player.TestPlayer;
import org.mage.test.serverside.base.CardTestPlayerBase;

public class AbilityStickerTest extends CardTestPlayerBase {

    private void ready(String... sheets) {
        setStrictChooseMode(true);
        Stickers.bring(playerA.getId(), Arrays.asList(sheets));
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 5);
        addCard(Zone.BATTLEFIELD, playerA, "Island", 5);
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 5);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 5);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 5);
    }

    /** Casts a Stiltstrider, which gives two tickets, and puts a sticker on something. */
    private void stick(String on, String sticker) {
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Stiltstrider");
        setChoice(playerA, on);
        setChoice(playerA, sticker);
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
    }

    /** Every sheet has what it has to, and each ability can be made and says something. */
    @Test
    public void testAllSheets() {
        Assert.assertEquals(48, StickerSheet.all().size());
        int abilities = 0;
        for (StickerSheet sheet : StickerSheet.all()) {
            Assert.assertEquals(10, sheet.getStickers().size());
            for (Sticker sticker : sheet.getStickers()) {
                if (sticker.getKind() == StickerKind.ABILITY) {
                    StringBuilder rules = new StringBuilder();
                    for (Ability ability : AbilityStickers.of(sticker)) {
                        rules.append(rules.length() == 0 ? "" : " + ").append(ability.getRule());
                        abilities++;
                    }
                    Assert.assertTrue(rules.length() > 0);
                }
            }
        }
        Assert.assertTrue("two or more on each sheet", abilities >= 2 * 48);
    }

    @Test
    public void testKeywordAndTickets() {
        ready("Eldrazi Guacamole Tightrope");
        addCard(Zone.HAND, playerA, "Stiltstrider");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        stick("Grizzly Bears", "{TK}{TK}: Haste");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();

        assertAbility(playerA, "Grizzly Bears", HasteAbility.getInstance(), true);
        assertCounterCount(playerA, CounterType.TICKET, 0);
    }

    @Test
    public void testSize() {
        ready("Eldrazi Guacamole Tightrope");
        addCard(Zone.HAND, playerA, "Stiltstrider");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Giant Growth");
        stick("Grizzly Bears", "{TK}{TK}: 1/4");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Giant Growth", "Grizzly Bears");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();

        assertPowerToughness(playerA, "Grizzly Bears", 1 + 3, 4 + 3);
        assertCounterCount(playerA, CounterType.TICKET, 0);
    }

    /** Rule 123.8: a size does nothing to an artifact until it is a creature. */
    @Test
    public void testSizeOfNoCreature() {
        ready("Eldrazi Guacamole Tightrope");
        addCard(Zone.HAND, playerA, "Stiltstrider");
        addCard(Zone.BATTLEFIELD, playerA, "Sol Ring");
        addCard(Zone.HAND, playerA, "March of the Machines");
        stick("Sol Ring", "{TK}{TK}: 1/4");
        checkType("no creature", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Sol Ring", mage.constants.CardType.CREATURE, false);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "March of the Machines");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        checkPT("the last to come", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Sol Ring", 1, 1);
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
    }

    @Test
    public void testSizeOfACreatureToBe() {
        ready("Eldrazi Guacamole Tightrope");
        addCard(Zone.HAND, playerA, "Stiltstrider");
        addCard(Zone.BATTLEFIELD, playerA, "March of the Machines");
        addCard(Zone.BATTLEFIELD, playerA, "Sol Ring");
        stick("Sol Ring", "{TK}{TK}: 1/4");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();

        assertPowerToughness(playerA, "Sol Ring", 1, 4);
    }

    /** Persist from a sticker works once: the counter it comes back with stops the second time. */
    @Test
    public void testPersist() {
        ready("Night Brushwagg Ringmaster");
        addCard(Zone.HAND, playerA, "Ambassador Blorpityblorpboop");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.HAND, playerA, "Murder", 2);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Ambassador Blorpityblorpboop");
        setChoice(playerA, "Hill Giant");
        setChoice(playerA, "{TK}{TK}{TK}: Persist");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Murder", "Hill Giant");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        checkPT("back smaller", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Hill Giant", 2, 2);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Murder", "Hill Giant");
        setStopAt(1, PhaseStep.PRECOMBAT_MAIN);
        execute();

        assertPermanentCount(playerA, "Hill Giant", 0);
        assertGraveyardCount(playerA, "Hill Giant", 1);
    }

    /** Rule 123.7: the ability is there in the graveyard, where this one is of use. */
    @Test
    public void testCastFromGraveyard() {
        ready("Eldrazi Guacamole Tightrope");
        addCard(Zone.HAND, playerA, "Stiltstrider");
        addCard(Zone.HAND, playerA, "Ambassador Blorpityblorpboop");
        addCard(Zone.HAND, playerA, "Murder");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Stiltstrider");
        setChoice(playerA, TestPlayer.CHOICE_SKIP);
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Ambassador Blorpityblorpboop");
        setChoice(playerA, "Grizzly Bears");
        setChoice(playerA, "{TK}{TK}{TK}{TK}{TK}: You may cast");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Murder", "Grizzly Bears");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears");
        setStopAt(1, PhaseStep.PRECOMBAT_MAIN);
        execute();

        assertPermanentCount(playerA, "Grizzly Bears", 1);
        assertLife(playerA, 20 - 2);
    }

    /** A token takes its stickers with it, so they can be used again. */
    @Test
    public void testToken() {
        ready("Night Brushwagg Ringmaster");
        addCard(Zone.HAND, playerA, "Dragon Fodder");
        addCard(Zone.HAND, playerA, "Stiltstrider", 2);
        addCard(Zone.HAND, playerA, "Pyroclasm");
        addCard(Zone.BATTLEFIELD, playerA, "Savannah", 5);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Dragon Fodder");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        stick("Goblin Token", "{TK}{TK}: Menace");
        checkAbility("has it", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Goblin Token", MenaceAbility.class, true);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Pyroclasm");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        stick("Stiltstrider", "{TK}{TK}: Menace");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();

        assertPermanentCount(playerA, "Goblin Token", 0);
        assertCounterCount(playerA, CounterType.TICKET, 0);
    }

    /** What an ability sticker gives, seen from another card. */
    @Test
    public void testClandestineChameleon() {
        ready("Ancestral Hot Dog Minotaur");
        addCard(Zone.HAND, playerA, "Stiltstrider", 2);
        addCard(Zone.HAND, playerA, "Murder");
        addCard(Zone.BATTLEFIELD, playerA, "Clandestine Chameleon");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Bayou", 5);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Stiltstrider");
        setChoice(playerA, TestPlayer.CHOICE_SKIP);
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        stick("Grizzly Bears", "{TK}{TK}{TK}: Flying");
        checkAbility("from a permanent", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Clandestine Chameleon", FlyingAbility.class, true);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Murder", "Grizzly Bears");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        checkAbility("and from the graveyard", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Clandestine Chameleon", FlyingAbility.class, true);
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
    }

    /** One die more, and a roll of my choice does not count: the lowest is not always the worst. */
    @Test
    public void testOneMoreDie() {
        ready("Squid Fire Knight");
        addCard(Zone.HAND, playerA, "Stiltstrider");
        addCard(Zone.HAND, playerA, "Contact Other Plane");
        addCard(Zone.BATTLEFIELD, playerA, "Sol Ring");
        stick("Sol Ring", "{TK}{TK}: {T}: The next time");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: The next time", playerA);
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        // 1-9 draws two cards, 20 three after a scry of three.
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Contact Other Plane");
        setDieRollResult(playerA, 20);
        setDieRollResult(playerA, 5);
        setChoice(playerA, "20");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();

        assertHandCount(playerA, 2);
    }

    /** A card with two faces has a cost for each, and the sticker is for the whole card. */
    @Test
    public void testCastOneOfTwoFacesFromGraveyard() {
        ready("Eldrazi Guacamole Tightrope");
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 20);
        addCard(Zone.HAND, playerA, "Stiltstrider");
        addCard(Zone.HAND, playerA, "Ambassador Blorpityblorpboop");
        addCard(Zone.HAND, playerA, "Murder");
        addCard(Zone.HAND, playerA, "Kazandu Mammoth");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Kazandu Mammoth");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Stiltstrider");
        setChoice(playerA, TestPlayer.CHOICE_SKIP);
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Ambassador Blorpityblorpboop");
        setChoice(playerA, "Kazandu Mammoth");
        setChoice(playerA, "{TK}{TK}{TK}{TK}{TK}: You may cast");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Murder", "Kazandu Mammoth");
        waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Kazandu Mammoth");
        setStopAt(1, PhaseStep.PRECOMBAT_MAIN);
        execute();

        assertPermanentCount(playerA, "Kazandu Mammoth", 1);
        assertLife(playerA, 20 - 2);
    }
}
