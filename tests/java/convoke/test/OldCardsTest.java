package convoke.test;

import convoke.Look;
import convoke.rules.Paying;
import java.util.ArrayList;
import java.util.List;
import mage.Mana;
import mage.abilities.ActivatedAbility;
import mage.abilities.SpellAbility;
import mage.abilities.costs.mana.ColoredManaCost;
import mage.abilities.costs.mana.GenericManaCost;
import mage.abilities.costs.mana.ManaCost;
import mage.abilities.costs.mana.ManaCosts;
import mage.abilities.costs.mana.VariableManaCost;
import mage.cards.Card;
import mage.constants.CardType;
import mage.constants.ColoredManaSymbol;
import mage.constants.EmptyNames;
import mage.constants.ManaType;
import mage.constants.PhaseStep;
import mage.constants.Zone;
import mage.counters.Counter;
import mage.counters.CounterType;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.players.PlayerImpl;
import org.junit.Assert;
import org.junit.Test;
import org.mage.test.player.TestPlayer;

/** Cards of the first years that XMage has left out. */
public class OldCardsTest extends RichTestBase {

    private static final String FACE_DOWN = EmptyNames.FACE_DOWN_CREATURE.getTestCommand();

    @Test
    public void testMagneticWeb() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Magnetic Web");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite");
        addCard(Zone.BATTLEFIELD, playerB, "Wall of Wood");
        activateAbility(1, MAIN, playerA, "{1}, {T}: ", "Hill Giant");
        activateAbility(3, MAIN, playerA, "{1}, {T}: ", "Grizzly Bears");
        activateAbility(5, MAIN, playerA, "{1}, {T}: ", "Wall of Wood");
        attack(5, playerA, "Hill Giant");
        setChoice(playerA, "Whenever a creature with a magnet counter");
        stopAt(5, PhaseStep.DECLARE_BLOCKERS);

        assertAttacking("Hill Giant", true);
        assertAttacking("Grizzly Bears", true);
        assertAttacking("Memnite", false);
        Assert.assertEquals("the wall blocks one of them", 1, permanent(playerB, "Wall of Wood").getBlocking());
    }

    @Test
    public void testMagneticWebLetsThemStay() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Magnetic Web");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite");
        activateAbility(1, MAIN, playerA, "{1}, {T}: ", "Hill Giant");
        attack(1, playerA, "Memnite");
        stopAt(1, PhaseStep.DECLARE_BLOCKERS);

        assertAttacking("Hill Giant", false);
    }

    @Test
    public void testPrimitiveJustice() {
        ready();
        addCard(Zone.HAND, playerA, "Primitive Justice");
        addCard(Zone.BATTLEFIELD, playerB, "Sol Ring");
        addCard(Zone.BATTLEFIELD, playerB, "Mox Ruby");
        addCard(Zone.BATTLEFIELD, playerB, "Mox Jet");
        addCard(Zone.BATTLEFIELD, playerB, "Mox Pearl");
        cast("Primitive Justice");
        setChoice(playerA, true); // {1}{R}
        setChoice(playerA, false);
        setChoice(playerA, true); // {1}{G}
        setChoice(playerA, false);
        addTarget(playerA, "Sol Ring^Mox Ruby^Mox Jet");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerB, "Mox Pearl", 1);
        assertGraveyardCount(playerB, 3);
        assertLife(playerA, 21);
    }

    @Test
    public void testTasteOfParadise() {
        ready();
        addCard(Zone.HAND, playerA, "Taste of Paradise");
        cast("Taste of Paradise");
        setChoice(playerA, true, 2);
        setChoice(playerA, false);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertLife(playerA, 20 + 3 + 6);
    }

    /** Detention Sphere exiles what has the same name as its target, and the bear has the giant's. */
    @Test
    public void testSpyKit() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Spy Kit");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.HAND, playerA, "Maelstrom Pulse");
        activateAbility(1, MAIN, playerA, "Equip", "Grizzly Bears");
        resolve();
        checkPT("bigger", 1, MAIN, playerA, "Grizzly Bears", 3, 3);
        cast("Maelstrom Pulse", "Hill Giant");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerA, "Hill Giant", 1);
        assertGraveyardCount(playerA, "Grizzly Bears", 1);
    }

    @Test
    public void testSpyKitIsNotALegend() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Spy Kit");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Isamaru, Hound of Konda");
        addCard(Zone.HAND, playerA, "Maelstrom Pulse");
        activateAbility(1, MAIN, playerA, "Equip", "Grizzly Bears");
        resolve();
        cast("Maelstrom Pulse", "Isamaru, Hound of Konda");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Grizzly Bears", 1);
    }

    private void undergrowth(boolean paid) {
        ready();
        addCard(Zone.HAND, playerA, "Undergrowth");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        attack(1, playerA, "Hill Giant");
        attack(1, playerA, "Grizzly Bears");
        castSpell(1, PhaseStep.DECLARE_ATTACKERS, playerA, "Undergrowth");
        setChoice(playerA, paid);
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertLife(playerB, paid ? 17 : 20);
    }

    @Test
    public void testUndergrowth() {
        undergrowth(false);
    }

    @Test
    public void testUndergrowthPaid() {
        undergrowth(true);
    }

    private void equinox(String spell, String target, String... modes) {
        ready();
        for (String mode : modes) {
            setModeChoice(playerB, mode);
        }
        addCard(Zone.HAND, playerA, "Equinox");
        addCard(Zone.BATTLEFIELD, playerA, "Mishra's Factory");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Badlands", 6);
        addCard(Zone.HAND, playerB, spell);
        cast("Equinox", "Mishra's Factory");
        if (target == null) {
            castSpell(2, MAIN, playerB, spell);
        } else {
            castSpell(2, MAIN, playerB, spell, target);
        }
        activateAbility(2, MAIN, playerA, "{T}: Counter target spell", spell, spell);
        stopAt(2, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, spell, 1);
        assertPermanentCount(playerA, "Mishra's Factory", 1);
        assertPermanentCount(playerA, "Plains", 8);
        assertPermanentCount(playerA, "Hill Giant", spell.equals("Terminate") || spell.equals("Damnation") ? 0 : 1);
        assertPermanentCount(playerA, "Swamp", 8);
        assertPermanentCount(playerA, "Island", 8);
    }

    @Test
    public void testEquinox() {
        equinox("Stone Rain", "Swamp");
    }

    @Test
    public void testEquinoxAll() {
        equinox("Jokulhaups", null);
    }

    @Test
    public void testEquinoxAllIslands() {
        equinox("Boil", null);
    }

    @Test
    public void testEquinoxAllPlains() {
        equinox("Flashfires", null);
    }

    @Test
    public void testEquinoxAllCreatures() {
        equinox("Damnation", null);
    }

    /** It destroys the land with the first of its two modes. */
    @Test
    public void testEquinoxMode() {
        equinox("Incendiary Command", "Mishra's Factory", "3", "4");
    }

    @Test
    public void testEquinoxCreature() {
        equinox("Terminate", "Hill Giant");
    }

    @Test
    public void testIllusionaryMask() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Illusionary Mask");
        addCard(Zone.HAND, playerA, "Phyrexian Dreadnought");
        addCard(Zone.HAND, playerA, "Craw Wurm");
        activateAbility(1, MAIN, playerA, "{X}: ");
        setChoiceAmount(playerA, 1);
        setChoice(playerA, "Phyrexian Dreadnought");
        waitStackResolved(1, MAIN);
        checkPT("face down", 1, PhaseStep.BEGIN_COMBAT, playerA, FACE_DOWN, 2, 2);
        attack(3, playerA, FACE_DOWN);
        stopAt(3, PhaseStep.POSTCOMBAT_MAIN);

        assertPowerToughness(playerA, "Phyrexian Dreadnought", 12, 12);
        assertLife(playerB, 20 - 12);
    }

    /** It blocks, and does not tap, so it shows itself as damage is dealt. */
    @Test
    public void testIllusionaryMaskBlocks() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Illusionary Mask");
        addCard(Zone.HAND, playerA, "Su-Chi");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        activateAbility(1, MAIN, playerA, "{X}: ");
        setChoiceAmount(playerA, 4);
        setChoice(playerA, "Su-Chi");
        attack(2, playerB, "Hill Giant");
        block(2, playerA, FACE_DOWN, "Hill Giant");
        checkPT("still face down", 2, PhaseStep.DECLARE_BLOCKERS, playerA, FACE_DOWN, 2, 2);
        stopAt(2, PhaseStep.POSTCOMBAT_MAIN);

        assertPowerToughness(playerA, "Su-Chi", 4, 4);
        assertDamageReceived(playerA, "Su-Chi", 3);
        assertGraveyardCount(playerB, "Hill Giant", 1);
    }

    @Test
    public void testIllusionaryMaskIsBurned() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Illusionary Mask");
        addCard(Zone.HAND, playerA, "Su-Chi");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        activateAbility(1, MAIN, playerA, "{X}: ");
        setChoiceAmount(playerA, 4);
        setChoice(playerA, "Su-Chi");
        waitStackResolved(1, MAIN);
        cast("Lightning Bolt", FACE_DOWN);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Su-Chi", 1);
        assertDamageReceived(playerA, "Su-Chi", 3);
    }

    @Test
    public void testShamansTrance() {
        ready();
        addCard(Zone.HAND, playerA, "Shaman's Trance");
        addCard(Zone.BATTLEFIELD, playerA, "Crucible of Worlds");
        addCard(Zone.GRAVEYARD, playerB, "Firebolt");
        addCard(Zone.GRAVEYARD, playerB, "Shock");
        addCard(Zone.GRAVEYARD, playerB, "Wasteland");
        addCard(Zone.GRAVEYARD, playerB, "Faithless Looting");
        checkPlayableAbility("not yet", 1, MAIN, playerA, "Flashback", false);
        cast("Shaman's Trance");
        resolve();
        checkPlayableAbility("nothing lets it", 1, MAIN, playerA, "Cast Shock", false);
        playLand(1, MAIN, playerA, "Wasteland");
        activateAbility(1, MAIN, playerA, "Flashback {4}{R}", playerB);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Wasteland", 1);
        assertLife(playerB, 18);
        assertExileCount(playerB, "Firebolt", 1);
    }

    @Test
    public void testShamansTranceStopsOthers() {
        ready();
        addCard(Zone.HAND, playerA, "Shaman's Trance");
        addCard(Zone.GRAVEYARD, playerB, "Think Twice");
        addCard(Zone.BATTLEFIELD, playerB, "Island", 6);
        checkPlayableAbility("before", 1, PhaseStep.UPKEEP, playerB, "Flashback", true);
        cast("Shaman's Trance");
        checkPlayableAbility("after", 1, PhaseStep.BEGIN_COMBAT, playerB, "Flashback", false);
        checkPlayableAbility("the turn after", 2, PhaseStep.UPKEEP, playerB, "Flashback", true);
        stopAt(2, PhaseStep.DRAW);
    }

    /** Regeneration, prevention and redirection: with the bird none of them helps the Skeletons. */
    private void whippoorwill(boolean used) {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Whippoorwill");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        addCard(Zone.HAND, playerA, "Healing Salve");
        addCard(Zone.BATTLEFIELD, playerB, "Drudge Skeletons");
        addCard(Zone.BATTLEFIELD, playerB, "Swamp");
        if (used) {
            activateAbility(3, PhaseStep.UPKEEP, playerA, "{G}{G}, {T}: ", "Drudge Skeletons");
        }
        activateAbility(3, PhaseStep.DRAW, playerB, "{B}: Regenerate");
        castSpell(3, MAIN, playerA, "Healing Salve");
        setModeChoice(playerA, "2");
        addTarget(playerA, "Drudge Skeletons");
        waitStackResolved(3, MAIN);
        castSpell(3, MAIN, playerA, "Lightning Bolt", "Drudge Skeletons");
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertExileCount(playerB, "Drudge Skeletons", used ? 1 : 0);
        assertPermanentCount(playerB, "Drudge Skeletons", used ? 0 : 1);
    }

    @Test
    public void testWhippoorwill() {
        whippoorwill(true);
    }

    @Test
    public void testWithoutWhippoorwill() {
        whippoorwill(false);
    }

    private void redirected(boolean used) {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Whippoorwill");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        addCard(Zone.BATTLEFIELD, playerB, "Nomads en-Kor");
        addCard(Zone.BATTLEFIELD, playerB, "Craw Wurm");
        if (used) {
            activateAbility(3, PhaseStep.UPKEEP, playerA, "{G}{G}, {T}: ", "Nomads en-Kor");
        }
        activateAbility(3, PhaseStep.DRAW, playerB, "{0}: The next 1 damage", "Craw Wurm");
        castSpell(3, MAIN, playerA, "Lightning Bolt", "Nomads en-Kor");
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertDamageReceived(playerB, "Craw Wurm", used ? 0 : 1);
        assertExileCount(playerB, "Nomads en-Kor", used ? 1 : 0);
        assertGraveyardCount(playerB, "Nomads en-Kor", used ? 0 : 1);
    }

    @Test
    public void testWhippoorwillStopsRedirection() {
        redirected(true);
    }

    @Test
    public void testRedirectionWithoutWhippoorwill() {
        redirected(false);
    }

    @Test
    public void testGrenzosRebuttal() {
        ready();
        addCard(Zone.HAND, playerA, "Grenzo's Rebuttal");
        addCard(Zone.BATTLEFIELD, playerB, "Sol Ring");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Badlands");
        cast("Grenzo's Rebuttal");
        setChoice(playerA, "Sol Ring");
        setChoice(playerA, "Hill Giant");
        setChoice(playerA, "Badlands");
        setChoice(playerB, "Ogre Token");
        setChoice(playerB, "Swamp");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerB, 3);
        assertPermanentCount(playerA, "Ogre Token", 0);
        assertPermanentCount(playerA, "Swamp", 7);
    }

    @Test
    public void testBackdraft() {
        ready();
        addCard(Zone.HAND, playerA, "Backdraft");
        addCard(Zone.BATTLEFIELD, playerB, "Badlands", 6);
        addCard(Zone.HAND, playerB, "Lava Axe");
        addCard(Zone.HAND, playerB, "Lava Spike");
        castSpell(2, MAIN, playerB, "Lava Axe", playerA);
        waitStackResolved(2, MAIN);
        castSpell(2, MAIN, playerB, "Lava Spike", playerA);
        waitStackResolved(2, MAIN);
        castSpell(2, MAIN, playerA, "Backdraft");
        setChoice(playerA, playerB.getName());
        setChoice(playerA, "Lava Axe (5 damage)");
        stopAt(2, PhaseStep.BEGIN_COMBAT);

        assertLife(playerA, 20 - 5 - 3);
        assertLife(playerB, 18);
    }

    @Test
    public void testFrankensteinsMonster() {
        ready();
        addCard(Zone.HAND, playerA, "Frankenstein's Monster");
        addCard(Zone.GRAVEYARD, playerA, "Hill Giant");
        addCard(Zone.GRAVEYARD, playerA, "Grizzly Bears");
        addCard(Zone.GRAVEYARD, playerA, "Memnite");
        cast("Frankenstein's Monster");
        setChoiceAmount(playerA, 3);
        setChoice(playerA, "Hill Giant^Grizzly Bears^Memnite");
        setChoice(playerA, "+2/+0");
        setChoice(playerA, "+2/+0");
        setChoice(playerA, "+0/+2");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Frankenstein's Monster", 4, 3);
        assertExileCount(playerA, 3);
    }

    @Test
    public void testFrankensteinsMonsterWithoutParts() {
        ready();
        addCard(Zone.HAND, playerA, "Frankenstein's Monster");
        addCard(Zone.GRAVEYARD, playerA, "Hill Giant");
        cast("Frankenstein's Monster");
        setChoiceAmount(playerA, 2);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerA, "Frankenstein's Monster", 1);
        assertGraveyardCount(playerA, "Hill Giant", 1);
    }

    @Test
    public void testReflectingMirror() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Reflecting Mirror");
        addCard(Zone.BATTLEFIELD, playerB, "Badlands", 6);
        addCard(Zone.HAND, playerB, "Lava Axe");
        castSpell(2, MAIN, playerB, "Lava Axe", playerA);
        activateAbility(2, MAIN, playerA, "{X}, {T}: ", "Lava Axe", "Lava Axe");
        setChoice(playerA, "PlayerB");
        stopAt(2, PhaseStep.BEGIN_COMBAT);

        assertLife(playerA, 20);
        assertLife(playerB, 15);
        int tapped = 0;
        for (Permanent permanent : currentGame.getBattlefield().getAllActivePermanents(playerA.getId())) {
            tapped += permanent.isLand(currentGame) && permanent.isTapped() ? 1 : 0;
        }
        Assert.assertEquals("twice five", 10, tapped);
    }

    @Test
    public void testQuarumTrenchGnomes() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Quarum Trench Gnomes");
        addCard(Zone.BATTLEFIELD, playerB, "Snow-Covered Plains");
        activateAbility(1, MAIN, playerA, "{T}: If target Plains", "Snow-Covered Plains");
        activateManaAbility(4, MAIN, playerB, "{T}: Add {W}");
        checkManaPool("colorless", 4, MAIN, playerB, "C", 1);
        stopAt(4, PhaseStep.BEGIN_COMBAT);
    }

    /** The spell deals no damage itself, but it makes the other creature deal it. */
    @Test
    public void testSilhouetteFights() {
        ready();
        addCard(Zone.HAND, playerA, "Silhouette");
        addCard(Zone.HAND, playerA, "Prey Upon");
        addCard(Zone.BATTLEFIELD, playerA, "Craw Wurm");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        cast("Silhouette", "Craw Wurm");
        resolve();
        cast("Prey Upon", "Craw Wurm^Hill Giant");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertDamageReceived(playerA, "Craw Wurm", 0);
        assertGraveyardCount(playerB, "Hill Giant", 1);
    }

    @Test
    public void testSuffocation() {
        ready();
        addCard(Zone.HAND, playerA, "Suffocation");
        addCard(Zone.BATTLEFIELD, playerB, "Badlands", 6);
        addCard(Zone.HAND, playerB, "Lava Axe");
        checkPlayableAbility("not hurt", 2, PhaseStep.UPKEEP, playerA, "Cast Suffocation", false);
        castSpell(2, MAIN, playerB, "Lava Axe", playerA);
        castSpell(2, PhaseStep.BEGIN_COMBAT, playerA, "Suffocation");
        stopAt(3, PhaseStep.UPKEEP);

        assertLife(playerA, 15);
        assertLife(playerB, 16);
        assertHandCount(playerA, 1);
    }

    @Test
    public void testSilhouette() {
        ready();
        addCard(Zone.HAND, playerA, "Silhouette");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        addCard(Zone.HAND, playerA, "Pyroclasm");
        addCard(Zone.BATTLEFIELD, playerA, "Craw Wurm");
        cast("Silhouette", "Craw Wurm");
        resolve();
        cast("Lightning Bolt", "Craw Wurm");
        resolve();
        cast("Pyroclasm");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertDamageReceived(playerA, "Craw Wurm", 2);
    }

    @Test
    public void testNorthStar() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "North Star");
        addCard(Zone.BATTLEFIELD, playerA, "Island", 4 + 1 + 2 + 2);
        addCard(Zone.HAND, playerA, "Opt");
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Watchwolf");
        checkPlayableAbility("without it", 1, MAIN, playerA, "Cast Grizzly Bears", false);
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        resolve();
        cast("Opt");
        addTarget(playerA, TestPlayer.TARGET_SKIP);
        resolve();
        checkPlayableAbility("the Opt did not need it", 1, MAIN, playerA, "Cast Watchwolf", true);
        cast("Grizzly Bears");
        resolve();
        checkPlayableAbility("the bears did", 1, MAIN, playerA, "Cast Watchwolf", false);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Grizzly Bears", 1);
    }

    @Test
    public void testOgreEnforcer() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Ogre Enforcer");
        addCard(Zone.HAND, playerA, "Lightning Bolt", 2);
        cast("Lightning Bolt", "Ogre Enforcer");
        cast("Lightning Bolt", "Ogre Enforcer");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertDamageReceived(playerA, "Ogre Enforcer", 6);
        assertPermanentCount(playerA, "Ogre Enforcer", 1);
    }

    @Test
    public void testOgreEnforcerDies() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Ogre Enforcer");
        addCard(Zone.HAND, playerA, "Flame Javelin");
        cast("Flame Javelin", "Ogre Enforcer");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerA, "Ogre Enforcer", 1);
    }

    @Test
    public void testErtaisMeddling() {
        ready();
        addCard(Zone.HAND, playerA, "Ertai's Meddling");
        addCard(Zone.BATTLEFIELD, playerB, "Badlands", 6);
        addCard(Zone.HAND, playerB, "Lava Axe");
        castSpell(2, MAIN, playerB, "Lava Axe", playerA);
        castSpell(2, MAIN, playerA, "Ertai's Meddling", "Lava Axe", "Lava Axe");
        setChoice(playerA, "X=2");
        checkExileCount("away", 2, PhaseStep.BEGIN_COMBAT, playerB, "Lava Axe", 1);
        checkLife("after the first upkeep", 4, MAIN, playerA, 20);
        stopAt(6, MAIN);

        assertLife(playerA, 15);
        assertGraveyardCount(playerB, "Lava Axe", 1);
    }

    @Test
    public void testErtaisMeddlingCreature() {
        ready();
        addCard(Zone.HAND, playerA, "Ertai's Meddling");
        addCard(Zone.BATTLEFIELD, playerB, "Badlands", 6);
        addCard(Zone.HAND, playerB, "Hill Giant");
        castSpell(2, MAIN, playerB, "Hill Giant");
        castSpell(2, MAIN, playerA, "Ertai's Meddling", "Hill Giant", "Hill Giant");
        setChoice(playerA, "X=1");
        attack(6, playerB, "Hill Giant");
        stopAt(6, PhaseStep.POSTCOMBAT_MAIN);

        assertPermanentCount(playerB, "Hill Giant", 1);
        assertType("Hill Giant", CardType.CREATURE, true);
        assertLife(playerA, 17);
    }

    @Test
    public void testExchangeOfWords() {
        ready();
        addCard(Zone.HAND, playerA, "Exchange of Words");
        addCard(Zone.HAND, playerA, "Disenchant");
        addCard(Zone.HAND, playerA, "Murder");
        addCard(Zone.BATTLEFIELD, playerA, "Serra Angel");
        addCard(Zone.BATTLEFIELD, playerA, "Prodigal Sorcerer");
        cast("Exchange of Words");
        addTarget(playerA, "Serra Angel^Prodigal Sorcerer");
        resolve();
        checkAbility("flies", 1, MAIN, playerA, "Prodigal Sorcerer", mage.abilities.keyword.FlyingAbility.class, true);
        checkAbility("flies no more", 1, MAIN, playerA, "Serra Angel", mage.abilities.keyword.FlyingAbility.class, false);
        cast("Murder", "Prodigal Sorcerer");
        activateAbility(3, MAIN, playerA, "{T}: {this} deals", playerB);
        waitStackResolved(3, MAIN);
        checkLife("the angel pings", 3, MAIN, playerB, 19);
        castSpell(3, PhaseStep.BEGIN_COMBAT, playerA, "Disenchant", "Exchange of Words");
        stopAt(3, PhaseStep.END_TURN);

        assertAbility(playerA, "Serra Angel", mage.abilities.keyword.FlyingAbility.getInstance(), true);
        assertTapped("Serra Angel", true);
        assertCounterCount(playerA, "Serra Angel", CounterType.P1P1, 0);
    }

    private void masked(String card, String land, int mana, int damage) {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, land, mana);
        addCard(Zone.BATTLEFIELD, playerA, "Illusionary Mask");
        addCard(Zone.HAND, playerA, card);
        activateAbility(1, MAIN, playerA, "{X}: ");
        setChoiceAmount(playerA, mana);
        setChoice(playerA, card);
        checkPT("face down", 1, PhaseStep.BEGIN_COMBAT, playerA, FACE_DOWN, 2, 2);
        attack(3, playerA, FACE_DOWN);
        stopAt(3, PhaseStep.POSTCOMBAT_MAIN);

        assertPermanentCount(playerA, card, 1);
        assertLife(playerB, 20 - damage);
    }

    @Test
    public void testIllusionaryMaskOverOneThatTransforms() {
        masked("Delver of Secrets", "Island", 1, 1);
    }

    @Test
    public void testIllusionaryMaskOverOneOfTwoFaces() {
        masked("Kazandu Mammoth", "Forest", 3, 3);
    }

    /** B is no opponent of B, so there is nobody else to aim it at. */
    @Test
    public void testReflectingMirrorWithNobodyElse() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Reflecting Mirror");
        addCard(Zone.HAND, playerA, "Memnite");
        addCard(Zone.BATTLEFIELD, playerB, "Swamp", 3);
        addCard(Zone.HAND, playerB, "Coercion");
        castSpell(2, MAIN, playerB, "Coercion", playerA);
        activateAbility(2, MAIN, playerA, "{X}, {T}: ", "Coercion", "Coercion");
        setChoice(playerB, "Memnite");
        stopAt(2, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerA, "Memnite", 1);
    }

    /** Three with counters, and only two may attack B. */
    @Test
    public void testMagneticWebAgainstCrawlspace() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Magnetic Web");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite");
        addCard(Zone.BATTLEFIELD, playerB, "Crawlspace");
        activateAbility(1, MAIN, playerA, "{1}, {T}: ", "Hill Giant");
        activateAbility(3, MAIN, playerA, "{1}, {T}: ", "Grizzly Bears");
        activateAbility(5, MAIN, playerA, "{1}, {T}: ", "Memnite");
        attack(5, playerA, "Hill Giant");
        setChoice(playerA, "Whenever a creature with a magnet counter");
        stopAt(5, PhaseStep.DECLARE_BLOCKERS);

        assertAttacking("Hill Giant", true);
        Assert.assertEquals("attackers", 2, currentGame.getCombat().getAttackers().size());
    }

    /** Two attack B already, and no more may. A finds that out, and the third attacks Jace. */
    @Test
    public void testMagneticWebPicksAnotherToAttack() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Magnetic Web");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite");
        addCard(Zone.BATTLEFIELD, playerB, "Crawlspace");
        addCard(Zone.BATTLEFIELD, playerB, "Jace Beleren");
        activateAbility(1, MAIN, playerA, "{1}, {T}: ", "Hill Giant");
        activateAbility(3, MAIN, playerA, "{1}, {T}: ", "Memnite");
        attack(3, playerA, "Hill Giant", playerB);
        attack(3, playerA, "Grizzly Bears", playerB);
        addTarget(playerA, playerB);
        setChoice(playerA, "Whenever a creature with a magnet counter");
        stopAt(3, PhaseStep.POSTCOMBAT_MAIN);

        assertLife(playerB, 20 - 3 - 2);
        assertCounterCount(playerB, "Jace Beleren", CounterType.LOYALTY, 3 - 1);
    }

    private void magneticMaster(String attacks, String stays) {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Magnetic Web");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerA, "Master of Cruelties");
        activateAbility(1, MAIN, playerA, "{1}, {T}: ", "Hill Giant");
        activateAbility(3, MAIN, playerA, "{1}, {T}: ", "Master of Cruelties");
        attack(3, playerA, attacks);
        stopAt(3, PhaseStep.DECLARE_BLOCKERS);

        assertAttacking(attacks, true);
        assertAttacking(stays, false);
    }

    /** The Master can only attack alone, so it isn't able to join. */
    @Test
    public void testMagneticWebDoesNotPullOneThatAttacksAlone() {
        magneticMaster("Hill Giant", "Master of Cruelties");
    }

    @Test
    public void testMagneticWebPullsNobodyToOneThatAttacksAlone() {
        magneticMaster("Master of Cruelties", "Hill Giant");
    }

    /** The kicker is an additional cost, and that is paid normally. */
    private void northStar(int islands, boolean works) {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "North Star");
        addCard(Zone.BATTLEFIELD, playerA, "Wastes", 4);
        addCard(Zone.BATTLEFIELD, playerA, "Island", islands);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 5 - islands);
        addCard(Zone.HAND, playerA, "Kavu Titan");
        activateManaAbility(1, MAIN, playerA, "{T}: Add {C}", 4);
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        resolve();
        activateManaAbility(1, MAIN, playerA, "{T}: Add {U}", islands);
        activateManaAbility(1, MAIN, playerA, "{T}: Add {G}", 5 - islands);
        cast("Kavu Titan");
        setChoice(playerA, true); // kicked
        if (works) {
            stopAt(1, PhaseStep.BEGIN_COMBAT);
            assertPowerToughness(playerA, "Kavu Titan", 5, 5);
            return;
        }
        Assert.assertFalse("cast with nothing but blue mana", casts("Kavu Titan"));
    }

    @Test
    public void testNorthStarPaysForTheSpell() {
        northStar(4, true);
    }

    @Test
    public void testNorthStarDoesNotPayForTheKicker() {
        northStar(5, false);
    }

    /** A flashback cost is paid instead of the mana cost. */
    @Test
    public void testNorthStarIsForTheManaCost() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "North Star");
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 8);
        addCard(Zone.HAND, playerA, "Think Twice");
        addCard(Zone.HAND, playerA, "Island");
        addCard(Zone.GRAVEYARD, playerA, "Think Twice");
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        resolve();
        checkPlayableAbility("from the hand", 1, MAIN, playerA, "Cast Think Twice", true);
        checkPlayableAbility("without blue mana", 1, MAIN, playerA, "Flashback", false);
        playLand(1, MAIN, playerA, "Island");
        checkPlayableAbility("with blue mana", 1, MAIN, playerA, "Flashback", true);
        stopAt(1, PhaseStep.BEGIN_COMBAT);
    }

    /** The armor takes away what was marked before. */
    @Test
    public void testOgreEnforcerInArmor() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Ogre Enforcer");
        addCard(Zone.HAND, playerA, "Hyena Umbra");
        addCard(Zone.HAND, playerA, "Roast");
        addCard(Zone.HAND, playerA, "Lightning Bolt", 2);
        cast("Hyena Umbra", "Ogre Enforcer");
        resolve();
        cast("Roast", "Ogre Enforcer");
        resolve();
        checkGraveyardCount("the armor", 1, MAIN, playerA, "Hyena Umbra", 1);
        cast("Lightning Bolt", "Ogre Enforcer");
        cast("Lightning Bolt", "Ogre Enforcer");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Ogre Enforcer", 1);
    }

    /** Damage from a source with wither isn't marked. */
    @Test
    public void testOgreEnforcerWithers() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Ogre Enforcer");
        addCard(Zone.HAND, playerA, "Holy Strength");
        addCard(Zone.HAND, playerA, "Puncture Blast");
        addCard(Zone.HAND, playerA, "Shock", 2);
        cast("Holy Strength", "Ogre Enforcer");
        resolve();
        cast("Puncture Blast", "Ogre Enforcer");
        resolve();
        cast("Shock", "Ogre Enforcer");
        cast("Shock", "Ogre Enforcer");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Ogre Enforcer", 2, 3);
    }

    /** Muldrotha allows one creature a turn, wherever it comes from. */
    @Test
    public void testShamansTranceUsesUpWhatAllowsIt() {
        ready();
        addCard(Zone.HAND, playerA, "Shaman's Trance");
        addCard(Zone.BATTLEFIELD, playerA, "Muldrotha, the Gravetide");
        addCard(Zone.GRAVEYARD, playerB, "Grizzly Bears");
        addCard(Zone.GRAVEYARD, playerB, "Hill Giant");
        addCard(Zone.GRAVEYARD, playerB, "Sol Ring");
        cast("Shaman's Trance");
        resolve();
        checkPlayableAbility("either", 1, MAIN, playerA, "Cast Hill Giant", true);
        cast("Grizzly Bears");
        resolve();
        checkPlayableAbility("no second creature", 1, MAIN, playerA, "Cast Hill Giant", false);
        checkPlayableAbility("an artifact", 1, MAIN, playerA, "Cast Sol Ring", true);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Grizzly Bears", 1);
    }

    /** Palisade Giant takes the damage for B's other permanents, except from the bird's. */
    private void palisade(boolean used) {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Whippoorwill");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        addCard(Zone.BATTLEFIELD, playerB, "Palisade Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        if (used) {
            activateAbility(1, MAIN, playerA, "{G}{G}, {T}: ", "Hill Giant");
            resolve();
        }
        cast("Lightning Bolt", "Hill Giant");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerB, "Hill Giant", used ? 0 : 1);
        assertDamageReceived(playerB, "Palisade Giant", used ? 0 : 3);
    }

    @Test
    public void testWhippoorwillAgainstPalisadeGiant() {
        palisade(true);
    }

    @Test
    public void testPalisadeGiantWithoutWhippoorwill() {
        palisade(false);
    }

    /** An ability that comes with another, like what happens when a creature is exerted, is there once. */
    @Test
    public void testExchangeOfWordsKeepsEachAbilityOnce() {
        ready();
        addCard(Zone.HAND, playerA, "Exchange of Words");
        addCard(Zone.BATTLEFIELD, playerA, "Glorybringer");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Craw Wurm");
        addCard(Zone.BATTLEFIELD, playerB, "Wall of Wood");
        cast("Exchange of Words");
        addTarget(playerA, "Glorybringer^Hill Giant");
        attack(1, playerA, "Hill Giant");
        setChoice(playerA, true); // exert it
        addTarget(playerA, "Craw Wurm");
        stopAt(1, PhaseStep.DECLARE_BLOCKERS);

        assertGraveyardCount(playerB, "Craw Wurm", 1);
        assertDamageReceived(playerB, "Wall of Wood", 0);
    }

    /** What only changes how much is dealt still does. */
    @Test
    public void testWhippoorwillAndTwiceTheDamage() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Whippoorwill");
        addCard(Zone.BATTLEFIELD, playerA, "Furnace of Rath");
        addCard(Zone.HAND, playerA, "Shock");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        activateAbility(1, MAIN, playerA, "{G}{G}, {T}: ", "Hill Giant");
        resolve();
        cast("Shock", "Hill Giant");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertExileCount(playerB, "Hill Giant", 1);
    }

    /** Goblin Bushwhacker costs {R}, and so does its kicker. */
    private void northStarAndBushwhacker(boolean mountain) {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "North Star");
        addCard(Zone.BATTLEFIELD, playerA, "Wastes", 4);
        addCard(Zone.BATTLEFIELD, playerA, "Island", mountain ? 1 : 2);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", mountain ? 1 : 0);
        addCard(Zone.HAND, playerA, "Goblin Bushwhacker");
        activateManaAbility(1, MAIN, playerA, "{T}: Add {C}", 4);
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        resolve();
        activateManaAbility(1, MAIN, playerA, "{T}: Add {U}", mountain ? 1 : 2);
        if (mountain) {
            activateManaAbility(1, MAIN, playerA, "{T}: Add {R}");
        }
        cast("Goblin Bushwhacker");
        setChoice(playerA, true); // kicked
        Assert.assertEquals(mountain, casts("Goblin Bushwhacker") && permanent(playerA, "Goblin Bushwhacker").getPower().getValue() == 2);
    }

    @Test
    public void testNorthStarAndAKickerLikeTheManaCost() {
        northStarAndBushwhacker(true);
    }

    @Test
    public void testNorthStarDoesNotPayForAKickerLikeTheManaCost() {
        northStarAndBushwhacker(false);
    }

    /** With retrace a spell still costs its mana cost. */
    @Test
    public void testNorthStarAndRetrace() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "North Star");
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 6);
        addCard(Zone.HAND, playerA, "Forest");
        addCard(Zone.GRAVEYARD, playerA, "Glamerdye");
        addCard(Zone.BATTLEFIELD, playerB, "White Knight");
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        resolve();
        castSpell(1, MAIN, playerA, "Glamerdye with retrace", "White Knight");
        setChoice(playerA, "Forest");
        setChoice(playerA, "Black");
        setChoice(playerA, "Red");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        Assert.assertTrue(permanent(playerB, "White Knight").getRules(currentGame).toString().contains("from red"));
    }

    /** Treetop Ambusher costs {1}{G}, and so it does with dash. That is paid instead of the mana cost. */
    @Test
    public void testNorthStarDoesNotPayForDash() {
        ambusher(false);
    }

    @Test
    public void testDashAfterNorthStar() {
        ambusher(true);
    }

    private void ambusher(boolean forest) {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "North Star");
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 5);
        addCard(Zone.BATTLEFIELD, playerA, forest ? "Forest" : "Mountain");
        addCard(Zone.HAND, playerA, "Treetop Ambusher");
        activateManaAbility(1, MAIN, playerA, "{T}: Add {R}", 4);
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        resolve();
        cast("Treetop Ambusher");
        setChoice(playerA, "Cast with Dash");
        Assert.assertEquals(forest, casts("Treetop Ambusher"));
    }

    /** It attacks only with two others, and joins them once the second is there. */
    @Test
    public void testMagneticWebAndOneThatNeedsCompany() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Magnetic Web");
        addCard(Zone.BATTLEFIELD, playerA, "Orcish Conscripts");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerA, "Memnite");
        runCode("magnets", 1, MAIN, playerA, (info, player, game) -> {
            for (Permanent permanent : game.getBattlefield().getAllActivePermanents(player.getId())) {
                if (permanent.isCreature(game)) {
                    permanent.addCounters(new Counter("magnet"), player.getId(), null, game);
                }
            }
        });
        attack(1, playerA, "Hill Giant");
        setChoice(playerA, "Whenever a creature with a magnet counter", 2);
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertLife(playerB, 20 - 3 - 1 - 2);
    }

    /** It is regenerated, and nothing in the game asks how much damage was marked on it. */
    @Test
    public void testRegeneratedWithoutOgreEnforcer() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Drudge Skeletons");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        activateAbility(1, MAIN, playerA, "{B}: Regenerate");
        resolve();
        cast("Lightning Bolt", "Drudge Skeletons");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Drudge Skeletons", 1);
        assertTapped("Drudge Skeletons", true);
    }

    /** They need each other, and not one of them could attack alone with what attacks already. */
    @Test
    public void testMagneticWebAndTwoThatNeedCompany() {
        conscripts(false);
        assertLife(playerB, 20 - 3 - 2 - 2);
    }

    /** Only two may attack that player. So one of the Conscripts has too little company, and stays at home. */
    @Test
    public void testMagneticWebAndTooLittleCompany() {
        conscripts(true);
        assertLife(playerB, 20 - 3);
        assertTappedCount("Orcish Conscripts", false, 2);
    }

    private void conscripts(boolean crawlspace) {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Magnetic Web");
        addCard(Zone.BATTLEFIELD, playerA, "Orcish Conscripts", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Crawlspace", crawlspace ? 1 : 0);
        runCode("magnets", 1, MAIN, playerA, (info, player, game) -> {
            for (Permanent permanent : game.getBattlefield().getAllActivePermanents(player.getId())) {
                if (permanent.isCreature(game)) {
                    permanent.addCounters(new Counter("magnet"), player.getId(), null, game);
                }
            }
        });
        attack(1, playerA, "Hill Giant");
        setChoice(playerA, "Whenever a creature with a magnet counter", crawlspace ? 0 : 2);
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);
    }

    /** Nothing is paid for the spell itself, and the kicker is as always. */
    @Test
    public void testNorthStarAndAKickerOfAFreeSpell() {
        freeBushwhacker(true);
    }

    @Test
    public void testNorthStarDoesNotPayForAKickerOfAFreeSpell() {
        freeBushwhacker(false);
    }

    private void freeBushwhacker(boolean mountain) {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "North Star");
        addCard(Zone.BATTLEFIELD, playerA, "Omniscience");
        addCard(Zone.BATTLEFIELD, playerA, "Wastes", 4);
        addCard(Zone.BATTLEFIELD, playerA, mountain ? "Mountain" : "Island");
        addCard(Zone.HAND, playerA, "Goblin Bushwhacker");
        activateManaAbility(1, MAIN, playerA, "{T}: Add {C}", 4);
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        resolve();
        activateManaAbility(1, MAIN, playerA, mountain ? "{T}: Add {R}" : "{T}: Add {U}");
        cast("Goblin Bushwhacker");
        setChoice(playerA, "Cast without paying its mana cost");
        setChoice(playerA, true); // kicked
        Assert.assertEquals(mountain, casts("Goblin Bushwhacker") && permanent(playerA, "Goblin Bushwhacker").getPower().getValue() == 2);
    }

    /** Both have the names of all bears, elves and so on. */
    @Test
    public void testSpyKitsOnTwoLegends() {
        spyKits(2);
        assertPermanentCount(playerA, "Isamaru, Hound of Konda", 1);
        assertGraveyardCount(playerA, "Yargle, Glutton of Urborg", 1);
    }

    /** The other has a name that no other card has. */
    @Test
    public void testSpyKitOnOneOfTwoLegends() {
        spyKits(1);
        assertPermanentCount(playerA, "Isamaru, Hound of Konda", 1);
        assertPermanentCount(playerA, "Yargle, Glutton of Urborg", 1);
    }

    /** Two that have the same name, as ever. */
    @Test
    public void testTheSameLegendTwice() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Isamaru, Hound of Konda");
        addCard(Zone.HAND, playerA, "Isamaru, Hound of Konda");
        cast("Isamaru, Hound of Konda");
        setChoice(playerA, "Isamaru, Hound of Konda");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Isamaru, Hound of Konda", 1);
    }

    private void spyKits(int kits) {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Spy Kit", kits);
        addCard(Zone.BATTLEFIELD, playerA, "Isamaru, Hound of Konda");
        addCard(Zone.BATTLEFIELD, playerA, "Yargle, Glutton of Urborg");
        runCode("kits", 1, PhaseStep.UPKEEP, playerA, (info, player, game) -> {
            List<Permanent> legends = new ArrayList<>();
            List<Permanent> all = new ArrayList<>();
            for (Permanent permanent : game.getBattlefield().getAllActivePermanents(player.getId())) {
                if (permanent.isCreature(game)) {
                    legends.add(permanent);
                } else if (permanent.getName().equals("Spy Kit")) {
                    all.add(permanent);
                }
            }
            for (int i = 0; i < all.size(); i++) {
                legends.get(i).addAttachment(all.get(i).getId(), null, game);
            }
        });
        if (kits > 1) {
            setChoice(playerA, "Isamaru, Hound of Konda");
        }
        stopAt(1, PhaseStep.BEGIN_COMBAT);
    }

    /** The same card twice in a turn is two spells. */
    @Test
    public void testBackdraftForACardCastTwice() {
        ready();
        addCard(Zone.HAND, playerA, "Backdraft");
        addCard(Zone.BATTLEFIELD, playerB, "Badlands", 5 + 3 + 5);
        addCard(Zone.HAND, playerB, "Lava Axe");
        addCard(Zone.HAND, playerB, "Yawgmoth's Will");
        castSpell(2, MAIN, playerB, "Lava Axe", playerA);
        waitStackResolved(2, MAIN);
        castSpell(2, MAIN, playerB, "Yawgmoth's Will");
        waitStackResolved(2, MAIN);
        castSpell(2, MAIN, playerB, "Lava Axe", playerA);
        waitStackResolved(2, MAIN);
        castSpell(2, MAIN, playerA, "Backdraft");
        setChoice(playerA, playerB.getName());
        setChoice(playerA, "Lava Axe (5 damage)");
        stopAt(2, PhaseStep.BEGIN_COMBAT);

        assertLife(playerA, 20 - 5 - 5);
        assertLife(playerB, 18);
    }

    /** The Victory says that damage stays, and is itself what deals it: four, one and one again. */
    @Test
    public void testOgreEnforcerKeepsDamage() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Ogre Enforcer");
        addCard(Zone.HAND, playerA, "Holy Strength");
        addCard(Zone.HAND, playerA, "Victory of the Pyrohammer");
        cast("Holy Strength", "Ogre Enforcer");
        resolve();
        cast("Victory of the Pyrohammer");
        checkPermanentCount("after five", 4, MAIN, playerA, "Ogre Enforcer", 1);
        stopAt(5, PhaseStep.BEGIN_COMBAT);

        assertGraveyardCount(playerA, "Ogre Enforcer", 1);
    }

    private void ping(int turn, int times) {
        for (int i = 0; i < times; i++) {
            activateAbility(turn, MAIN, playerA, "{1}{R}: ", "Ogre Enforcer");
        }
        waitStackResolved(turn, MAIN);
    }

    /** What was dealt last turn is gone, so two of these four are the most from a single source. */
    @Test
    public void testOgreEnforcerAnotherTurn() {
        ogreAndKumano();
        ping(1, 2);
        castSpell(3, MAIN, playerA, "Shock", "Ogre Enforcer");
        waitStackResolved(3, MAIN);
        ping(3, 2);
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        assertDamageReceived(playerA, "Ogre Enforcer", 4);
    }

    /** It comes back as another ogre. */
    @Test
    public void testOgreEnforcerReturns() {
        ogreAndKumano();
        addCard(Zone.HAND, playerA, "Cloudshift");
        ping(1, 2);
        cast("Cloudshift", "Ogre Enforcer");
        resolve();
        cast("Shock", "Ogre Enforcer");
        resolve();
        ping(1, 2);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertDamageReceived(playerA, "Ogre Enforcer", 4);
    }

    /** All four are from Kumano, although the last comes when Kumano is gone. */
    @Test
    public void testOgreEnforcerAndASourceThatLeft() {
        ogreAndKumano();
        addCard(Zone.HAND, playerA, "Unsummon");
        ping(1, 3);
        activateAbility(1, MAIN, playerA, "{1}{R}: ", "Ogre Enforcer");
        cast("Unsummon", "Kumano, Master Yamabushi");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertHandCount(playerA, "Kumano, Master Yamabushi", 1);
        assertPermanentCount(playerA, "Ogre Enforcer", 0);
    }

    /** The same card, but two spells. */
    @Test
    public void testOgreEnforcerAndACardCastTwice() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Ogre Enforcer");
        addCard(Zone.HAND, playerA, "Firebolt");
        cast("Firebolt", "Ogre Enforcer");
        resolve();
        activateAbility(1, MAIN, playerA, "Flashback", "Ogre Enforcer");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertDamageReceived(playerA, "Ogre Enforcer", 4);
    }

    private void ogreAndKumano() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Ogre Enforcer");
        addCard(Zone.BATTLEFIELD, playerA, "Kumano, Master Yamabushi");
        addCard(Zone.HAND, playerA, "Shock");
    }

    /** Spend only black mana on X, but any mana as though it were black. */
    @Test
    public void testNorthStarAndManaForX() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "North Star");
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 4 + 2 + 3);
        addCard(Zone.HAND, playerA, "Drain Life");
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        resolve();
        castSpell(1, MAIN, playerA, "Drain Life", playerB);
        setChoice(playerA, "X=3");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertLife(playerB, 17);
    }

    /** The card in hand, as a spell that is about to be paid for. */
    private static SpellAbility paying(Player player, Game game) {
        SpellAbility spell = player.getHand().getCards(game).iterator().next().getSpellAbility().copy();
        spell.setControllerId(player.getId());
        Paying.begins(spell);
        return spell;
    }

    /** What a player is offered while paying: blue mana for the mana cost {R}, and none for the kicker {R}. */
    @Test
    public void testNorthStarOffersWhatCanPay() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "North Star");
        addCard(Zone.BATTLEFIELD, playerA, "Wastes", 4);
        addCard(Zone.BATTLEFIELD, playerA, "Island");
        addCard(Zone.HAND, playerA, "Goblin Bushwhacker");
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        resolve();
        activateManaAbility(1, MAIN, playerA, "{T}: Add {U}");
        runCode("offered", 1, MAIN, playerA, (info, player, game) -> {
            SpellAbility spell = paying(player, game);
            ManaCosts<ManaCost> costs = spell.getManaCostsToPay();
            costs.add(new ColoredManaCost(ColoredManaSymbol.R));
            PlayerImpl payer = (PlayerImpl) player;
            Assert.assertEquals("[BLUE 1]", Look.floating(payer, spell, costs.getUnpaid(), game).toString());
            // The kicker was tried last, and cannot be paid.
            ManaCost kicker = costs.get(1);
            kicker.assignPayment(game, spell, player.getManaPool(), costs);
            Assert.assertFalse(kicker.isPaid());
            Assert.assertEquals("[BLUE 1]", Look.floating(payer, spell, costs.getUnpaid(), game).toString());
            costs.get(0).setPaid();
            Assert.assertEquals("[]", Look.floating(payer, spell, costs.getUnpaid(), game).toString());
            // Nor is a cost beside those the mana cost.
            Assert.assertEquals("[]", Look.floating(payer, spell, new ColoredManaCost(ColoredManaSymbol.R), game).toString());
            Assert.assertTrue("it can be cast", Paying.forManaCost(spell, game));
        });
        stopAt(1, PhaseStep.BEGIN_COMBAT);
    }

    /** Jet Medallion has two of the three left to pay, and those are still for X. */
    @Test
    public void testNorthStarAndLessManaForX() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "North Star");
        addCard(Zone.BATTLEFIELD, playerA, "Jet Medallion");
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 4 + 2 + 2);
        addCard(Zone.HAND, playerA, "Drain Life");
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        resolve();
        castSpell(1, MAIN, playerA, "Drain Life", playerB);
        setChoice(playerA, "X=3");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertLife(playerB, 17);
    }

    /** What is offered for the rest of X when some of it is paid. */
    @Test
    public void testNorthStarOffersWhatCanPayTheRestOfX() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "North Star");
        addCard(Zone.BATTLEFIELD, playerA, "Wastes", 4);
        addCard(Zone.BATTLEFIELD, playerA, "Island", 2);
        addCard(Zone.HAND, playerA, "Drain Life");
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        resolve();
        activateManaAbility(1, MAIN, playerA, "{T}: Add {U}", 2);
        runCode("offered", 1, MAIN, playerA, (info, player, game) -> {
            SpellAbility spell = paying(player, game);
            ManaCosts<ManaCost> costs = spell.getManaCostsToPay();
            ManaCost x = new GenericManaCost(3, costs.stream().filter(ManaCost::hasColorFilter).findFirst().get().getColorFilter());
            costs.removeIf(VariableManaCost.class::isInstance);
            costs.forEach(ManaCost::setPaid);
            costs.add(x);
            // All but one of it.
            x.assignPayment(game, spell, player.getManaPool(), costs);
            Assert.assertEquals("two of three", "{B}", x.getUnpaid().getText());
            player.getManaPool().addMana(Mana.BlueMana(1), game, spell);
            Assert.assertEquals("[BLUE 1]", Look.floating((PlayerImpl) player, spell, costs.getUnpaid(), game).toString());
        });
        stopAt(1, PhaseStep.BEGIN_COMBAT);
    }

    /** Mana of any type is also colorless mana. */
    @Test
    public void testNorthStarAndColorlessMana() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "North Star");
        addCard(Zone.BATTLEFIELD, playerA, "Island", 4 + 3);
        addCard(Zone.HAND, playerA, "Matter Reshaper");
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        resolve();
        cast("Matter Reshaper");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Matter Reshaper", 1);
    }

    /** The ability is still from what had it, and not from the one that came back. */
    @Test
    public void testOgreEnforcerAndASourceThatCameBack() {
        ogreAndKumano();
        addCard(Zone.HAND, playerA, "Cloudshift");
        ping(1, 3);
        activateAbility(1, MAIN, playerA, "{1}{R}: ", "Ogre Enforcer");
        cast("Cloudshift", "Kumano, Master Yamabushi");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Kumano, Master Yamabushi", 1);
        assertPermanentCount(playerA, "Ogre Enforcer", 0);
    }

    /** What came back is another source, so none has dealt enough. */
    @Test
    public void testOgreEnforcerAndASourceThatIsNew() {
        ogreAndKumano();
        addCard(Zone.HAND, playerA, "Cloudshift");
        ping(1, 3);
        cast("Cloudshift", "Kumano, Master Yamabushi");
        resolve();
        ping(1, 1);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertDamageReceived(playerA, "Ogre Enforcer", 4);
    }

    /** What it deals as it dies is from the creature that was in combat. */
    @Test
    public void testOgreEnforcerAndASourceThatDied() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Ogre Enforcer");
        addCard(Zone.BATTLEFIELD, playerB, "Bogardan Firefiend");
        attack(2, playerB, "Bogardan Firefiend");
        block(2, playerA, "Ogre Enforcer", "Bogardan Firefiend");
        addTarget(playerB, "Ogre Enforcer");
        stopAt(2, PhaseStep.END_TURN);

        assertGraveyardCount(playerB, "Bogardan Firefiend", 1);
        assertGraveyardCount(playerA, "Ogre Enforcer", 1);
    }

    /** The marks are still there when a move is taken back. */
    @Test
    public void testOgreEnforcerAfterTakingBack() {
        ogreAndKumano();
        ping(1, 3);
        runCode("take back", 1, MAIN, playerA, (info, player, game) -> game.restoreState(game.bookmarkState(), "nothing"));
        ping(1, 1);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Ogre Enforcer", 0);
    }

    /** What is asked is what could pay for {C}, which is a part of the mana cost as any other. */
    @Test
    public void testNorthStarOffersWhatCanPayColorless() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "North Star");
        addCard(Zone.BATTLEFIELD, playerA, "Wastes", 4);
        addCard(Zone.BATTLEFIELD, playerA, "Island");
        addCard(Zone.HAND, playerA, "Matter Reshaper");
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        resolve();
        activateManaAbility(1, MAIN, playerA, "{T}: Add {U}");
        runCode("offered", 1, MAIN, playerA, (info, player, game) -> {
            SpellAbility spell = paying(player, game);
            ManaCosts<ManaCost> costs = spell.getManaCostsToPay();
            costs.stream().filter(GenericManaCost.class::isInstance).forEach(ManaCost::setPaid);
            Assert.assertEquals("{C}", costs.getUnpaid().getText());
            Assert.assertEquals("[BLUE 1]", Look.floating((PlayerImpl) player, spell, costs.getUnpaid(), game).toString());
        });
        stopAt(1, PhaseStep.BEGIN_COMBAT);
    }

    /** A computer taps an Island for the mana cost, and none for a kicker that it cannot pay. */
    @Test
    public void testNorthStarAndAComputer() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "North Star");
        addCard(Zone.BATTLEFIELD, playerA, "Wastes", 4);
        addCard(Zone.BATTLEFIELD, playerA, "Island");
        addCard(Zone.HAND, playerA, "Goblin Bushwhacker");
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        resolve();
        runCode("pays", 1, MAIN, playerA, (info, player, game) -> {
            SpellAbility spell = paying(player, game);
            ManaCosts<ManaCost> costs = spell.getManaCostsToPay();
            ManaCost kicker = new ColoredManaCost(ColoredManaSymbol.R);
            costs.add(kicker);
            Assert.assertFalse("the kicker", player.playMana(spell, kicker, "", game));
            Assert.assertEquals(0, player.getManaPool().getBlue());
            Assert.assertTrue("the mana cost", player.playMana(spell, costs.get(0), "", game));
            Assert.assertEquals(1, player.getManaPool().getBlue());
        });
        stopAt(1, PhaseStep.BEGIN_COMBAT);
    }

    /** All of it is from Earthquake, also what Pariah has it deal to the creature instead of the player. */
    @Test
    public void testOgreEnforcerAndRedirectedDamage() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Ogre Enforcer");
        addCard(Zone.HAND, playerA, "Pariah");
        addCard(Zone.HAND, playerA, "Earthquake");
        cast("Pariah", "Ogre Enforcer");
        resolve();
        cast("Earthquake");
        setChoice(playerA, "X=2");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertLife(playerA, 20);
        assertLife(playerB, 18);
        assertGraveyardCount(playerA, "Ogre Enforcer", 1);
    }

    /** It died, it was paid for, and what comes of that is still from the creature that was in combat. */
    @Test
    public void testOgreEnforcerAndASourceThatDiedAndWasPaidFor() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Ogre Enforcer");
        addCard(Zone.BATTLEFIELD, playerB, "Cyclops Superconductor");
        runCode("energy", 2, PhaseStep.UPKEEP, playerB, (info, player, game) ->
                player.addCounters(CounterType.ENERGY.createInstance(3), player.getId(), null, game));
        attack(2, playerB, "Cyclops Superconductor");
        block(2, playerA, "Ogre Enforcer", "Cyclops Superconductor");
        setChoice(playerB, true);
        addTarget(playerB, "Ogre Enforcer");
        stopAt(2, PhaseStep.END_TURN);

        assertGraveyardCount(playerB, "Cyclops Superconductor", 1);
        assertGraveyardCount(playerA, "Ogre Enforcer", 1);
    }

    /** With Zilortha lethal damage goes by power, so 4 from one source are enough for a 4/5. */
    @Test
    public void testOgreEnforcerAndLethalDamageByPower() {
        ogreAndKumano();
        addCard(Zone.BATTLEFIELD, playerA, "Zilortha, Strength Incarnate");
        addCard(Zone.BATTLEFIELD, playerA, "Veteran Armorer");
        ping(1, 4);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Ogre Enforcer", 0);
    }

    /** It is 8/4 there, and none of its sources has dealt 8. */
    @Test
    public void testOgreEnforcerWithMorePowerThanToughness() {
        ogreAndKumano();
        addCard(Zone.BATTLEFIELD, playerA, "Zilortha, Strength Incarnate");
        addCard(Zone.HAND, playerA, "Fists of the Anvil");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        cast("Fists of the Anvil", "Ogre Enforcer");
        resolve();
        ping(1, 4);
        cast("Lightning Bolt", "Ogre Enforcer");
        resolve();
        cast("Shock", "Ogre Enforcer");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Ogre Enforcer", 8, 4);
        assertDamageReceived(playerA, "Ogre Enforcer", 4 + 3 + 2);
    }

    /** A computer that thinks for too long is stopped anywhere, and nothing is being paid after that. */
    @Test
    public void testNorthStarAfterAnInterruption() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "North Star");
        addCard(Zone.BATTLEFIELD, playerA, "Wastes", 4);
        addCard(Zone.HAND, playerA, "Goblin Bushwhacker");
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        resolve();
        runCode("interrupted", 1, MAIN, playerA, (info, player, game) -> {
            SpellAbility spell = paying(player, game);
            ManaCost kicker = new ColoredManaCost(ColoredManaSymbol.R);
            boolean interrupted = false;
            try {
                // Without a game there is nobody to ask.
                Paying.asThough(ManaType.RED, null, spell, kicker, null);
            } catch (NullPointerException e) {
                interrupted = true;
            }
            Assert.assertTrue(interrupted);
            Assert.assertTrue("it can be cast", Paying.forManaCost(spell, game));
        });
        stopAt(1, PhaseStep.BEGIN_COMBAT);
    }

    @Test
    public void testNorthStarAndASpliceOntoAFreeSpell() {
        freeGlacialRay(true);
    }

    @Test
    public void testNorthStarDoesNotPayForASpliceOntoAFreeSpell() {
        freeGlacialRay(false);
    }

    /** It is free, and the one that is spliced onto it costs {1}{R}, just as it would have itself. */
    private void freeGlacialRay(boolean mountain) {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "North Star");
        addCard(Zone.BATTLEFIELD, playerA, "Wastes", 4);
        addCard(Zone.BATTLEFIELD, playerA, "Island");
        addCard(Zone.BATTLEFIELD, playerA, mountain ? "Mountain" : "Island");
        addCard(Zone.HAND, playerA, "Glacial Ray", 2);
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        resolve();
        setChoice(playerA, true); // splice
        addTarget(playerA, "Glacial Ray");
        // What is spliced onto it chooses its target once the costs are paid.
        addTarget(playerA, playerB, mountain ? 2 : 1);
        runCode("free", 1, MAIN, playerA, (info, player, game) -> {
            SpellAbility spell = player.getHand().getCards(game).iterator().next().getSpellAbility().copy();
            spell.setControllerId(player.getId());
            Assert.assertEquals(mountain, player.cast(spell, game, true, null));
        });
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertLife(playerB, mountain ? 16 : 20);
    }

    /** Using the Guide's mana ability while a kicker is paid for does not make the kicker a part of the mana cost, which is nothing here. */
    @Test
    public void testNorthStarAndAManaAbilityInHand() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "North Star");
        addCard(Zone.BATTLEFIELD, playerA, "Wastes", 4);
        addCard(Zone.HAND, playerA, "Goblin Bushwhacker");
        activateAbility(1, MAIN, playerA, "{4}, {T}: ");
        resolve();
        addCard(Zone.HAND, playerA, "Elvish Spirit Guide");
        runCode("free", 1, MAIN, playerA, (info, player, game) -> {
            Card guide = null;
            Card goblin = null;
            for (Card card : player.getHand().getCards(game)) {
                guide = card.getName().equals("Elvish Spirit Guide") ? card : guide;
                goblin = card.getName().equals("Goblin Bushwhacker") ? card : goblin;
            }
            SpellAbility spell = goblin.getSpellAbility().copy();
            spell.setControllerId(player.getId());
            spell.clearManaCostsToPay();
            Paying.begins(spell);
            // The kicker costs {R}, as the card does.
            ManaCosts<ManaCost> costs = spell.getManaCostsToPay();
            costs.addAll(goblin.getManaCost().copy());
            ActivatedAbility green = guide.getAbilities(game).getAvailableActivatedManaAbilities(Zone.HAND, player.getId(), game).get(0);
            Assert.assertTrue(player.activateAbility(green, game));
            Assert.assertEquals(1, player.getManaPool().getGreen());
            Assert.assertEquals("[]", Look.floating((PlayerImpl) player, spell, costs.getUnpaid(), game).toString());

            // It is the mana cost if the spell is not free, whatever else has an alternative cost.
            Paying.begins(spell);
            Paying.alternative(green);
            Assert.assertEquals("[GREEN 1]", Look.floating((PlayerImpl) player, spell, costs.getUnpaid(), game).toString());
        });
        stopAt(1, PhaseStep.BEGIN_COMBAT);
    }
}
