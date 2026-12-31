package convoke.test;

import convoke.stickers.StickerKind;
import mage.abilities.keyword.FlyingAbility;
import mage.abilities.keyword.HasteAbility;
import mage.abilities.keyword.LifelinkAbility;
import mage.abilities.keyword.MenaceAbility;
import mage.abilities.keyword.TrampleAbility;
import mage.abilities.keyword.VigilanceAbility;
import mage.constants.PhaseStep;
import mage.constants.Zone;
import mage.counters.CounterType;
import org.junit.Test;
import org.mage.test.player.TestPlayer;

/** Each card that has to do with stickers, once. The goblin has its own tests. */
public class StickerCardsTest extends StickerTestBase {

    /** Two, one and four vowels. Afflict 2 and 1/4 for two tickets, flying for three, 8/6 for five. */
    private static final String HOT_DOG = "Ancestral Hot Dog Minotaur";
    /** Deathtouch and 5/1 for two tickets, 3/6 for three, squirrels for five. */
    private static final String PIRATE = "Trendy Circus Pirate";

    @Test
    public void testWickerPicker() {
        ready(HOT_DOG);
        addCard(Zone.BATTLEFIELD, playerA, "Wicker Picker");
        addCard(Zone.HAND, playerA, "Grizzly Bears", 2);
        cast("Grizzly Bears");
        setChoice(playerA, true);
        setChoice(playerA, "Ancestral");
        setChoice(playerA, "Ancestral Grizzly Bears");
        resolve();
        cast("Grizzly Bears");
        setChoice(playerA, false);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Ancestral Grizzly Bears", 1);
        assertPermanentCount(playerA, "Grizzly Bears", 1);
        assertCounterCount(playerA, CounterType.TICKET, 1);
        // Two bears for two each, and the kicker once.
        assertTappedLands(2 + 2 + 1);
    }

    /** Two of them ask twice, and only for creature spells. */
    @Test
    public void testTwoWickerPickers() {
        ready(HOT_DOG);
        addCard(Zone.BATTLEFIELD, playerA, "Wicker Picker", 2);
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Sol Ring");
        cast("Sol Ring");
        resolve();
        cast("Grizzly Bears");
        setChoice(playerA, true, 2);
        setChoice(playerA, TestPlayer.CHOICE_SKIP);
        setChoice(playerA, "{TK}{TK}: 1/4");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Grizzly Bears", 1, 4);
        assertCounterCount(playerA, CounterType.TICKET, 0);
    }

    @Test
    public void testTicketsWhenTheyEnter() {
        ready(HOT_DOG);
        for (String land : new String[]{"Plains", "Island", "Swamp", "Mountain", "Forest"}) {
            addCard(Zone.BATTLEFIELD, playerA, land, 8);
        }
        for (String card : new String[]{"Ticketomaton", "Chicken Troupe", "Stiltstrider", "Glitterflitter",
                "Minotaur de Force", "Aerialephant", "Carnival Carnivore", "Clandestine Chameleon"}) {
            addCard(Zone.HAND, playerA, card);
            cast(card);
            setChoice(playerA, TestPlayer.CHOICE_SKIP);
            resolve();
        }
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertCounterCount(playerA, CounterType.TICKET, 10);
    }

    /** The sticker comes first, so its power is what counts. */
    @Test
    public void testFinishingMove() {
        ready(PIRATE);
        addCard(Zone.HAND, playerA, "Finishing Move");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Siege Mastodon");
        cast("Finishing Move");
        addTarget(playerA, "Grizzly Bears");
        addTarget(playerA, "Siege Mastodon");
        setChoice(playerA, "Grizzly Bears");
        setChoice(playerA, "{TK}{TK}: 5/1");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Grizzly Bears", 5, 1);
        assertGraveyardCount(playerB, "Siege Mastodon", 1);
    }

    @Test
    public void testDoneForTheDay() {
        ready(HOT_DOG);
        addCard(Zone.BATTLEFIELD, playerA, "Done for the Day");
        addCard(Zone.BATTLEFIELD, playerA, "Ticketomaton");
        addCard(Zone.BATTLEFIELD, playerA, "Goblin Airbrusher");
        addCard(Zone.BATTLEFIELD, playerA, "Stiltstrider");
        setChoice(playerA, "ticket");
        setChoice(playerA, "Stiltstrider");
        setChoice(playerA, "Art");
        stopAt(2, PhaseStep.UPKEEP);

        assertCounterCount(playerA, CounterType.TICKET, 1);
        assertPermanentCount(playerA, "Treasure Token", 2);
    }

    /** Two of the three is enough for the first part only. */
    @Test
    public void testDoneForTheDayWithoutARobot() {
        ready(HOT_DOG);
        addCard(Zone.BATTLEFIELD, playerA, "Done for the Day");
        addCard(Zone.BATTLEFIELD, playerA, "Goblin Airbrusher");
        addCard(Zone.BATTLEFIELD, playerA, "Stiltstrider");
        setChoice(playerA, "treasure");
        stopAt(2, PhaseStep.UPKEEP);

        assertPermanentCount(playerA, "Treasure Token", 1);
    }

    @Test
    public void testAmbassadorBlorpityblorpboop() {
        ready(PIRATE, HOT_DOG);
        addCard(Zone.HAND, playerA, "Ambassador Blorpityblorpboop");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Sol Ring");
        stick("Sol Ring", StickerKind.SIZE, "{TK}{TK}: 1/4");
        cast("Ambassador Blorpityblorpboop");
        setChoice(playerA, "Grizzly Bears");
        setChoice(playerA, "{TK}{TK}{TK}: 3/6");
        setChoice(playerA, true);
        stopAt(1, PhaseStep.DECLARE_ATTACKERS);

        assertPowerToughness(playerA, "Ambassador Blorpityblorpboop", 1 + 3, 4 + 6);
        assertPowerToughness(playerA, "Grizzly Bears", 3, 6);
    }

    @Test
    public void testLineprancers() {
        ready(PIRATE);
        addCard(Zone.HAND, playerA, "Lineprancers");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        cast("Lineprancers");
        setChoice(playerA, "Grizzly Bears");
        setChoice(playerA, "{TK}{TK}: 5/1");
        resolve();
        activateAbility(1, MAIN, playerA, "{3}{G}: Target creature");
        addTarget(playerA, "Hill Giant");
        addTarget(playerA, "Grizzly Bears");
        attack(1, playerA, "Grizzly Bears", playerB);
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertLife(playerB, 20);
        assertGraveyardCount(playerB, "Hill Giant", 1);
        assertGraveyardCount(playerA, "Grizzly Bears", 1);
    }

    @Test
    public void testPrizeWall() {
        ready(HOT_DOG);
        addCard(Zone.BATTLEFIELD, playerA, "Prize Wall");
        activateAbility(1, MAIN, playerA, "{U}, {T}: You get");
        activateAbility(3, MAIN, playerA, "{4}{U}, {T}: You may put");
        setChoice(playerA, "Prize Wall");
        setChoice(playerA, "Hot Dog");
        setChoice(playerA, "Prize Wall Hot Dog");
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Prize Wall Hot Dog", 1);
        assertCounterCount(playerA, CounterType.TICKET, 1);
    }

    @Test
    public void testLastVoyageOfTheBlank() {
        ready(HOT_DOG);
        addCard(Zone.HAND, playerA, "Last Voyage of the _____");
        addCard(Zone.HAND, playerA, "Disenchant");
        addCard(Zone.GRAVEYARD, playerA, "Craw Wurm");
        cast("Last Voyage of the _____");
        setChoice(playerA, "Hot Dog");
        setChoice(playerA, "Craw Wurm");
        resolve();
        checkPT("six letters", 1, MAIN, playerA, "Craw Wurm", 6 + 2, 4);
        castSpell(1, PhaseStep.POSTCOMBAT_MAIN, playerA, "Disenchant", "Last Voyage of the Hot Dog");
        stopAt(1, PhaseStep.END_TURN);

        assertGraveyardCount(playerA, "Last Voyage of the _____", 1);
        assertGraveyardCount(playerA, "Craw Wurm", 1);
    }

    /** It becomes an Aura all the same, and one that enchants nothing does not stay. */
    @Test
    public void testLastVoyageOfNobody() {
        ready(HOT_DOG);
        addCard(Zone.HAND, playerA, "Last Voyage of the _____");
        cast("Last Voyage of the _____");
        setChoice(playerA, TestPlayer.CHOICE_SKIP);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerA, "Last Voyage of the _____", 1);
    }

    @Test
    public void testBioluminary() {
        ready(HOT_DOG);
        addCard(Zone.BATTLEFIELD, playerA, "Bioluminary");
        attack(1, playerA, "Bioluminary", playerB);
        setChoice(playerA, "Bioluminary");
        setChoice(playerA, "{TK}{TK}: Afflict 2");
        attack(3, playerA, "Bioluminary", playerB);
        setChoice(playerA, TestPlayer.CHOICE_SKIP);
        stopAt(3, PhaseStep.POSTCOMBAT_MAIN);

        assertLife(playerB, 20 - 2);
        assertCounterCount(playerA, CounterType.TICKET, 2);
    }

    @Test
    public void testParkBleater() {
        ready(HOT_DOG);
        addCard(Zone.BATTLEFIELD, playerA, "Park Bleater");
        addCard(Zone.HAND, playerA, "Grizzly Bears", 2);
        for (int i = 0; i < 2; i++) {
            cast("Grizzly Bears");
            resolve();
        }
        activateAbility(1, MAIN, playerA, "{W}, {T}: You may put");
        setChoice(playerA, "Grizzly Bears");
        setChoice(playerA, "{TK}{TK}: 1/4");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertCounterCount(playerA, CounterType.TICKET, 0);
        assertPermanentCount(playerA, "Grizzly Bears", 2);
    }

    /** On a later turn nothing has just come, so there is nothing to ask. */
    @Test
    public void testParkBleaterAlone() {
        ready(HOT_DOG);
        addCard(Zone.BATTLEFIELD, playerA, "Park Bleater");
        activateAbility(3, MAIN, playerA, "{W}, {T}: You may put");
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertTapped("Park Bleater", true);
    }

    @Test
    public void testBlankOSaurus() {
        ready(HOT_DOG);
        addCard(Zone.HAND, playerA, "_____-o-saurus");
        cast("_____-o-saurus");
        setChoice(playerA, "Minotaur");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Minotaur-o-saurus", 3 + 4, 3 + 4);
    }

    @Test
    public void testWizardsOfTheBlank() {
        ready(HOT_DOG);
        skipInitShuffling();
        addCard(Zone.LIBRARY, playerA, "Hill Giant");
        addCard(Zone.LIBRARY, playerA, "Craw Wurm");
        addCard(Zone.LIBRARY, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Wizards of the _____");
        cast("Wizards of the _____");
        setChoice(playerA, "Ancestral");
        addTarget(playerA, "Craw Wurm");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Wizards of the Ancestral", 1);
        assertHandCount(playerA, "Craw Wurm", 1);
        assertHandCount(playerA, 1);
    }

    @Test
    public void testFightTheBlankFight() {
        ready(HOT_DOG);
        addCard(Zone.HAND, playerA, "Fight the _____ Fight");
        addCard(Zone.BATTLEFIELD, playerA, "Siege Mastodon");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        castSpell(1, MAIN, playerA, "Fight the _____ Fight", "Siege Mastodon");
        setChoice(playerA, "Ancestral");
        addTarget(playerA, "Hill Giant");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Fight the Ancestral Fight", 1);
        assertGraveyardCount(playerB, "Hill Giant", 1);
        assertPowerToughness(playerA, "Siege Mastodon", 3, 5 + 2);
    }

    /** Without a sticker nobody fights. */
    @Test
    public void testNoFight() {
        ready(HOT_DOG);
        addCard(Zone.HAND, playerA, "Fight the _____ Fight");
        addCard(Zone.BATTLEFIELD, playerA, "Siege Mastodon");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        castSpell(1, MAIN, playerA, "Fight the _____ Fight", "Siege Mastodon");
        setChoice(playerA, TestPlayer.CHOICE_SKIP);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerB, "Hill Giant", 1);
        assertPowerToughness(playerA, "Siege Mastodon", 3, 5);
    }

    @Test
    public void testBlankBlankRocketship() {
        ready("Ancestral Hot Dog Minotaur", "Eldrazi Guacamole Tightrope");
        addCard(Zone.HAND, playerA, "_____ _____ Rocketship");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        cast("_____ _____ Rocketship");
        setChoice(playerA, "Tightrope");
        setChoice(playerA, "Hot Dog");
        activateAbility(3, MAIN, playerA, "Crew 2");
        setChoice(playerA, "Grizzly Bears");
        attack(3, playerA, "Tightrope Hot Dog Rocketship", playerB);
        setChoice(playerA, "H");
        stopAt(3, PhaseStep.POSTCOMBAT_MAIN);

        assertLife(playerB, 20 - 2 - 1);
        assertPowerToughness(playerA, "Tightrope Hot Dog Rocketship", 3, 4);
    }

    @Test
    public void testWhileStickered() {
        ready(HOT_DOG);
        addCard(Zone.BATTLEFIELD, playerA, "Croakid Amphibonaut");
        addCard(Zone.BATTLEFIELD, playerA, "Grabby Tabby");
        addCard(Zone.BATTLEFIELD, playerA, "Scared Stiff");
        addCard(Zone.BATTLEFIELD, playerA, "Big Winner");
        addCard(Zone.BATTLEFIELD, playerA, "Sanguine Sipper");
        addCard(Zone.BATTLEFIELD, playerA, "Sol Ring");
        checkAbility("not yet", 1, PhaseStep.UPKEEP, playerA, "Croakid Amphibonaut", FlyingAbility.class, false);
        checkAbility("not yet", 1, PhaseStep.UPKEEP, playerA, "Scared Stiff", MenaceAbility.class, false);
        stick("Sol Ring", StickerKind.ART, "Art");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertAbility(playerA, "Croakid Amphibonaut", FlyingAbility.getInstance(), true);
        assertAbility(playerA, "Grabby Tabby", VigilanceAbility.getInstance(), true);
        assertAbility(playerA, "Scared Stiff", new MenaceAbility(false), true);
        assertAbility(playerA, "Big Winner", TrampleAbility.getInstance(), true);
        assertAbility(playerA, "Sanguine Sipper", LifelinkAbility.getInstance(), true);
    }

    @Test
    public void testBackFromTheGraveyard() {
        ready(HOT_DOG);
        addCard(Zone.GRAVEYARD, playerA, "A Good Day to Pie");
        addCard(Zone.GRAVEYARD, playerA, "Unlawful Entry");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Sol Ring");
        // On no creature, and then the other kind of sticker.
        stick("Sol Ring", StickerKind.ART, "Art");
        stick("Grizzly Bears", StickerKind.NAME, "Hot Dog", "Hot Dog Grizzly Bears");
        setChoice(playerA, true);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertHandCount(playerA, "A Good Day to Pie", 1);
        assertGraveyardCount(playerA, "Unlawful Entry", 1);
    }

    @Test
    public void testUnlawfulEntry() {
        ready(HOT_DOG);
        addCard(Zone.HAND, playerA, "Unlawful Entry");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        castSpell(1, MAIN, playerA, "Unlawful Entry", "Grizzly Bears");
        resolve();
        stick("Grizzly Bears", StickerKind.ART, "Art");
        setChoice(playerA, true);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Grizzly Bears", 3, 2);
        assertAbility(playerA, "Grizzly Bears", FlyingAbility.getInstance(), true);
        assertHandCount(playerA, "Unlawful Entry", 1);
    }

    @Test
    public void testAGoodDayToPie() {
        ready(HOT_DOG);
        addCard(Zone.HAND, playerA, "A Good Day to Pie");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Craw Wurm");
        castSpell(1, MAIN, playerA, "A Good Day to Pie", "Hill Giant^Craw Wurm");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertTapped("Hill Giant", true);
        assertTapped("Craw Wurm", true);
    }

    @Test
    public void testPinCollection() {
        ready(HOT_DOG);
        addCard(Zone.HAND, playerA, "Pin Collection");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        cast("Pin Collection");
        setChoice(playerA, "X=3");
        setChoice(playerA, "{TK}{TK}{TK}: Flying");
        resolve();
        activateAbility(1, MAIN, playerA, "Equip {2}", "Grizzly Bears");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Grizzly Bears", 3, 3);
        assertAbility(playerA, "Grizzly Bears", FlyingAbility.getInstance(), true);
    }

    @Test
    public void testMakeABlankSplash() {
        ready(HOT_DOG);
        addCard(Zone.HAND, playerA, "Make a _____ Splash");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        cast("Make a _____ Splash");
        setChoice(playerA, "Minotaur");
        addTarget(playerA, "Hill Giant");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Make a Minotaur Splash", 1);
        assertTapped("Hill Giant", true);
    }

    @Test
    public void testScampire() {
        ready(HOT_DOG);
        addCard(Zone.HAND, playerA, "Scampire");
        addCard(Zone.GRAVEYARD, playerA, "Craw Wurm");
        addCard(Zone.GRAVEYARD, playerA, "Hill Giant");
        cast("Scampire");
        setChoice(playerA, "Craw Wurm");
        setChoice(playerA, "Hot Dog");
        setChoice(playerA, "Craw Hot Dog Wurm");
        resolve();
        activateAbility(1, MAIN, playerA, "{3}{B}: Return", "Craw Wurm");
        resolve();
        checkAbility("haste", 1, MAIN, playerA, "Craw Hot Dog Wurm", HasteAbility.class, true);
        stopAt(2, PhaseStep.UPKEEP);

        assertExileCount(playerA, "Craw Wurm", 1);
        assertGraveyardCount(playerA, "Hill Giant", 1);
    }

    @Test
    public void testBlankBlankBlankTrespasser() {
        ready(HOT_DOG);
        addCard(Zone.BATTLEFIELD, playerA, "_____ _____ _____ Trespasser");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        stick("_____ _____ _____ Trespasser", StickerKind.NAME, "Hot Dog");
        stick("Hot Dog _____ _____ Trespasser", StickerKind.NAME, "Minotaur");
        activateAbility(1, MAIN, playerA, "{3}{U}: {this} gets");
        attack(1, playerA, "Hot Dog Minotaur _____ Trespasser", playerB);
        checkPlayableAbility("still works", 1, PhaseStep.DECLARE_ATTACKERS, playerA, "{3}{U}: {this} gets", true);
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertLife(playerB, 20 - 2 - 2);
    }

    @Test
    public void testRoboPinata() {
        ready(HOT_DOG);
        addCard(Zone.BATTLEFIELD, playerA, "Robo-Pinata", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Sol Ring");
        addCard(Zone.HAND, playerA, "Pyroclasm");
        cast("Pyroclasm");
        setChoice(playerA, "When {this} dies");
        setModeChoice(playerA, "1");
        setModeChoice(playerA, "2");
        setChoice(playerA, "Sol Ring");
        setChoice(playerA, "Art");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertCounterCount(playerA, CounterType.TICKET, 2);
        assertGraveyardCount(playerA, "Robo-Pinata", 2);
    }

    @Test
    public void testWheneverYouPlaceASticker() {
        ready(HOT_DOG);
        addCard(Zone.BATTLEFIELD, playerA, "Goblin Airbrusher");
        addCard(Zone.BATTLEFIELD, playerA, "Wee Champion");
        addCard(Zone.BATTLEFIELD, playerA, "Sol Ring");
        stick("Sol Ring", StickerKind.ART, "Art");
        setChoice(playerA, "Whenever you place a sticker, create");
        resolve();
        checkPT("a counter", 1, MAIN, playerA, "Wee Champion", 1, 2);
        stick("Sol Ring", StickerKind.SIZE, "{TK}{TK}: 1/4");
        setChoice(playerA, "Whenever you place a sticker, create");
        resolve();
        checkPT("and for a turn", 1, MAIN, playerA, "Wee Champion", 2, 3);
        stopAt(2, PhaseStep.UPKEEP);

        assertPermanentCount(playerA, "Treasure Token", 2 + 1);
        assertPowerToughness(playerA, "Wee Champion", 1, 2);
        assertCounterCount("Wee Champion", CounterType.P1P1, 1);
    }

    @Test
    public void testTuskAndWhiskers() {
        ready(HOT_DOG);
        addCard(Zone.BATTLEFIELD, playerA, "Tusk and Whiskers");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        stick("Grizzly Bears", StickerKind.ABILITY, "{TK}{TK}: Afflict 2");
        resolve();
        activateAbility(1, MAIN, playerA, "{2}{G}{W}, {T}: You get");
        setChoice(playerA, "Tusk and Whiskers");
        setChoice(playerA, "Art");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Grizzly Bears", 3, 3);
        assertPowerToughness(playerA, "Tusk and Whiskers", 4, 4);
        assertCounterCount(playerA, CounterType.TICKET, 1);
    }

    @Test
    public void testSwordSwallowingSeraph() {
        ready(HOT_DOG);
        addCard(Zone.BATTLEFIELD, playerA, "Sword-Swallowing Seraph");
        addCard(Zone.HAND, playerA, "Sword-Swallowing Seraph");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        cast("Sword-Swallowing Seraph");
        setChoice(playerA, "Grizzly Bears");
        setChoice(playerA, "Hot Dog");
        setChoice(playerA, "Grizzly Bears Hot Dog");
        resolve();
        activateAbility(1, MAIN, playerA, "{1}{W}, {T}: Put", "Grizzly Bears Hot Dog");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Grizzly Bears Hot Dog", 3, 3);
    }

    @Test
    public void testWolfInBlankClothing() {
        ready(HOT_DOG);
        addCard(Zone.HAND, playerA, "Wolf in _____ Clothing");
        addCard(Zone.BATTLEFIELD, playerB, "Elvish Mystic");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        cast("Wolf in _____ Clothing");
        setChoice(playerA, "Ancestral");
        addTarget(playerA, "Elvish Mystic^Hill Giant");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Wolf in Ancestral Clothing", 1);
        assertGraveyardCount(playerB, "Elvish Mystic", 1);
        assertPowerToughness(playerB, "Hill Giant", 2, 2);
    }

    @Test
    public void testBlankBallsOfFire() {
        ready(HOT_DOG);
        addCard(Zone.HAND, playerA, "_____ Balls of Fire");
        cast("_____ Balls of Fire");
        setChoice(playerA, "Hot Dog");
        addTarget(playerA, playerB);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Hot Dog Balls of Fire", 1);
        assertLife(playerB, 20 - 2);
    }

    @Test
    public void testProficientPyrodancer() {
        ready(HOT_DOG);
        addCard(Zone.HAND, playerA, "Proficient Pyrodancer");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        cast("Proficient Pyrodancer");
        setChoice(playerA, "Grizzly Bears");
        setChoice(playerA, "Art");
        resolve();
        activateAbility(1, MAIN, playerA, "{2}{R}: Another", "Grizzly Bears");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Grizzly Bears", 4, 2);
        assertAbility(playerA, "Grizzly Bears", new MenaceAbility(false), true);
    }

    @Test
    public void testRoxi() {
        ready(HOT_DOG);
        addCard(Zone.HAND, playerA, "Roxi, Publicist to the Stars");
        addCard(Zone.HAND, playerA, "Murder");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        cast("Roxi, Publicist to the Stars");
        setChoice(playerA, "Grizzly Bears");
        setChoice(playerA, "Art");
        setChoice(playerA, "Roxi, Publicist to the Stars");
        setChoice(playerA, "Art");
        resolve();
        checkPT("two permanents", 1, MAIN, playerA, "Roxi, Publicist to the Stars", 2, 4);
        castSpell(1, MAIN, playerA, "Murder", "Grizzly Bears");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Roxi, Publicist to the Stars", 2, 4);
    }

    @Test
    public void testBlankBirdGetsTheWorm() {
        ready(HOT_DOG);
        addCard(Zone.HAND, playerA, "_____ Bird Gets the Worm");
        cast("_____ Bird Gets the Worm");
        setChoice(playerA, "Minotaur");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Minotaur Bird Gets the Worm", 1);
        assertLife(playerA, 20 + 4);
    }

    /** It deals as much as there was when it left. */
    @Test
    public void testBlankBallsOfFireGone() {
        ready(HOT_DOG);
        addCard(Zone.HAND, playerA, "_____ Balls of Fire");
        addCard(Zone.HAND, playerA, "Boomerang");
        cast("_____ Balls of Fire");
        setChoice(playerA, "Hot Dog");
        addTarget(playerA, playerB);
        castSpell(1, MAIN, playerA, "Boomerang", "Hot Dog Balls of Fire", "Whenever you put a sticker");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertHandCount(playerA, "_____ Balls of Fire", 1);
        assertLife(playerB, 20 - 2);
    }

    /** Another object, with the size that is printed on it. */
    @Test
    public void testAmbassadorComesBack() {
        ready(PIRATE, HOT_DOG);
        addCard(Zone.BATTLEFIELD, playerA, "Ambassador Blorpityblorpboop");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.HAND, playerA, "Cloudshift");
        stick("Hill Giant", StickerKind.SIZE, "{TK}{TK}{TK}: 3/6");
        setChoice(playerA, true);
        checkPT("as big", 1, PhaseStep.DECLARE_ATTACKERS, playerA, "Ambassador Blorpityblorpboop", 3, 6);
        castSpell(1, PhaseStep.POSTCOMBAT_MAIN, playerA, "Cloudshift", "Ambassador Blorpityblorpboop");
        setChoice(playerA, TestPlayer.CHOICE_SKIP);
        stopAt(1, PhaseStep.END_TURN);

        assertPowerToughness(playerA, "Ambassador Blorpityblorpboop", 3, 3);
    }

    /** What is phased out isn't there. */
    @Test
    public void testAmbassadorWithoutWhatIsPhasedOut() {
        ready(PIRATE, HOT_DOG);
        addCard(Zone.BATTLEFIELD, playerA, "Ambassador Blorpityblorpboop");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Reality Ripple");
        stick("Hill Giant", StickerKind.SIZE, "{TK}{TK}{TK}: 3/6");
        stick("Grizzly Bears", StickerKind.SIZE, "{TK}{TK}: 1/4");
        castSpell(1, MAIN, playerA, "Reality Ripple", "Hill Giant");
        setChoice(playerA, true);
        stopAt(1, PhaseStep.DECLARE_ATTACKERS);

        assertPowerToughness(playerA, "Ambassador Blorpityblorpboop", 1, 4);
    }

    /** Cast once more it is another object, and what was on it before doesn't count. */
    @Test
    public void testBlankBallsOfFireAgain() {
        ready(HOT_DOG);
        addCard(Zone.HAND, playerA, "_____ Balls of Fire");
        addCard(Zone.HAND, playerA, "Boomerang");
        cast("_____ Balls of Fire");
        setChoice(playerA, "Hot Dog");
        addTarget(playerA, playerB);
        resolve();
        castSpell(1, MAIN, playerA, "Boomerang", "Hot Dog Balls of Fire");
        resolve();
        cast("_____ Balls of Fire");
        setChoice(playerA, "Minotaur");
        addTarget(playerA, playerB);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Minotaur Balls of Fire", 1);
        assertLife(playerB, 20 - 2 - 1);
    }

    /** A token that is gone had the stickers as well. */
    @Test
    public void testBlankBallsOfFireTokenGone() {
        ready(HOT_DOG);
        addCard(Zone.BATTLEFIELD, playerA, "_____ Balls of Fire");
        addCard(Zone.HAND, playerA, "Flash Photography");
        addCard(Zone.HAND, playerA, "Boomerang");
        castSpell(1, MAIN, playerA, "Flash Photography", "_____ Balls of Fire");
        setChoice(playerA, "Hot Dog");
        addTarget(playerA, playerB);
        castSpell(1, MAIN, playerA, "Boomerang", "Hot Dog Balls of Fire", "Whenever you put a sticker");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Hot Dog Balls of Fire", 0);
        assertLife(playerB, 20 - 2);
    }
}
