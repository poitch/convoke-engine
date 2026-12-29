// UNF 227a COMMON Spinny Ride
// UNF 227b COMMON Spinny Ride
// UNF 227c COMMON Spinny Ride
// UNF 227d COMMON Spinny Ride
// UNF 227e COMMON Spinny Ride
// UNF 227f COMMON Spinny Ride
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Lights;
import convoke.attractions.VisitAbility;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.common.TapTargetEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.filter.StaticFilters;
import mage.target.TargetPermanent;

public final class SpinnyRide extends CardImpl implements Attraction {

    public SpinnyRide(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Tap target creature an opponent controls.
        Ability ability = new VisitAbility(Lights.of(setInfo, Lights.THREE), new TapTargetEffect());
        ability.addTarget(new TargetPermanent(StaticFilters.FILTER_OPPONENTS_PERMANENT_CREATURE));
        this.addAbility(ability);
    }

    private SpinnyRide(final SpinnyRide card) {
        super(card);
    }

    @Override
    public SpinnyRide copy() {
        return new SpinnyRide(this);
    }
}
