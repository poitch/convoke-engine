// UNF 222a RARE Merry-Go-Round
// UNF 222b RARE Merry-Go-Round
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Lights;
import convoke.attractions.VisitAbility;
import java.util.UUID;
import mage.abilities.effects.common.continuous.GainAbilityControlledEffect;
import mage.abilities.keyword.HorsemanshipAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.ComparisonType;
import mage.constants.Duration;
import mage.constants.SubType;
import mage.filter.common.FilterCreaturePermanent;
import mage.filter.predicate.mageobject.PowerPredicate;

public final class MerryGoRound extends CardImpl implements Attraction {

    private static final FilterCreaturePermanent filter = new FilterCreaturePermanent("creatures you control with power 2 or less");

    static {
        filter.add(new PowerPredicate(ComparisonType.FEWER_THAN, 3));
    }

    public MerryGoRound(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Creatures you control with power 2 or less gain horsemanship until end of turn. (They can't be blocked except by creatures with horsemanship.)
        this.addAbility(new VisitAbility(Lights.of(setInfo, "26", "56"), new GainAbilityControlledEffect(HorsemanshipAbility.getInstance(), Duration.EndOfTurn, filter)
                .setText("creatures you control with power 2 or less gain horsemanship until end of turn. "
                        + "<i>(They can't be blocked except by creatures with horsemanship.)</i>")));
    }

    private MerryGoRound(final MerryGoRound card) {
        super(card);
    }

    @Override
    public MerryGoRound copy() {
        return new MerryGoRound(this);
    }
}
