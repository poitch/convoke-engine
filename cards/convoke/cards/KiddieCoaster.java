// UNF 219a COMMON Kiddie Coaster
// UNF 219b COMMON Kiddie Coaster
// UNF 219c COMMON Kiddie Coaster
// UNF 219d COMMON Kiddie Coaster
// UNF 219e COMMON Kiddie Coaster
// UNF 219f COMMON Kiddie Coaster
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Lights;
import convoke.attractions.VisitAbility;
import java.util.UUID;
import mage.abilities.effects.common.continuous.BoostControlledEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.SubType;

public final class KiddieCoaster extends CardImpl implements Attraction {

    public KiddieCoaster(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Creatures you control get +1/+0 until end of turn.
        this.addAbility(new VisitAbility(Lights.of(setInfo, Lights.THREE), new BoostControlledEffect(1, 0, Duration.EndOfTurn)));
    }

    private KiddieCoaster(final KiddieCoaster card) {
        super(card);
    }

    @Override
    public KiddieCoaster copy() {
        return new KiddieCoaster(this);
    }
}
