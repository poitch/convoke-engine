// UNF 12 COMMON A Good Day to Pie
package convoke.cards;

import convoke.stickers.PutStickerTriggeredAbility;
import convoke.stickers.StickerKind;
import java.util.UUID;
import mage.abilities.effects.common.ReturnSourceFromGraveyardToHandEffect;
import mage.abilities.effects.common.TapTargetEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Zone;
import mage.target.common.TargetCreaturePermanent;

public final class AGoodDayToPie extends CardImpl {

    public AGoodDayToPie(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.INSTANT}, "{1}{W}");
        // Tap up to two target creatures.
        this.getSpellAbility().addEffect(new TapTargetEffect());
        this.getSpellAbility().addTarget(new TargetCreaturePermanent(0, 2));

        // Whenever you put a name sticker on a creature, you may return this card from your graveyard to your hand.
        this.addAbility(new PutStickerTriggeredAbility(Zone.GRAVEYARD, new ReturnSourceFromGraveyardToHandEffect(), true,
                StickerKind.NAME, PutStickerTriggeredAbility.On.CREATURE));
    }

    private AGoodDayToPie(final AGoodDayToPie card) {
        super(card);
    }

    @Override
    public AGoodDayToPie copy() {
        return new AGoodDayToPie(this);
    }
}
