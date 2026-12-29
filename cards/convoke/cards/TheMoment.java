// WHO 1050 RARE The Moment
// WHO 180 RARE The Moment
// WHO 459 RARE The Moment
// WHO 785 RARE The Moment
package convoke.cards;

import convoke.rules.HoldOutEffect;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.common.ActivateAsSorceryActivatedAbility;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.costs.mana.GenericManaCost;
import mage.abilities.dynamicvalue.common.CountersSourceCount;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.SacrificeSourceEffect;
import mage.abilities.effects.common.counter.AddCountersSourceEffect;
import mage.abilities.triggers.BeginningOfUpkeepTriggeredAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.SuperType;
import mage.counters.CounterType;
import mage.filter.StaticFilters;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.target.common.TargetControlledCreaturePermanent;

public final class TheMoment extends CardImpl {

    public TheMoment(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "{2}");
        this.supertype.add(SuperType.LEGENDARY);

        // At the beginning of your upkeep, put a time counter on The Moment.
        this.addAbility(new BeginningOfUpkeepTriggeredAbility(new AddCountersSourceEffect(CounterType.TIME.createInstance())));

        // {2}, {T}: Untap target creature you control. It phases out until The Moment leaves the battlefield.
        Ability ability = new SimpleActivatedAbility(new HoldOutEffect(
                false, "untap target creature you control. It phases out until {this} leaves the battlefield"
        ), new GenericManaCost(2));
        ability.addCost(new TapSourceCost());
        ability.addTarget(new TargetControlledCreaturePermanent());
        this.addAbility(ability);

        // {3}, {T}: Destroy each nonland permanent with mana value less than or equal to the number of time counters on The Moment. Then sacrifice The Moment. Activate only as a sorcery.
        ability = new ActivateAsSorceryActivatedAbility(new TheMomentEffect(), new GenericManaCost(3));
        ability.addCost(new TapSourceCost());
        ability.addEffect(new SacrificeSourceEffect().setText("Then sacrifice {this}"));
        this.addAbility(ability);
    }

    private TheMoment(final TheMoment card) {
        super(card);
    }

    @Override
    public TheMoment copy() {
        return new TheMoment(this);
    }
}

class TheMomentEffect extends OneShotEffect {

    TheMomentEffect() {
        super(Outcome.DestroyPermanent);
        staticText = "destroy each nonland permanent with mana value less than or equal to the number of time counters on {this}";
    }

    private TheMomentEffect(final TheMomentEffect effect) {
        super(effect);
    }

    @Override
    public TheMomentEffect copy() {
        return new TheMomentEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        int counters = new CountersSourceCount(CounterType.TIME).calculate(game, source, this);
        for (Permanent permanent : game.getBattlefield().getActivePermanents(StaticFilters.FILTER_PERMANENT_NON_LAND, source.getControllerId(), source, game)) {
            if (permanent.getManaValue() <= counters) {
                permanent.destroy(source, game);
            }
        }
        return true;
    }
}
