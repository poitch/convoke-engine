// UNF 26 COMMON Sanguine Sipper
package convoke.cards;

import convoke.stickers.StickerFilters;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.keyword.LifelinkAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class SanguineSipper extends CardImpl {

    public SanguineSipper(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{1}{W}");
        this.subtype.add(SubType.VAMPIRE);
        this.subtype.add(SubType.GUEST);
        this.power = new MageInt(3);
        this.toughness = new MageInt(1);

        this.addAbility(StickerFilters.whileStickered(LifelinkAbility.getInstance()));
    }

    private SanguineSipper(final SanguineSipper card) {
        super(card);
    }

    @Override
    public SanguineSipper copy() {
        return new SanguineSipper(this);
    }
}
