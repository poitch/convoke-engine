// UNF 101 COMMON Big Winner
package convoke.cards;

import convoke.stickers.StickerFilters;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.keyword.TrampleAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class BigWinner extends CardImpl {

    public BigWinner(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{R}");
        this.subtype.add(SubType.OGRE);
        this.subtype.add(SubType.WARRIOR);
        this.subtype.add(SubType.GUEST);
        this.power = new MageInt(5);
        this.toughness = new MageInt(2);

        this.addAbility(StickerFilters.whileStickered(TrampleAbility.getInstance()));
    }

    private BigWinner(final BigWinner card) {
        super(card);
    }

    @Override
    public BigWinner copy() {
        return new BigWinner(this);
    }
}
