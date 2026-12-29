// UNF 355 COMMON Deadbeat Attendant
// UNF 69 COMMON Deadbeat Attendant
package convoke.cards;

import convoke.attractions.OpenAttractionEffect;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class DeadbeatAttendant extends CardImpl {

    public DeadbeatAttendant(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{1}{B}");
        this.subtype.add(SubType.VAMPIRE);
        this.subtype.add(SubType.EMPLOYEE);
        this.power = new MageInt(1);
        this.toughness = new MageInt(1);

        // When this creature enters, open an Attraction.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new OpenAttractionEffect()));
    }

    private DeadbeatAttendant(final DeadbeatAttendant card) {
        super(card);
    }

    @Override
    public DeadbeatAttendant copy() {
        return new DeadbeatAttendant(this);
    }
}
