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

abstract class StickerTestBase extends RichTestBase {

    /** Player A has these sheets too. */
    protected void ready(String... sheets) {
        ready();
        Stickers.bring(playerA.getId(), Arrays.asList(sheets));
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

    protected void assertTappedLands(int count) {
        long tapped = currentGame.getBattlefield().getAllActivePermanents(playerA.getId()).stream()
                .filter(permanent -> permanent.isLand(currentGame) && permanent.isTapped())
                .count();
        Assert.assertEquals("tapped lands", count, tapped);
    }
}
