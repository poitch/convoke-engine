// UNF 200a UNCOMMON Balloon Stand
// UNF 200b UNCOMMON Balloon Stand
// UNF 200c UNCOMMON Balloon Stand
// UNF 200d UNCOMMON Balloon Stand
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.BalloonToken;
import convoke.attractions.Lights;
import convoke.attractions.VisitAbility;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.Mode;
import mage.abilities.costs.common.SacrificeTargetCost;
import mage.abilities.effects.common.CreateTokenEffect;
import mage.abilities.effects.common.DoIfCostPaid;
import mage.abilities.effects.common.continuous.GainAbilityTargetEffect;
import mage.abilities.keyword.FlyingAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.SubType;
import mage.filter.common.FilterControlledPermanent;
import mage.target.common.TargetCreaturePermanent;

public final class BalloonStand extends CardImpl implements Attraction {

    private static final FilterControlledPermanent filter = new FilterControlledPermanent(SubType.BALLOON, "Balloon");

    public BalloonStand(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Choose one.
        // • Create a 1/1 red Balloon creature token with flying.
        Ability ability = new VisitAbility(Lights.of(setInfo, Lights.TWO), new CreateTokenEffect(new BalloonToken()));

        // • Sacrifice a Balloon. If you do, target creature gains flying until end of turn.
        Mode mode = new Mode(new DoIfCostPaid(new GainAbilityTargetEffect(FlyingAbility.getInstance(), Duration.EndOfTurn),
                new SacrificeTargetCost(filter), null, false).setText("sacrifice a Balloon. If you do, target creature gains flying until end of turn"));
        mode.addTarget(new TargetCreaturePermanent());
        ability.addMode(mode);
        this.addAbility(ability);
    }

    private BalloonStand(final BalloonStand card) {
        super(card);
    }

    @Override
    public BalloonStand copy() {
        return new BalloonStand(this);
    }
}
