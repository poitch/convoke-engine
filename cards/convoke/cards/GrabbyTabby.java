// UNF 140 COMMON Grabby Tabby
package convoke.cards;

import convoke.stickers.StickerFilters;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.keyword.VigilanceAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class GrabbyTabby extends CardImpl {

    public GrabbyTabby(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{G}");
        this.subtype.add(SubType.CAT);
        this.subtype.add(SubType.GUEST);
        this.power = new MageInt(4);
        this.toughness = new MageInt(3);

        this.addAbility(StickerFilters.whileStickered(VigilanceAbility.getInstance()));
    }

    private GrabbyTabby(final GrabbyTabby card) {
        super(card);
    }

    @Override
    public GrabbyTabby copy() {
        return new GrabbyTabby(this);
    }
}
