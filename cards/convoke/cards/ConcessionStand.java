// UNF 205a UNCOMMON Concession Stand
// UNF 205b UNCOMMON Concession Stand
// UNF 205c UNCOMMON Concession Stand
// UNF 205d UNCOMMON Concession Stand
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
import mage.game.permanent.token.FoodToken;

public final class ConcessionStand extends CardImpl implements Attraction {

    public ConcessionStand(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Create a Food token.
        this.addAbility(new VisitAbility(Lights.of(setInfo, Lights.TWO), new CreateTokenEffect(new FoodToken())));
    }

    private ConcessionStand(final ConcessionStand card) {
        super(card);
    }

    @Override
    public ConcessionStand copy() {
        return new ConcessionStand(this);
    }
}
