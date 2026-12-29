// UNF 43 COMMON Croakid Amphibonaut
package convoke.cards;

import convoke.stickers.StickerFilters;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.keyword.FlyingAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class CroakidAmphibonaut extends CardImpl {

    public CroakidAmphibonaut(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{4}{U}");
        this.subtype.add(SubType.FROG);
        this.subtype.add(SubType.GUEST);
        this.power = new MageInt(4);
        this.toughness = new MageInt(3);

        this.addAbility(StickerFilters.whileStickered(FlyingAbility.getInstance()));
    }

    private CroakidAmphibonaut(final CroakidAmphibonaut card) {
        super(card);
    }

    @Override
    public CroakidAmphibonaut copy() {
        return new CroakidAmphibonaut(this);
    }
}
