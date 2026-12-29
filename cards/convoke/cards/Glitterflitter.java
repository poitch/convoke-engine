// UNF 48 COMMON Glitterflitter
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

public final class Glitterflitter extends CardImpl implements UsesStickers {

    public Glitterflitter(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{U}");
        this.subtype.add(SubType.FAERIE);
        this.subtype.add(SubType.PERFORMER);
        this.power = new MageInt(2);
        this.toughness = new MageInt(2);

        // Flying
        this.addAbility(FlyingAbility.getInstance());

        this.addAbility(new TicketsAndStickerAbility(1));
    }

    private Glitterflitter(final Glitterflitter card) {
        super(card);
    }

    @Override
    public Glitterflitter copy() {
        return new Glitterflitter(this);
    }
}
