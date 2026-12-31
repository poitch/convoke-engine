package convoke.test;

import convoke.Look;
import java.util.ArrayList;
import java.util.List;
import mage.abilities.Ability;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.abilities.effects.common.PlaneswalkEffect;
import mage.abilities.keyword.HasteAbility;
import mage.abilities.mana.ActivatedManaAbilityImpl;
import mage.cards.Card;
import mage.constants.CardType;
import mage.constants.EmptyNames;
import mage.constants.Outcome;
import mage.constants.PhaseStep;
import mage.constants.Planes;
import mage.constants.SubType;
import mage.constants.Zone;
import mage.counters.CounterType;
import mage.game.Game;
import mage.game.command.Plane;
import mage.game.permanent.Permanent;
import mage.players.PlayerImpl;
import org.junit.Assert;
import org.junit.Test;
import org.mage.test.player.TestPlayer;

/** Cards that XMage has some code for, and has switched off. */
public class SwitchedOffTest extends RichTestBase {

    private static final String FACE_DOWN = EmptyNames.FACE_DOWN_CREATURE.getTestCommand();
    private static final String SKIP = TestPlayer.CHOICE_SKIP;
    private static final String NAMELESS = EmptyNames.FACE_DOWN_CREATURE.getObjectName();

    /** B's library, the last one on top. */
    private void library(TestPlayer player, String... cards) {
        skipInitShuffling();
        removeAllCardsFromLibrary(player);
        for (String card : cards) {
            addCard(Zone.LIBRARY, player, card);
        }
    }

    private void cyberman(Permanent permanent, int size) {
        Assert.assertTrue(permanent.isFaceDown(currentGame));
        Assert.assertTrue(permanent.isArtifact(currentGame));
        Assert.assertTrue(permanent.isCreature(currentGame));
        Assert.assertTrue(permanent.hasSubtype(SubType.CYBERMAN, currentGame));
        Assert.assertEquals(size, permanent.getPower().getValue());
        Assert.assertEquals(size, permanent.getToughness().getValue());
    }

    // --- Cybermen

    @Test
    public void testCyberConversion() {
        ready();
        addCard(Zone.HAND, playerA, "Cyber Conversion");
        addCard(Zone.BATTLEFIELD, playerB, "Serra Angel");
        cast("Cyber Conversion", "Serra Angel");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerB, "Serra Angel", 0);
        cyberman(permanent(playerB, NAMELESS), 2);
        Assert.assertFalse(permanent(playerB, NAMELESS).hasSubtype(SubType.ANGEL, currentGame));
    }

    /** It has morph under all that, so it can be turned up again. */
    @Test
    public void testCyberConversionOfOneWithMorph() {
        ready();
        addCard(Zone.HAND, playerA, "Cyber Conversion");
        addCard(Zone.BATTLEFIELD, playerA, "Battering Craghorn");
        cast("Cyber Conversion", "Battering Craghorn");
        resolve();
        activateAbility(1, MAIN, playerA, "{1}{R}{R}: Turn this face-down permanent face up.");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Battering Craghorn", 3, 1);
        assertNotType("Battering Craghorn", CardType.ARTIFACT);
        assertNotSubtype("Battering Craghorn", SubType.CYBERMAN);
    }

    @Test
    public void testCybership() {
        ready();
        library(playerB, "Forest", "Forest", "Grizzly Bears", "Lightning Bolt");
        addCard(Zone.BATTLEFIELD, playerA, "Cybership");
        addCard(Zone.BATTLEFIELD, playerA, "Craw Wurm");
        activateAbility(1, MAIN, playerA, "Crew 4");
        setChoice(playerA, "Craw Wurm");
        attack(1, playerA, "Cybership");
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertLife(playerB, 12);
        assertPermanentCount(playerA, FACE_DOWN, 2);
        cyberman(permanent(playerA, NAMELESS), 2);
        assertLibraryCount(playerB, 2);
    }

    @Test
    public void testTheCyberController() {
        ready();
        library(playerB, "Forest", "Forest", "Grizzly Bears", "Lightning Bolt", "Serra Angel");
        addCard(Zone.HAND, playerA, "The Cyber-Controller");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        cast("The Cyber-Controller");
        setChoice(playerA, "X=3");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, 1);
        assertGraveyardCount(playerB, "Lightning Bolt", 1);
        assertPermanentCount(playerA, FACE_DOWN, 2);
        cyberman(permanent(playerA, NAMELESS), 3);
        assertPowerToughness(playerA, "The Cyber-Controller", 3, 3);
        assertPowerToughness(playerA, "Hill Giant", 3, 3);
    }

    @Test
    public void testDeathInHeaven() {
        ready();
        addCard(Zone.HAND, playerA, "Death in Heaven");
        addCard(Zone.GRAVEYARD, playerB, "Serra Angel");
        addCard(Zone.GRAVEYARD, playerB, "Lightning Bolt");
        cast("Death in Heaven");
        addTarget(playerA, playerB);
        checkExileCount("exiled", 1, PhaseStep.BEGIN_COMBAT, playerB, "Serra Angel", 1);
        addTarget(playerA, playerB);
        stopAt(5, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerA, "Death in Heaven", 1);
        assertExileCount(playerB, "Lightning Bolt", 1);
        assertExileCount(playerB, "Serra Angel", 0);
        cyberman(permanent(playerA, NAMELESS), 2);
    }

    private void missy(boolean damage) {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Missy");
        addCard(Zone.HAND, playerA, "Lightning Bolt", 2);
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        addPlane(playerA, Planes.PLANE_PANOPTICON);
        cast("Lightning Bolt", "Hill Giant");
        resolve();
        cast("Lightning Bolt", "Memnite");
        setChoice(playerB, damage);
        stopAt(2, PhaseStep.UPKEEP);

        assertGraveyardCount(playerB, "Memnite", 1);
        cyberman(permanent(playerA, NAMELESS), 2);
        Assert.assertTrue(permanent(playerA, NAMELESS).isTapped());
        assertLife(playerB, damage ? 19 : 20);
        assertHandCount(playerA, damage ? 0 : 1 + 1);
    }

    @Test
    public void testMissyDealsDamage() {
        missy(true);
    }

    @Test
    public void testMissyAndChaos() {
        missy(false);
    }

    // --- Text boxes

    @Test
    public void testDeadpool() {
        ready();
        addCard(Zone.HAND, playerA, "Deadpool, Trading Card");
        addCard(Zone.BATTLEFIELD, playerB, "Elvish Visionary");
        addCard(Zone.BATTLEFIELD, playerB, "Swamp", 3);
        cast("Deadpool, Trading Card");
        setChoice(playerA, "Elvish Visionary");
        checkHandCount("the Visionary's ability", 1, PhaseStep.BEGIN_COMBAT, playerA, 1);
        checkLife("Deadpool's upkeep", 2, MAIN, playerB, 17);
        activateAbility(2, MAIN, playerB, "{3}, Sacrifice");
        checkLife("no longer Deadpool's", 3, MAIN, playerA, 20);
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, "Elvish Visionary", 1);
        assertHandCount(playerA, 1 + 1 + 1);
        assertPowerToughness(playerA, "Deadpool, Trading Card", 5, 3);
    }

    @Test
    public void testDeadpoolGone() {
        ready();
        addCard(Zone.HAND, playerA, "Deadpool, Trading Card");
        addCard(Zone.HAND, playerA, "Murder");
        addCard(Zone.BATTLEFIELD, playerB, "Serra Angel");
        cast("Deadpool, Trading Card");
        setChoice(playerA, "Serra Angel");
        resolve();
        checkAbility("flies", 1, MAIN, playerA, "Deadpool, Trading Card", mage.abilities.keyword.FlyingAbility.class, true);
        cast("Murder", "Deadpool, Trading Card");
        stopAt(2, PhaseStep.PRECOMBAT_MAIN);

        assertGraveyardCount(playerA, "Deadpool, Trading Card", 1);
        assertAbility(playerB, "Serra Angel", mage.abilities.keyword.FlyingAbility.getInstance(), false);
        assertLife(playerB, 17);
    }

    @Test
    public void testDeadpoolKeepsHisOwn() {
        ready();
        addCard(Zone.HAND, playerA, "Deadpool, Trading Card");
        addCard(Zone.BATTLEFIELD, playerB, "Serra Angel");
        cast("Deadpool, Trading Card");
        setChoice(playerA, SKIP);
        activateAbility(3, MAIN, playerA, "{3}, Sacrifice");
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertLife(playerA, 17);
        assertHandCount(playerB, 2);
        assertGraveyardCount(playerA, "Deadpool, Trading Card", 1);
    }

    @Test
    public void testPsychicPaper() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Psychic Paper");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Mountain");
        addCard(Zone.BATTLEFIELD, playerB, "Wall of Wood");
        addCard(Zone.HAND, playerB, "Lightning Bolt");
        activateAbility(1, MAIN, playerA, "Equip", "Grizzly Bears");
        setChoice(playerA, "Hill Giant");
        setChoice(playerA, "Goblin");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite");
        runCode("blocks", 1, PhaseStep.BEGIN_COMBAT, playerA, (info, player, game) -> {
            Permanent wall = game.getBattlefield().getAllActivePermanents(playerB.getId()).stream().filter(p -> p.getName().equals("Wall of Wood")).findFirst().get();
            for (Permanent creature : game.getBattlefield().getAllActivePermanents(player.getId())) {
                if (creature.isCreature(game)) {
                    Assert.assertEquals(creature.getName(), !creature.getName().equals("Hill Giant"), wall.canBlock(creature.getId(), game));
                }
            }
        });
        attack(1, playerA, "Hill Giant");
        castSpell(1, PhaseStep.POSTCOMBAT_MAIN, playerB, "Lightning Bolt", "Hill Giant");
        setChoice(playerB, false); // {1} for ward
        stopAt(1, PhaseStep.END_TURN);

        assertLife(playerB, 18);
        assertGraveyardCount(playerB, "Lightning Bolt", 1);
        assertPermanentCount(playerA, "Grizzly Bears", 0);
        assertPowerToughness(playerA, "Hill Giant", 2, 2);
        assertSubtype("Hill Giant", SubType.GOBLIN);
        assertNotSubtype("Hill Giant", SubType.BEAR);
    }

    // --- Doctors, their friends and their enemies

    @Test
    public void testTheWarDoctor() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "The War Doctor");
        addCard(Zone.HAND, playerA, "Swords to Plowshares", 2);
        addCard(Zone.HAND, playerA, "Raise the Alarm");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Mons's Goblin Raiders");
        cast("Swords to Plowshares", "Hill Giant");
        resolve();
        checkPermanentCounters("a card", 1, MAIN, playerA, "The War Doctor", CounterType.TIME, 1);
        cast("Raise the Alarm");
        resolve();
        cast("Swords to Plowshares", "Soldier Token");
        resolve();
        checkPermanentCounters("a token is no card", 1, MAIN, playerA, "The War Doctor", CounterType.TIME, 1);
        attack(1, playerA, "The War Doctor");
        addTarget(playerA, "Mons's Goblin Raiders");
        stopAt(1, PhaseStep.DECLARE_BLOCKERS);

        assertExileCount(playerB, "Mons's Goblin Raiders", 1);
        assertCounterCount(playerA, "The War Doctor", CounterType.TIME, 2);
    }

    @Test
    public void testTheWarDoctorSeesThemPhaseOut() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "The War Doctor");
        addCard(Zone.HAND, playerB, "Teferi's Protection");
        addCard(Zone.BATTLEFIELD, playerB, "Plains", 3);
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant", 2);
        castSpell(1, MAIN, playerB, "Teferi's Protection");
        setChoice(playerA, "Whenever one or more other permanents");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        // Once for all that phased out, and once for the spell that exiled itself.
        assertCounterCount(playerA, "The War Doctor", CounterType.TIME, 2);
    }

    @Test
    public void testDoomsdayConfluence() {
        ready();
        addCard(Zone.HAND, playerA, "Doomsday Confluence");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        addCard(Zone.HAND, playerB, "Swamp");
        cast("Doomsday Confluence");
        setChoice(playerA, "X=7");
        for (String mode : new String[]{"1", "2", "2", "2", "2", "2", "3"}) {
            setModeChoice(playerA, mode);
        }
        setChoice(playerB, "Hill Giant");
        addTarget(playerB, "Swamp");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        long tapped = currentGame.getBattlefield().getAllActivePermanents(playerA.getId()).stream().filter(Permanent::isTapped).count();
        Assert.assertEquals("{X}{X}{B}", 7 + 7 + 1, tapped);
        assertPermanentCount(playerA, "Dalek Token", 5);
        assertPermanentCount(playerB, "Memnite", 1);
        assertGraveyardCount(playerB, "Hill Giant", 1);
        assertGraveyardCount(playerB, "Swamp", 1);
    }

    @Test
    public void testDoomsdayConfluenceForNothing() {
        ready();
        addCard(Zone.HAND, playerA, "Doomsday Confluence");
        cast("Doomsday Confluence");
        setChoice(playerA, "X=0");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerA, "Doomsday Confluence", 1);
        assertPermanentCount(playerA, "Dalek Token", 0);
    }

    @Test
    public void testTheForetoldSoldier() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.BATTLEFIELD, playerA, "The Foretold Soldier");
        attack(1, playerA, "The Foretold Soldier");
        checkExileCount("foretold", 1, PhaseStep.POSTCOMBAT_MAIN, playerA, "The Foretold Soldier", 1);
        checkPermanentCount("and gone", 1, PhaseStep.POSTCOMBAT_MAIN, playerA, "The Foretold Soldier", 0);
        checkPlayableAbility("on a later turn", 1, PhaseStep.POSTCOMBAT_MAIN, playerA, "Foretell {1}{G}", false);
        activateAbility(3, MAIN, playerA, "Foretell {1}{G}");
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertLife(playerB, 14);
        assertPermanentCount(playerA, "The Foretold Soldier", 1);
        assertTappedCount("Forest", true, 2);
    }

    @Test
    public void testTheForetoldSoldierMustBeBlocked() {
        addCard(Zone.BATTLEFIELD, playerA, "The Foretold Soldier");
        addCard(Zone.BATTLEFIELD, playerB, "Wall of Wood");
        attack(1, playerA, "The Foretold Soldier");
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertLife(playerB, 20);
        assertGraveyardCount(playerB, "Wall of Wood", 1);
        assertExileCount(playerA, "The Foretold Soldier", 1);
        assertPermanentCount(playerA, "The Foretold Soldier", 0);
    }

    /** It goes into exile, and that once. */
    @Test
    public void testTheForetoldSoldierMovesOnce() {
        addCard(Zone.BATTLEFIELD, playerA, "The Foretold Soldier");
        addCard(Zone.BATTLEFIELD, playerA, "The War Doctor");
        attack(1, playerA, "The Foretold Soldier");
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertExileCount(playerA, "The Foretold Soldier", 1);
        assertCounterCount(playerA, "The War Doctor", CounterType.TIME, 1);
    }

    /** What is foretold is the card, for the cost it has itself. */
    @Test
    public void testSomethingElseAsTheForetoldSoldier() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Augury Raven");
        addCard(Zone.BATTLEFIELD, playerB, "The Foretold Soldier");
        addCard(Zone.BATTLEFIELD, playerB, "Wall of Wood");
        addCard(Zone.HAND, playerA, "Cytoshape");
        cast("Cytoshape", "Augury Raven");
        setChoice(playerA, "The Foretold Soldier");
        attack(1, playerA, "The Foretold Soldier");
        block(1, playerB, "Wall of Wood", "The Foretold Soldier");
        checkExileCount("foretold", 1, PhaseStep.POSTCOMBAT_MAIN, playerA, "Augury Raven", 1);
        checkPlayableAbility("not for the Soldier's", 3, MAIN, playerA, "Foretell {1}{G}", false);
        activateAbility(3, MAIN, playerA, "Foretell {1}{U}");
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Augury Raven", 1);
    }

    @Test
    public void testTheCelestialToymaker() {
        ready();
        library(playerA, "Forest", "Forest", "Grizzly Bears", "Lightning Bolt", "Serra Angel");
        addCard(Zone.BATTLEFIELD, playerA, "The Celestial Toymaker");
        attack(1, playerA, "The Celestial Toymaker");
        setChoice(playerA, "Grizzly Bears^Serra Angel");
        setChoice(playerA, SKIP);
        setChoice(playerB, true);
        stopAt(2, PhaseStep.UPKEEP);

        assertHandCount(playerA, "Grizzly Bears", 1);
        assertHandCount(playerA, "Serra Angel", 1);
        assertExileCount(playerA, "Lightning Bolt", 1);
        for (Card card : playerA.getHand().getCards(currentGame)) {
            Assert.assertFalse(card.isFaceDown(currentGame));
        }
        assertLife(playerB, 20 - 2 - 2);
    }

    @Test
    public void testTheCelestialToymakerCountsWhatOthersDo() {
        ready();
        library(playerA, "Forest", "Forest", "Island", "Swamp", "Mountain", "Plains", "Forest");
        addCard(Zone.BATTLEFIELD, playerA, "The Celestial Toymaker");
        addCard(Zone.HAND, playerA, "Fact or Fiction");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        cast("Fact or Fiction");
        setChoice(playerB, "Island^Swamp");
        setChoice(playerB, SKIP); // the test player takes the first pile
        resolve();
        castSpell(1, MAIN, playerA, "Lightning Bolt", playerB);
        stopAt(2, PhaseStep.UPKEEP);

        assertHandCount(playerA, 2);
        assertLife(playerB, 20 - 3 - 2);
    }

    @Test
    public void testTheCelestialToymakerCountsAChoiceBetweenPiles() {
        addCard(Zone.BATTLEFIELD, playerA, "The Celestial Toymaker");
        // Whatever it is for, it is one spell or ability that asks for it.
        runCode("choose twice", 1, MAIN, playerA, (info, player, game) -> {
            playerB.choosePile(Outcome.Neutral, "This one?", new ArrayList<>(), new ArrayList<>(), game);
            playerB.choosePile(Outcome.Neutral, "This one?", new ArrayList<>(), new ArrayList<>(), game);
        });
        stopAt(2, PhaseStep.UPKEEP);

        assertLife(playerB, 20 - 2);
    }

    @Test
    public void testTheCelestialToymakerDoesNotCountATakenCard() {
        ready();
        library(playerA, "Forest", "Forest", "Island", "Swamp", "Mountain", "Plains", "Forest");
        addCard(Zone.BATTLEFIELD, playerA, "The Celestial Toymaker");
        addCard(Zone.HAND, playerA, "Mangara's Tome");
        cast("Mangara's Tome");
        addTarget(playerA, "Forest^Forest^Island^Swamp^Mountain");
        // The pile is made this turn, and a card is taken from it in the same one.
        resolve();
        activateAbility(1, MAIN, playerA, "{2}:");
        stopAt(2, PhaseStep.UPKEEP);

        assertLife(playerB, 20 - 2);
    }

    @Test
    public void testTheCelestialToymakerCountsAGuessAsSomethingEnters() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "The Celestial Toymaker");
        addCard(Zone.HAND, playerA, "Six-y Beast");
        cast("Six-y Beast");
        setChoiceAmount(playerA, 6);
        setChoiceAmount(playerB, 1);
        stopAt(2, PhaseStep.UPKEEP);

        assertPermanentCount(playerA, "Six-y Beast", 1);
        assertLife(playerB, 20 - 2);
    }

    private static void planeswalk(TestPlayer player, Game game) {
        Ability source = new SimpleStaticAbility(new InfoEffect(""));
        source.setControllerId(player.getId());
        new PlaneswalkEffect(false).apply(game, source);
    }

    @Test
    public void testSusanForeman() {
        setStrictChooseMode(true);
        addPlane(playerA, Planes.PLANE_THE_DARK_BARONY);
        addCard(Zone.BATTLEFIELD, playerA, "Susan Foreman");
        runCode("all but two were seen", 1, MAIN, playerA, (info, player, game) -> {
            for (Planes type : Planes.values()) {
                Plane plane = Plane.createPlane(type);
                if (type != Planes.PLANE_NAYA && type != Planes.PLANE_BANT && !game.getState().getSeenPlanes().contains(plane.getName())) {
                    game.getState().getSeenPlanes().add(plane.getName());
                }
            }
            planeswalk(player, game);
        });
        setChoice(playerA, "Plane - Bant");
        activateManaAbility(1, MAIN, playerA, "{T}: Add {G}");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        Assert.assertEquals("Plane - Bant", currentGame.getState().getCurrentPlane().getName());
        assertTapped("Susan Foreman", true);
    }

    @Test
    public void testDontBlink() {
        ready();
        addCard(Zone.HAND, playerA, "Don't Blink");
        addCard(Zone.HAND, playerA, "Cloudshift");
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        addCard(Zone.EXILED, playerA, "Misthollow Griffin");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        cast("Don't Blink");
        resolve();
        cast("Cloudshift", "Hill Giant");
        resolve();
        cast("Misthollow Griffin");
        resolve();
        cast("Grizzly Bears");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertLibraryCount(playerA, "Hill Giant", 1);
        assertLibraryCount(playerA, "Misthollow Griffin", 1);
        assertGraveyardCount(playerA, "Misthollow Griffin", 0);
        assertPermanentCount(playerA, "Grizzly Bears", 1);
    }

    @Test
    public void testDontBlinkEnds() {
        ready();
        addCard(Zone.HAND, playerA, "Don't Blink");
        addCard(Zone.EXILED, playerA, "Misthollow Griffin");
        cast("Don't Blink");
        castSpell(3, MAIN, playerA, "Misthollow Griffin");
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Misthollow Griffin", 1);
    }

    @Test
    public void testThePandorica() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "The Pandorica");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        activateAbility(1, MAIN, playerA, "{1}{W}, {T}: ", "Hill Giant");
        checkPermanentCount("gone", 1, PhaseStep.BEGIN_COMBAT, playerA, playerB, "Hill Giant", 0);
        checkPermanentCount("still gone", 2, MAIN, playerB, "Hill Giant", 0);
        setChoice(playerA, false); // keep it tapped
        checkPermanentCount("and again", 4, MAIN, playerB, "Hill Giant", 0);
        setChoice(playerA, true);
        stopAt(5, PhaseStep.PRECOMBAT_MAIN);

        assertPermanentCount(playerB, "Hill Giant", 1);
        assertTapped("The Pandorica", false);
    }

    @Test
    public void testThePandoricaDestroyed() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "The Pandorica");
        addCard(Zone.HAND, playerA, "Disenchant");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        activateAbility(1, MAIN, playerA, "{1}{W}, {T}: ", "Hill Giant");
        resolve();
        cast("Disenchant", "The Pandorica");
        waitStackResolved(1, MAIN, 1);
        checkPermanentCount("the ability is on the stack", 1, MAIN, playerA, playerB, "Hill Giant", 0);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerB, "Hill Giant", 1);
    }

    @Test
    public void testTheMoment() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "The Moment");
        addCard(Zone.HAND, playerA, "Disenchant");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        activateAbility(1, MAIN, playerA, "{2}, {T}: ", "Hill Giant");
        checkPermanentCount("still gone", 3, MAIN, playerA, "Hill Giant", 0);
        checkPermanentCounters("two turns", 3, MAIN, playerA, "The Moment", CounterType.TIME, 2);
        castSpell(3, MAIN, playerA, "Disenchant", "The Moment");
        waitStackResolved(3, MAIN, 1);
        checkPermanentCount("back at once", 3, MAIN, playerA, "Hill Giant", 1);
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Hill Giant", 1);
    }

    @Test
    public void testTheMomentDestroys() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "The Moment");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite");
        addCard(Zone.BATTLEFIELD, playerB, "Mons's Goblin Raiders");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Forest");
        activateAbility(1, MAIN, playerA, "{3}, {T}: ");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerA, "Memnite", 1);
        assertGraveyardCount(playerA, "The Moment", 1);
        assertGraveyardCount(playerB, "Mons's Goblin Raiders", 1);
        assertPermanentCount(playerB, "Grizzly Bears", 1);
        assertPermanentCount(playerB, "Forest", 1);
    }

    // --- The others

    @Test
    public void testHeirloomEpic() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "Heirloom Epic");
        addCard(Zone.BATTLEFIELD, playerA, "Island");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite", 5);
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        setChoice(playerA, "Memnite", 3);
        setChoice(playerA, SKIP);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertHandCount(playerA, 1);
        assertTappedCount("Memnite", true, 3);
        assertTappedCount("Island", true, 1);
    }

    @Test
    public void testHeirloomEpicNeedsEnough() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "Heirloom Epic");
        addCard(Zone.BATTLEFIELD, playerA, "Island");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite", 2);
        checkPlayableAbility("three of four", 1, MAIN, playerA, "{4}, {T}: ", false);
        stopAt(1, PhaseStep.BEGIN_COMBAT);
    }

    @Test
    public void testDurnan() {
        setStrictChooseMode(true);
        library(playerA, "Forest", "Forest", "Forest", "Island", "Swamp", "Craw Wurm", "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerA, "Durnan of the Yawning Portal");
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 5);
        attack(1, playerA, "Durnan of the Yawning Portal");
        setChoice(playerA, "Craw Wurm");
        setChoice(playerA, "Island");
        setChoice(playerA, "Swamp");
        castSpell(1, PhaseStep.POSTCOMBAT_MAIN, playerA, "Craw Wurm");
        stopAt(1, PhaseStep.END_TURN);

        assertPermanentCount(playerA, "Craw Wurm", 1);
        assertTappedCount("Forest", true, 5);
        assertLibraryCount(playerA, 6);
        assertExileCount(playerA, 0);
    }

    @Test
    public void testAlaundo() {
        ready();
        library(playerA, "Forest", "Forest", "Forest", "Forest", "Forest", "Forest", "Forest");
        addCard(Zone.BATTLEFIELD, playerA, "Alaundo the Seer");
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        activateAbility(1, MAIN, playerA, "{T}: Draw a card, then exile");
        setChoice(playerA, "Grizzly Bears");
        checkExileCount("exiled", 1, PhaseStep.BEGIN_COMBAT, playerA, "Grizzly Bears", 1);
        activateAbility(3, MAIN, playerA, "{T}: Draw a card, then exile");
        setChoice(playerA, "Forest");
        checkExileCount("one is left", 3, PhaseStep.BEGIN_COMBAT, playerA, "Grizzly Bears", 1);
        activateAbility(5, MAIN, playerA, "{T}: Draw a card, then exile");
        setChoice(playerA, "Forest");
        setChoice(playerA, true); // cast it
        attack(5, playerA, "Grizzly Bears");
        stopAt(5, PhaseStep.POSTCOMBAT_MAIN);

        assertPermanentCount(playerA, "Grizzly Bears", 1);
        assertAbility(playerA, "Grizzly Bears", HasteAbility.getInstance(), true);
        assertLife(playerB, 18);
        assertExileCount(playerA, "Forest", 2);
    }

    @Test
    public void testPiracy() {
        setStrictChooseMode(true);
        addCard(Zone.HAND, playerA, "Piracy");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        addCard(Zone.BATTLEFIELD, playerA, "Island", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Dragon Whelp");
        addCard(Zone.BATTLEFIELD, playerB, "Mountain", 2);
        checkPlayableAbility("not before", 1, MAIN, playerA, "{T}: Add {R}", false);
        cast("Piracy");
        resolve();
        activateManaAbility(1, MAIN, playerA, "{T}: Add {R}");
        castSpell(1, MAIN, playerA, "Lightning Bolt", playerB);
        checkPlayableAbility("only that turn", 2, PhaseStep.UPKEEP, playerA, "{T}: Add {R}", false);
        checkPlayableAbility("nor the next", 3, MAIN, playerA, "{T}: Add {R}", false);
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertLife(playerB, 17);
        assertGraveyardCount(playerA, "Lightning Bolt", 1);
    }

    @Test
    public void testPiracyIsForSpells() {
        setStrictChooseMode(true);
        addCard(Zone.HAND, playerA, "Piracy");
        addCard(Zone.BATTLEFIELD, playerA, "Island", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Dragon Whelp");
        addCard(Zone.BATTLEFIELD, playerB, "Mountain");
        cast("Piracy");
        resolve();
        activateManaAbility(1, MAIN, playerA, "{T}: Add {R}");
        checkPlayableAbility("no fire", 1, MAIN, playerA, "{R}: ", false);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertTappedCount("Mountain", true, 1);
    }

    /** What a player is offered to pay with: B's Mountain for a spell, and not for the Whelp's fire. */
    @Test
    public void testPiracyOffersTheirLands() {
        setStrictChooseMode(true);
        addCard(Zone.HAND, playerA, "Piracy");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        addCard(Zone.BATTLEFIELD, playerA, "Island", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Dragon Whelp");
        addCard(Zone.BATTLEFIELD, playerB, "Mountain");
        runCode("not before", 1, MAIN, playerA, (info, player, game) -> offers(player, game, 0, 0));
        cast("Piracy");
        resolve();
        runCode("only for spells", 1, MAIN, playerA, (info, player, game) -> offers(player, game, 1, 0));
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerA, "Piracy", 1);
    }

    private void offers(TestPlayer player, Game game, int spell, int ability) {
        Ability bolt = null;
        for (Card card : player.getHand().getCards(game)) {
            if (card.getName().equals("Lightning Bolt")) {
                bolt = card.getSpellAbility();
            }
        }
        Ability fire = null;
        for (Ability each : permanent(playerA, "Dragon Whelp").getAbilities(game)) {
            if (each instanceof SimpleActivatedAbility) {
                fire = each;
            }
        }
        Assert.assertEquals(spell, theirs(player, bolt, game));
        Assert.assertEquals(ability, theirs(player, fire, game));
    }

    private int theirs(TestPlayer player, Ability paying, Game game) {
        int count = 0;
        for (ActivatedManaAbilityImpl source : Look.sources((PlayerImpl) player.getRealPlayer(), paying, paying.getManaCosts(), game)) {
            if (game.getPermanent(source.getSourceId()).isControlledBy(playerB.getId())) {
                count++;
            }
        }
        return count;
    }

    @Test
    public void testEkunduCyclops() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "Ekundu Cyclops");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        attack(3, playerA, "Grizzly Bears");
        checkLife("stays at home", 2, MAIN, playerB, 20);
        stopAt(3, PhaseStep.POSTCOMBAT_MAIN);

        assertLife(playerB, 20 - 2 - 3);
    }

    private void giant(boolean aimed) {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "Cunning Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        attack(1, playerA, "Cunning Giant");
        setChoice(playerA, aimed);
        if (aimed) {
            setChoice(playerA, "Hill Giant");
        }
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertGraveyardCount(playerB, "Hill Giant", aimed ? 1 : 0);
        assertLife(playerB, aimed ? 20 : 16);
    }

    @Test
    public void testCunningGiant() {
        giant(true);
    }

    @Test
    public void testCunningGiantForThePlayer() {
        giant(false);
    }

    /** Both deal damage at the same time, also when the one aimed at blocks another. */
    @Test
    public void testCunningGiantAndABlocker() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "Cunning Giant");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        attack(1, playerA, "Cunning Giant");
        attack(1, playerA, "Grizzly Bears");
        block(1, playerB, "Hill Giant", "Grizzly Bears");
        setChoice(playerA, true);
        setChoice(playerA, "Hill Giant");
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertGraveyardCount(playerB, "Hill Giant", 1);
        assertGraveyardCount(playerA, "Grizzly Bears", 1);
        assertLife(playerB, 20);
    }

    /** It dealt the Giant no damage, so whatever kills it later does not exile it. */
    @Test
    public void testTheWarDoctorDealsNothing() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "The War Doctor");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.HAND, playerA, "Murder");
        attack(1, playerA, "The War Doctor");
        addTarget(playerA, "Hill Giant");
        castSpell(1, PhaseStep.POSTCOMBAT_MAIN, playerA, "Murder", "Hill Giant");
        stopAt(1, PhaseStep.END_TURN);

        assertGraveyardCount(playerB, "Hill Giant", 1);
        assertExileCount(playerB, 0);
    }

    /** Nobody but its owner is told what was in the face-down pile. */
    @Test
    public void testTheCelestialToymakerShowsNoFaceDownPile() {
        ready();
        library(playerA, "Forest", "Forest", "Grizzly Bears", "Lightning Bolt", "Serra Angel");
        addCard(Zone.BATTLEFIELD, playerA, "The Celestial Toymaker");
        List<String> told = listen(1, PhaseStep.UPKEEP);
        attack(1, playerA, "The Celestial Toymaker");
        setChoice(playerA, "Grizzly Bears^Serra Angel");
        setChoice(playerA, SKIP);
        setChoice(playerB, true);
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertHandCount(playerA, "Grizzly Bears", 1);
        Assert.assertTrue(told.stream().anyMatch(each -> each.contains("Lightning Bolt")));
        Assert.assertFalse(told.stream().anyMatch(each -> each.contains("Grizzly Bears")));
    }

    /** The legend rule aside, so that the copy stays. */
    @Test
    public void testDeadpoolToken() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Mirror Gallery");
        addCard(Zone.HAND, playerA, "Deadpool, Trading Card");
        addCard(Zone.HAND, playerA, "Cackling Counterpart");
        addCard(Zone.BATTLEFIELD, playerB, "Serra Angel");
        cast("Deadpool, Trading Card");
        setChoice(playerA, SKIP);
        resolve();
        cast("Cackling Counterpart", "Deadpool, Trading Card");
        setChoice(playerA, "Serra Angel");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Deadpool, Trading Card", 2);
        assertAbility(playerB, "Serra Angel", mage.abilities.keyword.FlyingAbility.getInstance(), false);
        long flying = currentGame.getBattlefield().getAllActivePermanents(playerA.getId()).stream()
                .filter(permanent -> permanent.getAbilities(currentGame).contains(mage.abilities.keyword.FlyingAbility.getInstance())).count();
        Assert.assertEquals("those that fly", 1, flying);
    }

    /** To pay with it, a player would have to sacrifice somebody else's land. */
    @Test
    public void testPiracyDoesNotSacrifice() {
        setStrictChooseMode(true);
        addCard(Zone.HAND, playerA, "Piracy");
        addCard(Zone.BATTLEFIELD, playerA, "Island", 2);
        addCard(Zone.BATTLEFIELD, playerB, "Crystal Vein");
        cast("Piracy");
        resolve();
        checkPlayableAbility("tapped", 1, MAIN, playerA, "{T}: Add {C}", true);
        checkPlayableAbility("sacrificed", 1, MAIN, playerA, "{T}, Sacrifice", false);
        stopAt(1, PhaseStep.BEGIN_COMBAT);
    }

    /** The Plains would enter face down, as creatures. */
    @Test
    public void testDontBlinkAtWhatEntersFaceDown() {
        ready();
        skipInitShuffling();
        addCard(Zone.HAND, playerA, "Don't Blink");
        addCard(Zone.HAND, playerA, "Become Anonymous");
        addCard(Zone.LIBRARY, playerA, "Plains", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        cast("Don't Blink");
        resolve();
        cast("Become Anonymous", "Hill Giant");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, FACE_DOWN, 0);
        assertExileCount(playerA, 0);
        assertLibraryCount(playerA, "Plains", 2);
        assertLibraryCount(playerA, "Hill Giant", 1);
    }

    @Test
    public void testDontBlinkAtWhatIsCastFaceDown() {
        ready();
        skipInitShuffling();
        addCard(Zone.HAND, playerA, "Don't Blink");
        addCard(Zone.HAND, playerA, "Reckless Impulse");
        addCard(Zone.LIBRARY, playerA, "Zoetic Cavern", 2);
        cast("Reckless Impulse");
        resolve();
        cast("Don't Blink");
        resolve();
        cast("Zoetic Cavern using Morph");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, FACE_DOWN, 0);
        assertExileCount(playerA, "Zoetic Cavern", 1);
        assertLibraryCount(playerA, "Zoetic Cavern", 1);
    }

    /** One spell counts once, however many modes it has. */
    @Test
    public void testTheCelestialToymakerCountsASpellOnce() {
        ready();
        addCard(Zone.HAND, playerA, "Expose the Culprit");
        addCard(Zone.HAND, playerA, "Zoetic Cavern");
        addCard(Zone.HAND, playerA, "The Celestial Toymaker");
        cast("Zoetic Cavern using Morph");
        resolve();
        cast("Expose the Culprit");
        setModeChoice(playerA, "1");
        setModeChoice(playerA, "2");
        addTarget(playerA, FACE_DOWN);
        resolve();
        runCode("counted", 1, MAIN, playerA, (info, player, game) -> Assert.assertEquals(1, convoke.rules.PilesWatcher.count(game)));
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Zoetic Cavern", 1);
    }

    /** The same card, and another spell. */
    @Test
    public void testTheCelestialToymakerCountsEachSpell() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 5);
        addCard(Zone.HAND, playerA, "Fact or Fiction");
        addCard(Zone.HAND, playerA, "Snapcaster Mage");
        addCard(Zone.HAND, playerA, "The Celestial Toymaker");
        cast("Fact or Fiction");
        setChoice(playerB, SKIP);
        resolve();
        cast("Snapcaster Mage");
        addTarget(playerA, "Fact or Fiction");
        resolve();
        activateAbility(1, MAIN, playerA, "Flashback");
        setChoice(playerB, SKIP);
        resolve();
        runCode("counted", 1, MAIN, playerA, (info, player, game) -> Assert.assertEquals(2, convoke.rules.PilesWatcher.count(game)));
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertExileCount(playerA, "Fact or Fiction", 1);
    }

    /** The same card cast twice, the second time from the graveyard, is two spells that have a player choose a pile. */
    @Test
    public void testTheCelestialToymakerCountsASpellCastAgain() {
        ready();
        library(playerA, "Forest", "Island", "Swamp", "Mountain", "Plains", "Forest", "Island", "Swamp", "Mountain", "Plains", "Forest");
        addCard(Zone.BATTLEFIELD, playerA, "The Celestial Toymaker");
        addCard(Zone.BATTLEFIELD, playerA, "Kess, Dissident Mage");
        addCard(Zone.HAND, playerA, "Fact or Fiction");
        cast("Fact or Fiction");
        setChoice(playerB, "Island^Swamp");
        setChoice(playerB, SKIP);
        resolve();
        cast("Fact or Fiction");
        setChoice(playerB, "Island^Swamp");
        setChoice(playerB, SKIP);
        stopAt(2, PhaseStep.UPKEEP);

        assertExileCount(playerA, "Fact or Fiction", 1);
        assertLife(playerB, 20 - 2 - 2);
    }
}
