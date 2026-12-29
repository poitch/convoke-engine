// UNF 293 UNCOMMON Complaints Clerk
// UNF 7 UNCOMMON Complaints Clerk
package convoke.cards;

import convoke.attractions.OpenAttractionEffect;
import convoke.attractions.RollTriggeredAbility;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.effects.common.CreateTokenEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.game.permanent.token.ClownRobotToken;

public final class ComplaintsClerk extends CardImpl {

    public ComplaintsClerk(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{W}");
        this.subtype.add(SubType.SLOTH);
        this.subtype.add(SubType.BEAST);
        this.subtype.add(SubType.EMPLOYEE);
        this.power = new MageInt(3);
        this.toughness = new MageInt(3);

        // When this creature enters, open an Attraction.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new OpenAttractionEffect()));

        // Whenever you roll a 1, create a 1/1 white Clown Robot artifact creature token.
        this.addAbility(new RollTriggeredAbility(1, new CreateTokenEffect(new ClownRobotToken())));
    }

    private ComplaintsClerk(final ComplaintsClerk card) {
        super(card);
    }

    @Override
    public ComplaintsClerk copy() {
        return new ComplaintsClerk(this);
    }
}
