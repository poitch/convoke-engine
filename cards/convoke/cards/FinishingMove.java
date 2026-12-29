// UNF 139 COMMON Finishing Move
package convoke.cards;

import convoke.stickers.PutStickerEffect;
import convoke.stickers.StickerFilters;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.abilities.effects.common.DamageWithPowerFromOneToAnotherTargetEffect;
import mage.abilities.effects.common.counter.GetTicketCountersControllerEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.filter.StaticFilters;
import mage.target.TargetPermanent;
import mage.target.common.TargetControlledCreaturePermanent;

public final class FinishingMove extends CardImpl implements UsesStickers {

    public FinishingMove(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.SORCERY}, "{2}{G}");
        // You get {TK}{TK}, then you may put a sticker on a nonland permanent you own.
        this.getSpellAbility().addEffect(new GetTicketCountersControllerEffect(2));
        this.getSpellAbility().addEffect(new PutStickerEffect(null, StickerFilters.NONLAND).concatBy(", then"));

        // Target creature you control deals damage equal to its power to target creature you don't control.
        this.getSpellAbility().addEffect(new DamageWithPowerFromOneToAnotherTargetEffect());
        this.getSpellAbility().addTarget(new TargetControlledCreaturePermanent());
        this.getSpellAbility().addTarget(new TargetPermanent(StaticFilters.FILTER_CREATURE_YOU_DONT_CONTROL));
    }

    private FinishingMove(final FinishingMove card) {
        super(card);
    }

    @Override
    public FinishingMove copy() {
        return new FinishingMove(this);
    }
}
