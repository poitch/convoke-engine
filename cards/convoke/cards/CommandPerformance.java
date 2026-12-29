// UNF 328 COMMON Command Performance
// UNF 42 COMMON Command Performance
package convoke.cards;

import convoke.attractions.OpenAttractionEffect;
import convoke.attractions.RollToVisitEffect;
import convoke.stickers.PutStickerEffect;
import convoke.stickers.StickerFilters;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.abilities.Mode;
import mage.abilities.effects.common.counter.GetTicketCountersControllerEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;

public final class CommandPerformance extends CardImpl implements UsesStickers {

    public CommandPerformance(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.SORCERY}, "{1}{U}");

        // Choose two —
        this.getSpellAbility().getModes().setMinModes(2);
        this.getSpellAbility().getModes().setMaxModes(2);

        // • Open an Attraction.
        this.getSpellAbility().addEffect(new OpenAttractionEffect());

        // • Roll to visit your Attractions.
        this.getSpellAbility().addMode(new Mode(new RollToVisitEffect()));

        // • You get {TK}{TK}.
        this.getSpellAbility().addMode(new Mode(new GetTicketCountersControllerEffect(2)));

        // • You may put a sticker on a nonland permanent you own.
        this.getSpellAbility().addMode(new Mode(new PutStickerEffect(null, StickerFilters.NONLAND)));
    }

    private CommandPerformance(final CommandPerformance card) {
        super(card);
    }

    @Override
    public CommandPerformance copy() {
        return new CommandPerformance(this);
    }
}
