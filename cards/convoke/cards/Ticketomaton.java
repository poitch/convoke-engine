// UNF 195 COMMON Ticketomaton
package convoke.cards;

import convoke.stickers.TicketsAndStickerAbility;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class Ticketomaton extends CardImpl implements UsesStickers {

    public Ticketomaton(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT, CardType.CREATURE}, "{3}");
        this.subtype.add(SubType.ROBOT);
        this.power = new MageInt(2);
        this.toughness = new MageInt(2);

        this.addAbility(new TicketsAndStickerAbility(1));
    }

    private Ticketomaton(final Ticketomaton card) {
        super(card);
    }

    @Override
    public Ticketomaton copy() {
        return new Ticketomaton(this);
    }
}
