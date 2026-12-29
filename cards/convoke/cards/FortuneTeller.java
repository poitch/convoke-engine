// UNF 212a COMMON Fortune Teller
// UNF 212b COMMON Fortune Teller
// UNF 212c COMMON Fortune Teller
// UNF 212d COMMON Fortune Teller
// UNF 212e COMMON Fortune Teller
// UNF 212f COMMON Fortune Teller
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Lights;
import convoke.attractions.VisitAbility;
import java.util.UUID;
import mage.abilities.effects.keyword.ScryEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class FortuneTeller extends CardImpl implements Attraction {

    public FortuneTeller(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Scry 1.
        this.addAbility(new VisitAbility(Lights.of(setInfo, Lights.THREE), new ScryEffect(1)));
    }

    private FortuneTeller(final FortuneTeller card) {
        super(card);
    }

    @Override
    public FortuneTeller copy() {
        return new FortuneTeller(this);
    }
}
