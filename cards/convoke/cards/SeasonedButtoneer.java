// UNF 344 COMMON Seasoned Buttoneer
// UNF 58 COMMON Seasoned Buttoneer
package convoke.cards;

import convoke.attractions.OpenAttractionEffect;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class SeasonedButtoneer extends CardImpl {

    public SeasonedButtoneer(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{U}");
        this.subtype.add(SubType.VEDALKEN);
        this.subtype.add(SubType.EMPLOYEE);
        this.power = new MageInt(2);
        this.toughness = new MageInt(2);

        // When this creature enters, open an Attraction.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new OpenAttractionEffect()));
    }

    private SeasonedButtoneer(final SeasonedButtoneer card) {
        super(card);
    }

    @Override
    public SeasonedButtoneer copy() {
        return new SeasonedButtoneer(this);
    }
}
