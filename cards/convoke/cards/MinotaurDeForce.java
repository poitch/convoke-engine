// UNF 114 COMMON Minotaur de Force
package convoke.cards;

import convoke.stickers.TicketsAndStickerAbility;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.keyword.HasteAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class MinotaurDeForce extends CardImpl implements UsesStickers {

    public MinotaurDeForce(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{1}{R}");
        this.subtype.add(SubType.MINOTAUR);
        this.subtype.add(SubType.PERFORMER);
        this.power = new MageInt(2);
        this.toughness = new MageInt(1);

        // Haste
        this.addAbility(HasteAbility.getInstance());

        this.addAbility(new TicketsAndStickerAbility(1));
    }

    private MinotaurDeForce(final MinotaurDeForce card) {
        super(card);
    }

    @Override
    public MinotaurDeForce copy() {
        return new MinotaurDeForce(this);
    }
}
