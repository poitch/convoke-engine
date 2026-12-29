// UNF 24 COMMON Ride Guide
// UNF 310 COMMON Ride Guide
package convoke.cards;

import convoke.attractions.OpenAttractionEffect;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class RideGuide extends CardImpl {

    public RideGuide(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{4}{W}");
        this.subtype.add(SubType.HUMAN);
        this.subtype.add(SubType.EMPLOYEE);
        this.power = new MageInt(4);
        this.toughness = new MageInt(4);

        // When this creature enters, open an Attraction.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new OpenAttractionEffect()));
    }

    private RideGuide(final RideGuide card) {
        super(card);
    }

    @Override
    public RideGuide copy() {
        return new RideGuide(this);
    }
}
