// UNF 100 UNCOMMON _____ Balls of Fire
package convoke.cards;

import convoke.stickers.NameStickersCount;
import convoke.stickers.PutStickerEffect;
import convoke.stickers.PutStickerTriggeredAbility;
import convoke.stickers.StickerKind;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.effects.common.DamageTargetEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Zone;
import mage.target.common.TargetAnyTarget;

public final class BlankBallsOfFire extends CardImpl implements UsesStickers {

    public BlankBallsOfFire(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ENCHANTMENT}, "{3}{R}");

        // When this enchantment enters, you may put a name sticker on it.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new PutStickerEffect(StickerKind.NAME)));

        // Whenever you put a sticker on this enchantment, it deals damage equal to the number of o's in name stickers on this enchantment to any target.
        Ability ability = new PutStickerTriggeredAbility(Zone.BATTLEFIELD, new DamageTargetEffect(NameStickersCount.LETTER_O)
                .setText("it deals damage equal to the number of o's in name stickers on {this} to any target"),
                false, null, PutStickerTriggeredAbility.On.SOURCE);
        ability.addTarget(new TargetAnyTarget());
        this.addAbility(ability);
    }

    private BlankBallsOfFire(final BlankBallsOfFire card) {
        super(card);
    }

    @Override
    public BlankBallsOfFire copy() {
        return new BlankBallsOfFire(this);
    }
}
