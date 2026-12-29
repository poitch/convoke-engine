// UNF 133 COMMON Chicken Troupe
package convoke.cards;

import convoke.stickers.TicketsAndStickerAbility;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.keyword.WardAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class ChickenTroupe extends CardImpl implements UsesStickers {

    public ChickenTroupe(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{1}{G}");
        this.subtype.add(SubType.BIRD);
        this.subtype.add(SubType.PERFORMER);
        this.power = new MageInt(2);
        this.toughness = new MageInt(2);

        // Ward {2}
        this.addAbility(new WardAbility(new ManaCostsImpl<>("{2}")));

        this.addAbility(new TicketsAndStickerAbility(1));
    }

    private ChickenTroupe(final ChickenTroupe card) {
        super(card);
    }

    @Override
    public ChickenTroupe copy() {
        return new ChickenTroupe(this);
    }
}
