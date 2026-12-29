// UNF 68 COMMON Carnival Carnivore
package convoke.cards;

import convoke.stickers.TicketsAndStickerAbility;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.keyword.DeathtouchAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class CarnivalCarnivore extends CardImpl implements UsesStickers {

    public CarnivalCarnivore(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{5}{B}");
        this.subtype.add(SubType.ALIEN);
        this.subtype.add(SubType.CRAB);
        this.subtype.add(SubType.HORROR);
        this.power = new MageInt(4);
        this.toughness = new MageInt(6);

        // Deathtouch
        this.addAbility(DeathtouchAbility.getInstance());

        this.addAbility(new TicketsAndStickerAbility(1));
    }

    private CarnivalCarnivore(final CarnivalCarnivore card) {
        super(card);
    }

    @Override
    public CarnivalCarnivore copy() {
        return new CarnivalCarnivore(this);
    }
}
