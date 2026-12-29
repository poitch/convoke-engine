// UNF 225a UNCOMMON Roller Coaster
// UNF 225b UNCOMMON Roller Coaster
// UNF 225c UNCOMMON Roller Coaster
// UNF 225d UNCOMMON Roller Coaster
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

public final class RollerCoaster extends CardImpl implements Attraction {

    public RollerCoaster(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Creatures you control get +2/+0 until end of turn.
        this.addAbility(new VisitAbility(Lights.of(setInfo, Lights.TWO), new BoostControlledEffect(2, 0, Duration.EndOfTurn)));
    }

    private RollerCoaster(final RollerCoaster card) {
        super(card);
    }

    @Override
    public RollerCoaster copy() {
        return new RollerCoaster(this);
    }
}
