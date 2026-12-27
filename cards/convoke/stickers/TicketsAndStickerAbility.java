package convoke.stickers;

import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.effects.common.counter.GetTicketCountersControllerEffect;
import mage.filter.FilterPermanent;

/** When it enters, you get tickets, then you may put a sticker on something. */
public class TicketsAndStickerAbility extends EntersBattlefieldTriggeredAbility {

    public TicketsAndStickerAbility(int tickets) {
        this(tickets, null, StickerFilters.NONLAND);
    }

    public TicketsAndStickerAbility(int tickets, StickerKind kind, FilterPermanent filter) {
        super(new GetTicketCountersControllerEffect(tickets));
        this.addEffect(new PutStickerEffect(kind, filter).concatBy(", then"));
    }

    private TicketsAndStickerAbility(final TicketsAndStickerAbility ability) {
        super(ability);
    }

    @Override
    public TicketsAndStickerAbility copy() {
        return new TicketsAndStickerAbility(this);
    }
}
