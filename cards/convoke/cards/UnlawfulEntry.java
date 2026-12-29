// UNF 62 COMMON Unlawful Entry
package convoke.cards;

import convoke.stickers.PutStickerTriggeredAbility;
import convoke.stickers.StickerKind;
import java.util.UUID;
import mage.abilities.effects.common.ReturnSourceFromGraveyardToHandEffect;
import mage.abilities.effects.common.continuous.BoostTargetEffect;
import mage.abilities.effects.common.continuous.GainAbilityTargetEffect;
import mage.abilities.keyword.FlyingAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Zone;
import mage.target.common.TargetCreaturePermanent;

public final class UnlawfulEntry extends CardImpl {

    public UnlawfulEntry(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.INSTANT}, "{1}{U}");
        // Target creature gets +1/+0 and gains flying until end of turn.
        this.getSpellAbility().addEffect(new BoostTargetEffect(1, 0, Duration.EndOfTurn).setText("target creature gets +1/+0"));
        this.getSpellAbility().addEffect(new GainAbilityTargetEffect(FlyingAbility.getInstance(), Duration.EndOfTurn)
                .setText("and gains flying until end of turn"));
        this.getSpellAbility().addTarget(new TargetCreaturePermanent());

        // Whenever you put an art sticker on a creature, you may return this card from your graveyard to your hand.
        this.addAbility(new PutStickerTriggeredAbility(Zone.GRAVEYARD, new ReturnSourceFromGraveyardToHandEffect(), true,
                StickerKind.ART, PutStickerTriggeredAbility.On.CREATURE));
    }

    private UnlawfulEntry(final UnlawfulEntry card) {
        super(card);
    }

    @Override
    public UnlawfulEntry copy() {
        return new UnlawfulEntry(this);
    }
}
