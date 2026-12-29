// UNF 211a COMMON Foam Weapons Kiosk
// UNF 211b COMMON Foam Weapons Kiosk
// UNF 211c COMMON Foam Weapons Kiosk
// UNF 211d COMMON Foam Weapons Kiosk
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Lights;
import convoke.attractions.VisitAbility;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.common.continuous.GainAbilityTargetEffect;
import mage.abilities.effects.common.counter.AddCountersTargetEffect;
import mage.abilities.keyword.VigilanceAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.SubType;
import mage.counters.CounterType;
import mage.target.common.TargetControlledCreaturePermanent;

public final class FoamWeaponsKiosk extends CardImpl implements Attraction {

    public FoamWeaponsKiosk(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Put a +1/+1 counter on target creature you control. That creature gains vigilance until end of turn.
        Ability ability = new VisitAbility(Lights.of(setInfo, Lights.TWO), new AddCountersTargetEffect(CounterType.P1P1.createInstance()));
        ability.addEffect(new GainAbilityTargetEffect(VigilanceAbility.getInstance(), Duration.EndOfTurn)
                .setText("that creature gains vigilance until end of turn"));
        ability.addTarget(new TargetControlledCreaturePermanent());
        this.addAbility(ability);
    }

    private FoamWeaponsKiosk(final FoamWeaponsKiosk card) {
        super(card);
    }

    @Override
    public FoamWeaponsKiosk copy() {
        return new FoamWeaponsKiosk(this);
    }
}
