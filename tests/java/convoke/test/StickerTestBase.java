package convoke.test;

import convoke.stickers.Sticker;
import convoke.stickers.StickerKind;
import convoke.stickers.Stickers;
import java.util.Arrays;
import mage.abilities.Ability;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.constants.PhaseStep;
import mage.constants.Zone;
import mage.game.permanent.Permanent;
import org.junit.Assert;
import org.mage.test.serverside.base.CardTestPlayerBase;

abstract class StickerTestBase extends CardTestPlayerBase {

    protected static final PhaseStep MAIN = PhaseStep.PRECOMBAT_MAIN;

    /** Player A has these sheets and all the mana there could be a use for. */
    protected void ready(String... sheets) {
        setStrictChooseMode(true);
        Stickers.bring(playerA.getId(), Arrays.asList(sheets));
        for (String land : new String[]{"Plains", "Island", "Swamp", "Mountain", "Forest"}) {
            addCard(Zone.BATTLEFIELD, playerA, land, 8);
        }
    }

    /** Puts a sticker on something of player A's without a card for it, and without tickets. */
    protected void stick(int turn, PhaseStep step, String on, StickerKind kind, String... choices) {
        for (String choice : choices) {
            setChoice(playerA, choice);
        }
        runCode("sticker on " + on, turn, step, playerA, (info, player, game) -> {
            Permanent to = null;
            for (Permanent permanent : game.getBattlefield().getAllActivePermanents(player.getId())) {
                if (permanent.getName().equals(on)) {
                    to = permanent;
                }
            }
            Assert.assertNotNull(info, to);
            Ability source = new SimpleStaticAbility(Zone.ALL, new InfoEffect(""));
            source.setSourceId(to.getId());
            source.setControllerId(player.getId());
            Sticker sticker = Stickers.mayPutFree(kind, 99, to, source, game);
            Assert.assertNotNull(info, sticker);
            game.applyEffects();
        });
    }

    protected void stick(String on, StickerKind kind, String... choices) {
        stick(1, MAIN, on, kind, choices);
    }

    protected void cast(String card) {
        castSpell(1, MAIN, playerA, card);
    }

    protected void resolve() {
        waitStackResolved(1, MAIN);
    }

    protected void assertTappedLands(int count) {
        long tapped = currentGame.getBattlefield().getAllActivePermanents(playerA.getId()).stream()
                .filter(permanent -> permanent.isLand(currentGame) && permanent.isTapped())
                .count();
        Assert.assertEquals("tapped lands", count, tapped);
    }

    protected void stopAt(int turn, PhaseStep step) {
        setStopAt(turn, step);
        execute();
    }
}
