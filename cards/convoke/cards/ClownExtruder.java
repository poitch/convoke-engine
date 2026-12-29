// UNF 204a COMMON Clown Extruder
// UNF 204b COMMON Clown Extruder
// UNF 204c COMMON Clown Extruder
// UNF 204d COMMON Clown Extruder
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Lights;
import convoke.attractions.VisitAbility;
import java.util.UUID;
import mage.abilities.effects.common.CreateTokenEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.game.permanent.token.ClownRobotToken;

public final class ClownExtruder extends CardImpl implements Attraction {

    public ClownExtruder(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Create a 1/1 white Clown Robot artifact creature token.
        this.addAbility(new VisitAbility(Lights.of(setInfo, Lights.TWO), new CreateTokenEffect(new ClownRobotToken())));
    }

    private ClownExtruder(final ClownExtruder card) {
        super(card);
    }

    @Override
    public ClownExtruder copy() {
        return new ClownExtruder(this);
    }
}
