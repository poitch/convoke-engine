// UNF 202a UNCOMMON Bumper Cars
// UNF 202b UNCOMMON Bumper Cars
// UNF 202c UNCOMMON Bumper Cars
// UNF 202d UNCOMMON Bumper Cars
// UNF 202e UNCOMMON Bumper Cars
// UNF 202f UNCOMMON Bumper Cars
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Lights;
import convoke.attractions.VisitAbility;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.common.combat.MustBeBlockedByAtLeastOneTargetEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.target.common.TargetCreaturePermanent;

public final class BumperCars extends CardImpl implements Attraction {

    public BumperCars(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Target creature must be blocked this turn if able.
        Ability ability = new VisitAbility(Lights.of(setInfo, Lights.THREE), new MustBeBlockedByAtLeastOneTargetEffect());
        ability.addTarget(new TargetCreaturePermanent());
        this.addAbility(ability);
    }

    private BumperCars(final BumperCars card) {
        super(card);
    }

    @Override
    public BumperCars copy() {
        return new BumperCars(this);
    }
}
