// UNF 157 COMMON Stiltstrider
package convoke.cards;

import convoke.stickers.TicketsAndStickerAbility;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.keyword.ReachAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class Stiltstrider extends CardImpl implements UsesStickers {

    public Stiltstrider(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{G}{G}");
        this.subtype.add(SubType.RHINO);
        this.subtype.add(SubType.PERFORMER);
        this.power = new MageInt(5);
        this.toughness = new MageInt(4);

        // Reach
        this.addAbility(ReachAbility.getInstance());

        this.addAbility(new TicketsAndStickerAbility(2));
    }

    private Stiltstrider(final Stiltstrider card) {
        super(card);
    }

    @Override
    public Stiltstrider copy() {
        return new Stiltstrider(this);
    }
}
