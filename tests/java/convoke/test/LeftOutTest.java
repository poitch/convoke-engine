package convoke.test;

import convoke.rules.Sectors;
import java.util.List;
import mage.abilities.Ability;
import mage.abilities.effects.SearchEffect;
import mage.abilities.keyword.HexproofAbility;
import mage.constants.PhaseStep;
import mage.constants.Zone;
import mage.counters.CounterType;
import mage.game.permanent.Permanent;
import mage.target.common.TargetCardInLibrary;
import org.junit.Assert;
import org.junit.Test;
import org.mage.test.player.TestPlayer;

/** Cards of recent years that XMage has left out. */
public class LeftOutTest extends RichTestBase {

    @Test
    public void testZinnia() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Zinnia, Valley's Voice");
        addCard(Zone.HAND, playerA, "Hill Giant");
        cast("Hill Giant");
        setChoice(playerA, true);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Hill Giant", 2);
        assertPowerToughness(playerA, "Hill Giant", 1, 1, mage.filter.Filter.ComparisonScope.Any);
        assertPowerToughness(playerA, "Hill Giant", 3, 3, mage.filter.Filter.ComparisonScope.Any);
        Assert.assertEquals("the giant and its offspring", 4 + 2, tapped("Plains") + tapped("Island") + tapped("Swamp") + tapped("Mountain") + tapped("Forest"));
        assertPowerToughness(playerA, "Zinnia, Valley's Voice", 2, 3);
    }

    private int tapped(String land) {
        int count = 0;
        for (Permanent permanent : currentGame.getBattlefield().getAllActivePermanents(playerA.getId())) {
            count += permanent.getName().equals(land) && permanent.isTapped() ? 1 : 0;
        }
        return count;
    }

    /** One that has offspring of its own can pay for both. */
    @Test
    public void testZinniaTwice() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Zinnia, Valley's Voice");
        addCard(Zone.HAND, playerA, "Flowerfoot Swordmaster");
        cast("Flowerfoot Swordmaster");
        setChoice(playerA, true, 2);
        setChoice(playerA, "When");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Flowerfoot Swordmaster", 3);
    }

    @Test
    public void testZinniaCountered() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Zinnia, Valley's Voice");
        addCard(Zone.HAND, playerA, "Hill Giant");
        addCard(Zone.HAND, playerA, "Counterspell");
        addCard(Zone.HAND, playerA, "Zombify");
        cast("Hill Giant");
        setChoice(playerA, true);
        cast("Counterspell", "Hill Giant");
        resolve();
        cast("Zombify", "Hill Giant");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPermanentCount(playerA, "Hill Giant", 1);
    }

    private void controlled(String what, int turn, PhaseStep step, boolean controlled) {
        runCode(what, turn, step, playerA, (info, player, game) ->
                Assert.assertEquals(what, controlled, !game.getPlayer(playerB.getId()).isGameUnderControl()));
    }

    @Test
    public void testSecretOfBloodbending() {
        ready();
        addCard(Zone.HAND, playerA, "Secret of Bloodbending");
        castSpell(1, MAIN, playerA, "Secret of Bloodbending", playerB);
        setChoice(playerA, false);
        controlled("not their combat", 1, PhaseStep.DECLARE_ATTACKERS, false);
        controlled("not yet", 2, PhaseStep.UPKEEP, false);
        controlled("their combat", 2, PhaseStep.BEGIN_COMBAT, true);
        controlled("over", 2, PhaseStep.POSTCOMBAT_MAIN, false);
        controlled("not again", 4, PhaseStep.BEGIN_COMBAT, false);
        stopAt(4, PhaseStep.END_TURN);

        assertExileCount(playerA, "Secret of Bloodbending", 1);
    }

    @Test
    public void testSecretOfBloodbendingWithWater() {
        ready();
        addCard(Zone.HAND, playerA, "Secret of Bloodbending");
        castSpell(1, MAIN, playerA, "Secret of Bloodbending", playerB);
        setChoice(playerA, true);
        controlled("their turn", 2, PhaseStep.UPKEEP, true);
        controlled("all of it", 2, PhaseStep.POSTCOMBAT_MAIN, true);
        controlled("over", 3, PhaseStep.UPKEEP, false);
        stopAt(3, PhaseStep.DRAW);
    }

    @Test
    public void testKidLoki() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Kid Loki");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.HAND, playerA, "Battlegrowth");
        addCard(Zone.HAND, playerA, "Divination");
        cast("Battlegrowth", "Hill Giant");
        resolve();
        cast("Divination");
        checkAbility("marked this turn", 1, PhaseStep.BEGIN_COMBAT, playerA, "Hill Giant", HexproofAbility.class, true);
        checkAbility("so is he", 1, PhaseStep.BEGIN_COMBAT, playerA, "Kid Loki", HexproofAbility.class, true);
        stopAt(2, PhaseStep.UPKEEP);

        assertCounterCount(playerA, "Kid Loki", CounterType.P1P1, 1);
        assertAbility(playerA, "Hill Giant", HexproofAbility.getInstance(), false);
    }

    @Test
    public void testSeasonedCryomancer() {
        ready();
        addCard(Zone.HAND, playerA, "Seasoned Cryomancer");
        addCard(Zone.HAND, playerA, "Shock");
        addCard(Zone.HAND, playerA, "Opt");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        cast("Seasoned Cryomancer");
        setChoice(playerA, "Shock^Opt");
        addTarget(playerA, "Hill Giant^Grizzly Bears");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertTapped("Hill Giant", true);
        assertCounterCount(playerB, "Hill Giant", CounterType.STUN, 1);
        assertCounterCount(playerB, "Grizzly Bears", CounterType.STUN, 1);
    }

    @Test
    public void testLoot() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Loot, the Anomaly");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.GRAVEYARD, playerA, "Swamp", 7);
        activateAbility(1, MAIN, playerA, "<i>Threshold</i>");
        setChoice(playerA, "Grizzly Bears");
        attack(1, playerA, "Loot, the Anomaly");
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertPowerToughness(playerA, "Loot, the Anomaly", -4, 4);
        assertLife(playerB, 16);
    }

    @Test
    public void testNullSummoner() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "Underground Sea", 5);
        addCard(Zone.GRAVEYARD, playerA, "Swamp", 7);
        addCard(Zone.HAND, playerA, "Null Summoner");
        addCard(Zone.HAND, playerB, "Lightning Bolt");
        addCard(Zone.HAND, playerB, "Mountain");
        cast("Null Summoner");
        addTarget(playerA, playerB);
        setChoice(playerA, "Lightning Bolt");
        resolve();
        castSpell(1, MAIN, playerA, "Lightning Bolt", playerB);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertLife(playerB, 17);
        assertGraveyardCount(playerB, "Lightning Bolt", 1);
    }

    @Test
    public void testNullSummonerWithoutThreshold() {
        ready();
        addCard(Zone.HAND, playerA, "Null Summoner");
        addCard(Zone.HAND, playerB, "Lightning Bolt");
        cast("Null Summoner");
        addTarget(playerA, playerB);
        setChoice(playerA, "Lightning Bolt");
        resolve();
        checkPlayableAbility("no threshold", 1, MAIN, playerA, "Cast Lightning Bolt", false);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertExileCount("Lightning Bolt", 1);
    }

    @Test
    public void testExtrapolateTheImpossible() {
        ready();
        addCard(Zone.HAND, playerA, "Extrapolate the Impossible");
        runCode("cards from outside the game", 1, PhaseStep.UPKEEP, playerA, (info, player, game) -> {
            java.util.Set<mage.cards.Card> outside = new java.util.HashSet<>();
            for (String name : new String[]{"Hill Giant", "Shock", "Opt"}) {
                outside.add(mage.cards.repository.CardRepository.instance.findCard(name).createCard());
            }
            game.loadCards(outside, player.getId());
            for (mage.cards.Card card : outside) {
                game.getPlayer(player.getId()).getSideboard().add(card);
            }
        });
        cast("Extrapolate the Impossible");
        setChoice(playerA, true);
        setChoice(playerA, "Shock");
        setChoice(playerA, "Opt");
        setChoice(playerA, playerB.getName());
        setChoice(playerB, "Opt");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertHandCount(playerA, 1);
        assertHandCount(playerA, "Opt", 1);
    }

    @Test
    public void testMagar() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Magar of the Magic Strings");
        addCard(Zone.GRAVEYARD, playerA, "Lightning Bolt");
        activateAbility(1, MAIN, playerA, "{1}{B}{R}: ", "Lightning Bolt");
        attack(3, playerA, mage.constants.EmptyNames.FACE_DOWN_CREATURE.getTestCommand());
        setChoice(playerA, true, 2);
        addTarget(playerA, playerB);
        stopAt(3, PhaseStep.POSTCOMBAT_MAIN);

        assertPowerToughness(playerA, mage.constants.EmptyNames.FACE_DOWN_CREATURE.getTestCommand(), 3, 3);
        assertLife(playerB, 20 - 3 - 3);
        assertGraveyardCount(playerA, "Lightning Bolt", 0);
    }

    @Test
    public void testMagarsPuppetIsExiled() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Magar of the Magic Strings");
        addCard(Zone.GRAVEYARD, playerA, "Lightning Bolt");
        addCard(Zone.HAND, playerA, "Murder");
        activateAbility(1, MAIN, playerA, "{1}{B}{R}: ", "Lightning Bolt");
        resolve();
        cast("Murder", mage.constants.EmptyNames.FACE_DOWN_CREATURE.getTestCommand());
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertExileCount(playerA, "Lightning Bolt", 1);
    }

    @Test
    public void testSpaceBeleren() {
        ready();
        addCard(Zone.HAND, playerA, "Space Beleren");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        cast("Space Beleren");
        setChoice(playerB, "alpha");
        setChoice(playerB, "beta");
        setChoice(playerA, "beta");
        resolve();
        activateAbility(1, MAIN, playerA, "-1: ");
        setChoice(playerA, "beta");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertCounterCount(playerA, "Hill Giant", CounterType.P1P1, 1);
        Assert.assertEquals(1, currentGame.getBattlefield().getAllActivePermanents(playerB.getId()).stream()
                .filter(p -> p.getCounters(currentGame).getCount(CounterType.P1P1) == 1).count());
    }

    /** The one in the other sector cannot block it, and the one in the same can. */
    @Test
    public void testSpaceBelerenBlocks() {
        ready();
        addCard(Zone.HAND, playerA, "Space Beleren");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        cast("Space Beleren");
        setChoice(playerB, "alpha");
        setChoice(playerB, "beta");
        setChoice(playerA, "beta");
        resolve();
        activateAbility(1, MAIN, playerA, "+1: ");
        runCode("sectors", 1, PhaseStep.BEGIN_COMBAT, playerA, (info, player, game) -> {
            Permanent giant = game.getBattlefield().getAllActivePermanents(player.getId()).stream().filter(p -> p.getName().equals("Hill Giant")).findFirst().get();
            int able = 0;
            for (Permanent creature : game.getBattlefield().getAllActivePermanents(playerB.getId())) {
                String sector = Sectors.of(creature, game);
                Assert.assertEquals(creature.getName(), "beta".equals(sector), creature.canBlock(giant.getId(), game));
                able += "beta".equals(sector) ? 1 : 0;
            }
            Assert.assertEquals("both sectors are taken", 1, able);
        });
        attack(1, playerA, "Hill Giant");
        stopAt(1, PhaseStep.POSTCOMBAT_MAIN);

        assertLife(playerB, 17);
    }

    @Test
    public void testCrypticSpires() {
        setStrictChooseMode(true);
        addCard(Zone.HAND, playerA, "Cryptic Spires");
        addCard(Zone.HAND, playerA, "Shock");
        addCard(Zone.HAND, playerA, "Healing Salve");
        setChoice(playerA, "Blue");
        setChoice(playerA, "Red");
        skipInitShuffling();
        playLand(1, MAIN, playerA, "Cryptic Spires");
        checkPlayableAbility("tapped", 1, PhaseStep.BEGIN_COMBAT, playerA, "Cast Shock", false);
        checkPlayableAbility("red", 3, MAIN, playerA, "Cast Shock", true);
        checkPlayableAbility("not white", 3, MAIN, playerA, "Cast Healing Salve", false);
        stopAt(3, PhaseStep.BEGIN_COMBAT);
    }

    /** Nothing was drafted, so nothing was noted and none of it is found. They are still creatures. */
    @Test
    public void testFromDrafts() {
        ready();
        addCard(Zone.HAND, playerA, "Smuggler Captain");
        addCard(Zone.BATTLEFIELD, playerA, "Custodi Peacekeeper");
        addCard(Zone.BATTLEFIELD, playerB, "Wall of Wood");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Regicide");
        cast("Smuggler Captain");
        waitStackResolved(1, MAIN, true);
        runCode("what it can find", 1, MAIN, playerA, (info, player, game) -> {
            Ability trigger = game.getStack().getFirst().getStackAbility();
            SearchEffect search = (SearchEffect) trigger.getEffects().get(0);
            Assert.assertFalse("in the library", new TargetCardInLibrary().possibleTargets(player.getId(), trigger, game).isEmpty());
            Assert.assertTrue("noted", search.getTarget().possibleTargets(player.getId(), trigger, game).isEmpty());
        });
        setChoice(playerA, true);
        addTarget(playerA, TestPlayer.TARGET_SKIP);
        resolve();
        checkPlayableAbility("no color was chosen", 1, MAIN, playerA, "Cast Regicide", false);
        activateAbility(1, MAIN, playerA, "{W}, {T}: ", "Wall of Wood");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertPowerToughness(playerA, "Smuggler Captain", 2, 2);
        assertTapped("Wall of Wood", true);
        assertHandCount(playerA, 1);
    }

    /** What B chooses as that combat begins is chosen by A already. */
    @Test
    public void testSecretOfBloodbendingBeforeAnythingTriggers() {
        ready();
        addCard(Zone.HAND, playerA, "Secret of Bloodbending");
        addCard(Zone.BATTLEFIELD, playerB, "Battle-Rattle Shaman");
        List<String> told = listen(2, PhaseStep.UPKEEP);
        castSpell(1, MAIN, playerA, "Secret of Bloodbending", playerB);
        setChoice(playerA, false);
        addTarget(playerB, "Battle-Rattle Shaman");
        setChoice(playerB, true);
        stopAt(2, PhaseStep.DECLARE_ATTACKERS);

        int taken = -1;
        int triggered = -1;
        for (int i = told.size() - 1; i >= 0; i--) {
            taken = told.get(i).contains("taken turn control") ? i : taken;
            triggered = told.get(i).contains("Battle-Rattle Shaman") ? i : triggered;
        }
        Assert.assertTrue("taken at " + taken + ", triggered at " + triggered, taken >= 0 && taken < triggered);
    }

    /** That is their next one, and not the one that goes on. */
    @Test
    public void testSecretOfBloodbendingInTheirCombat() {
        ready();
        addCard(Zone.HAND, playerA, "Secret of Bloodbending");
        addCard(Zone.BATTLEFIELD, playerA, "Vedalken Orrery");
        castSpell(2, PhaseStep.BEGIN_COMBAT, playerA, "Secret of Bloodbending", playerB);
        setChoice(playerA, false);
        controlled("it has begun", 2, PhaseStep.END_COMBAT, false);
        controlled("nor after it", 2, PhaseStep.POSTCOMBAT_MAIN, false);
        controlled("nor before the next", 4, MAIN, false);
        controlled("the next", 4, PhaseStep.BEGIN_COMBAT, true);
        controlled("over", 4, PhaseStep.POSTCOMBAT_MAIN, false);
        stopAt(4, PhaseStep.END_TURN);
    }

    /** Face down it is what is on the front, and the copy is of the whole card. */
    @Test
    public void testMagarWithACardOfTwoFaces() {
        ready();
        String faceDown = mage.constants.EmptyNames.FACE_DOWN_CREATURE.getTestCommand();
        addCard(Zone.BATTLEFIELD, playerA, "Magar of the Magic Strings");
        addCard(Zone.GRAVEYARD, playerA, "Emeria's Call");
        activateAbility(1, MAIN, playerA, "{1}{B}{R}: ", "Emeria's Call");
        checkPT("a puppet", 1, PhaseStep.BEGIN_COMBAT, playerA, faceDown, 3, 3);
        attack(3, playerA, faceDown);
        setChoice(playerA, true, 2);
        stopAt(3, PhaseStep.POSTCOMBAT_MAIN);

        assertPowerToughness(playerA, faceDown, 3, 3);
        assertLife(playerB, 20 - 3);
        assertPermanentCount(playerA, "Angel Warrior Token", 2);
    }

    /** Rule 607.3: each card that it exiled is "the exiled card". */
    @Test
    public void testNullSummonerTwice() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "Underground Sea", 6);
        addCard(Zone.BATTLEFIELD, playerA, "Panharmonicon");
        addCard(Zone.GRAVEYARD, playerA, "Swamp", 7);
        addCard(Zone.HAND, playerA, "Null Summoner");
        addCard(Zone.HAND, playerB, "Lightning Bolt");
        addCard(Zone.HAND, playerB, "Shock");
        cast("Null Summoner");
        setChoice(playerA, "When {this} enters");
        addTarget(playerA, playerB);
        addTarget(playerA, playerB);
        setChoice(playerA, "Lightning Bolt");
        setChoice(playerA, "Shock");
        resolve();
        castSpell(1, MAIN, playerA, "Lightning Bolt", playerB);
        castSpell(1, MAIN, playerA, "Shock", playerB);
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertLife(playerB, 20 - 3 - 2);
    }

    /** A copy has the circles of what it copies. */
    @Test
    public void testCrypticSpiresCopied() {
        setStrictChooseMode(true);
        addCard(Zone.BATTLEFIELD, playerA, "Cryptic Spires@mine");
        addCard(Zone.BATTLEFIELD, playerB, "Cryptic Spires@theirs");
        addCard(Zone.HAND, playerA, "Vesuva", 2);
        setChoice(playerA, "Blue");
        setChoice(playerA, "Red");
        setChoice(playerB, "Black");
        setChoice(playerB, "Green");
        playLand(1, MAIN, playerA, "Vesuva");
        setChoice(playerA, true);
        setChoice(playerA, "@mine");
        playLand(3, MAIN, playerA, "Vesuva");
        setChoice(playerA, true);
        setChoice(playerA, "@theirs");
        stopAt(3, PhaseStep.BEGIN_COMBAT);

        List<String> colors = new java.util.ArrayList<>();
        for (Permanent land : currentGame.getBattlefield().getAllActivePermanents(playerA.getId())) {
            for (mage.abilities.mana.ActivatedManaAbilityImpl ability : land.getAbilities(currentGame).getActivatedManaAbilities(Zone.BATTLEFIELD)) {
                java.util.TreeSet<String> each = new java.util.TreeSet<>();
                ability.getNetMana(currentGame).forEach(mana -> each.add(mana.toString()));
                colors.add(String.join("", each));
            }
        }
        java.util.Collections.sort(colors);
        Assert.assertEquals(java.util.Arrays.asList("{B}{G}", "{R}{U}", "{R}{U}"), colors);
    }

    /** The same for the others: they can be cast, and do what does not ask for what was drafted. */
    @Test
    public void testOthersFromDrafts() {
        String[] small = {"Lurking Automaton", "Pyretic Hunter", "Cogwork Grinder"};
        String[] stay = {"Noble Banneret", "Paliano Vanguard", "Aether Searcher", "Animus of Predation", "Arcane Savant",
                "Caller of the Untamed", "Cogwork Tracker", "Spire Phantasm", "Volatile Chimera"};
        ready();
        for (String land : new String[]{"Plains", "Island", "Mountain", "Forest"}) {
            addCard(Zone.BATTLEFIELD, playerA, land, 15);
        }
        addCard(Zone.HAND, playerA, "Paliano, the High City");
        addCard(Zone.HAND, playerA, "Garbage Fire");
        addCard(Zone.BATTLEFIELD, playerB, "Memnite");
        for (String card : small) {
            addCard(Zone.HAND, playerA, card);
            cast(card);
            resolve();
        }
        for (String card : stay) {
            addCard(Zone.HAND, playerA, card);
            cast(card);
            if (card.equals("Aether Searcher")) {
                setChoice(playerA, false);
            }
            resolve();
        }
        cast("Garbage Fire", "Memnite");
        resolve();
        activateAbility(1, MAIN, playerA, "{1}{R}: ");
        resolve();
        playLand(1, MAIN, playerA, "Paliano, the High City");
        runCode("no color was chosen", 1, MAIN, playerA, (info, player, game) -> {
            for (Permanent permanent : game.getBattlefield().getAllActivePermanents(player.getId())) {
                Assert.assertEquals(permanent.getName(), permanent.getName().startsWith("Paliano, ") ? 0 : 1,
                        permanent.isLand(game) ? permanent.getAbilities(game).getActivatedManaAbilities(Zone.BATTLEFIELD).size() : 1);
            }
        });
        stopAt(3, PhaseStep.DECLARE_BLOCKERS);

        for (String card : small) {
            assertGraveyardCount(playerA, card, 1);
        }
        for (String card : stay) {
            assertPermanentCount(playerA, card, 1);
        }
        assertAttacking("Cogwork Tracker", true);
        assertPowerToughness(playerA, "Noble Banneret", 3, 3);
        assertPowerToughness(playerA, "Paliano Vanguard", 2, 2);
        assertPowerToughness(playerA, "Volatile Chimera", 3, 2);
        assertPermanentCount(playerB, "Memnite", 1);
        assertHandCount(playerA, 1); // drawn on turn 3
    }

    /** Rule 122.6: a creature that enters with counters has had them put on it. */
    @Test
    public void testKidLokiAndWhatEntersWithCounters() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Kid Loki");
        addCard(Zone.HAND, playerA, "Servant of the Scale");
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        cast("Servant of the Scale");
        resolve();
        cast("Grizzly Bears");
        checkAbility("with a counter", 1, PhaseStep.BEGIN_COMBAT, playerA, "Servant of the Scale", HexproofAbility.class, true);
        checkAbility("without one", 1, PhaseStep.BEGIN_COMBAT, playerA, "Grizzly Bears", HexproofAbility.class, false);
        stopAt(2, PhaseStep.UPKEEP);

        assertAbility(playerA, "Servant of the Scale", HexproofAbility.getInstance(), false);
    }

    /** What left and came back is another creature, on which nobody has put a counter. */
    @Test
    public void testKidLokiAndWhatCameBack() {
        ready();
        addCard(Zone.BATTLEFIELD, playerA, "Kid Loki");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        addCard(Zone.HAND, playerA, "Battlegrowth");
        addCard(Zone.HAND, playerA, "Cloudshift");
        cast("Battlegrowth", "Hill Giant");
        resolve();
        checkAbility("marked", 1, MAIN, playerA, "Hill Giant", HexproofAbility.class, true);
        cast("Cloudshift", "Hill Giant");
        stopAt(1, PhaseStep.BEGIN_COMBAT);

        assertAbility(playerA, "Hill Giant", HexproofAbility.getInstance(), false);
    }
}
