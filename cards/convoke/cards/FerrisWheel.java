// UNF 210 RARE Ferris Wheel
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Attractions;
import convoke.attractions.VisitAbility;
import java.util.UUID;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.effects.OneShotEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.filter.common.FilterCreaturePermanent;
import mage.filter.predicate.ObjectSourcePlayer;
import mage.filter.predicate.ObjectSourcePlayerPredicate;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.target.TargetPermanent;

public final class FerrisWheel extends CardImpl implements Attraction {

    private static final FilterCreaturePermanent filter = new FilterCreaturePermanent("creature that hasn't been phased out with this Attraction");

    static {
        filter.add(FerrisWheelPredicate.instance);
    }

    public FerrisWheel(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Choose target creature that hasn't been phased out with this Attraction. That creature phases out until you roll a 3 or less while rolling to visit your Attractions.
        Ability ability = new VisitAbility("456", new FerrisWheelEffect());
        ability.addTarget(new TargetPermanent(filter));
        this.addAbility(ability);
    }

    private FerrisWheel(final FerrisWheel card) {
        super(card);
    }

    @Override
    public FerrisWheel copy() {
        return new FerrisWheel(this);
    }
}

class FerrisWheelEffect extends OneShotEffect {

    FerrisWheelEffect() {
        super(Outcome.Detriment);
        staticText = "choose target creature that hasn't been phased out with this Attraction. That creature phases out until you roll a 3 or less while rolling to visit your Attractions";
    }

    private FerrisWheelEffect(final FerrisWheelEffect effect) {
        super(effect);
    }

    @Override
    public FerrisWheelEffect copy() {
        return new FerrisWheelEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Permanent permanent = game.getPermanent(getTargetPointer().getFirst(game, source));
        if (permanent == null) {
            return false;
        }
        Attractions.ride(permanent, source, game);
        return true;
    }
}

enum FerrisWheelPredicate implements ObjectSourcePlayerPredicate<Permanent> {
    instance;

    @Override
    public boolean apply(ObjectSourcePlayer<Permanent> input, Game game) {
        return input.getSource() == null
                || !Attractions.hasRidden(new MageObjectReference(input.getSource().getSourceId(), game), input.getObject(), game);
    }

    @Override
    public String toString() {
        return "Hasn't been phased out with this Attraction";
    }
}
