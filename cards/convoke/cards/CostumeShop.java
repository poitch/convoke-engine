// UNF 206a COMMON Costume Shop
// UNF 206b COMMON Costume Shop
// UNF 206c COMMON Costume Shop
// UNF 206d COMMON Costume Shop
// UNF 206e COMMON Costume Shop
// UNF 206f COMMON Costume Shop
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Lights;
import convoke.attractions.VisitAbility;
import convoke.stickers.PutStickerEffect;
import convoke.stickers.StickerFilters;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class CostumeShop extends CardImpl implements Attraction, UsesStickers {

    public CostumeShop(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — You may put a sticker on a nonland permanent you own.
        this.addAbility(new VisitAbility(Lights.of(setInfo, Lights.THREE), new PutStickerEffect(null, StickerFilters.NONLAND)));
    }

    private CostumeShop(final CostumeShop card) {
        super(card);
    }

    @Override
    public CostumeShop copy() {
        return new CostumeShop(this);
    }
}
