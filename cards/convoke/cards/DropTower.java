// UNF 209a COMMON Drop Tower
// UNF 209b COMMON Drop Tower
// UNF 209c COMMON Drop Tower
// UNF 209d COMMON Drop Tower
// UNF 209e COMMON Drop Tower
// UNF 209f COMMON Drop Tower
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Lights;
import convoke.attractions.UntilSomebodyRollsOneEffect;
import convoke.attractions.VisitAbility;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.keyword.FlyingAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.target.common.TargetCreaturePermanent;

public final class DropTower extends CardImpl implements Attraction {

    public DropTower(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Target creature gains flying until end of turn, or until any player rolls a 1, whichever comes first.
        Ability ability = new VisitAbility(Lights.of(setInfo, Lights.THREE), new UntilSomebodyRollsOneEffect(FlyingAbility.getInstance()));
        ability.addTarget(new TargetCreaturePermanent());
        this.addAbility(ability);
    }

    private DropTower(final DropTower card) {
        super(card);
    }

    @Override
    public DropTower copy() {
        return new DropTower(this);
    }
}
