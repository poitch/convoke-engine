// UNF 90 COMMON Scared Stiff
package convoke.cards;

import convoke.stickers.StickerFilters;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.keyword.MenaceAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class ScaredStiff extends CardImpl {

    public ScaredStiff(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{B}");
        this.subtype.add(SubType.ZOMBIE);
        this.subtype.add(SubType.COWARD);
        this.subtype.add(SubType.GUEST);
        this.power = new MageInt(3);
        this.toughness = new MageInt(2);

        this.addAbility(StickerFilters.whileStickered(new MenaceAbility(false)));
    }

    private ScaredStiff(final ScaredStiff card) {
        super(card);
    }

    @Override
    public ScaredStiff copy() {
        return new ScaredStiff(this);
    }
}
