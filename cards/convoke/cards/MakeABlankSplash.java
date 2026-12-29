// UNF 50 UNCOMMON Make a _____ Splash
package convoke.cards;

import convoke.stickers.NameStickersCount;
import convoke.stickers.PutStickerEffect;
import convoke.stickers.PutStickerTriggeredAbility;
import convoke.stickers.StickerKind;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.effects.common.TapTargetEffect;
import mage.abilities.keyword.FlashAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Zone;
import mage.target.common.TargetCreaturePermanent;
import mage.target.targetadjustment.TargetsCountAdjuster;

public final class MakeABlankSplash extends CardImpl implements UsesStickers {

    public MakeABlankSplash(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ENCHANTMENT}, "{2}{U}");

        // Flash
        this.addAbility(FlashAbility.getInstance());

        // When this enchantment enters, you may put a name sticker on it.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new PutStickerEffect(StickerKind.NAME)));

        // Whenever you put a sticker on this enchantment, tap up to X target creatures, where X is the number of u's in name stickers on this enchantment.
        Ability ability = new PutStickerTriggeredAbility(Zone.BATTLEFIELD, new TapTargetEffect(
                "tap up to X target creatures, where X is the number of u's in name stickers on {this}"
        ), false, null, PutStickerTriggeredAbility.On.SOURCE);
        ability.addTarget(new TargetCreaturePermanent(0, 1));
        ability.setTargetAdjuster(new TargetsCountAdjuster(NameStickersCount.LETTER_U));
        this.addAbility(ability);
    }

    private MakeABlankSplash(final MakeABlankSplash card) {
        super(card);
    }

    @Override
    public MakeABlankSplash copy() {
        return new MakeABlankSplash(this);
    }
}
