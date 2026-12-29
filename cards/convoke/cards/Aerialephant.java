// UNF 2 COMMON Aerialephant
package convoke.cards;

import convoke.stickers.TicketsAndStickerAbility;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.keyword.FlyingAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class Aerialephant extends CardImpl implements UsesStickers {

    public Aerialephant(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{W}");
        this.subtype.add(SubType.ELEPHANT);
        this.subtype.add(SubType.PERFORMER);
        this.power = new MageInt(3);
        this.toughness = new MageInt(2);

        // Flying
        this.addAbility(FlyingAbility.getInstance());

        this.addAbility(new TicketsAndStickerAbility(1));
    }

    private Aerialephant(final Aerialephant card) {
        super(card);
    }

    @Override
    public Aerialephant copy() {
        return new Aerialephant(this);
    }
}
