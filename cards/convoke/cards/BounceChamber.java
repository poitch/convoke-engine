// UNF 201a UNCOMMON Bounce Chamber
// UNF 201b UNCOMMON Bounce Chamber
// UNF 201c UNCOMMON Bounce Chamber
// UNF 201d UNCOMMON Bounce Chamber
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Lights;
import convoke.attractions.VisitAbility;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.OneShotEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.ComparisonType;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.TargetController;
import mage.constants.Zone;
import mage.filter.FilterPermanent;
import mage.filter.StaticFilters;
import mage.filter.common.FilterCreaturePermanent;
import mage.filter.predicate.mageobject.ToughnessPredicate;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.target.TargetPermanent;

public final class BounceChamber extends CardImpl implements Attraction {

    public BounceChamber(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Return a creature you don't control with the lowest toughness among creatures you don't control to its owner's hand.
        this.addAbility(new VisitAbility(Lights.of(setInfo, Lights.TWO), new BounceChamberEffect()));
    }

    private BounceChamber(final BounceChamber card) {
        super(card);
    }

    @Override
    public BounceChamber copy() {
        return new BounceChamber(this);
    }
}

class BounceChamberEffect extends OneShotEffect {

    BounceChamberEffect() {
        super(Outcome.ReturnToHand);
        staticText = "return a creature you don't control with the lowest toughness among creatures you don't control to its owner's hand. <i>(If multiple creatures are tied, choose any one of them.)</i>";
    }

    private BounceChamberEffect(final BounceChamberEffect effect) {
        super(effect);
    }

    @Override
    public BounceChamberEffect copy() {
        return new BounceChamberEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        if (player == null) {
            return false;
        }
        int lowest = Integer.MAX_VALUE;
        for (Permanent permanent : game.getBattlefield().getActivePermanents(StaticFilters.FILTER_CREATURE_YOU_DONT_CONTROL, player.getId(), source, game)) {
            lowest = Math.min(lowest, permanent.getToughness().getValue());
        }
        FilterPermanent filter = new FilterCreaturePermanent("creature you don't control with the lowest toughness");
        filter.add(TargetController.NOT_YOU.getControllerPredicate());
        filter.add(new ToughnessPredicate(ComparisonType.EQUAL_TO, lowest));
        TargetPermanent target = new TargetPermanent(1, 1, filter, true);
        if (!target.canChoose(player.getId(), source, game) || !player.choose(outcome, target, source, game)) {
            return false;
        }
        return player.moveCards(game.getPermanent(target.getFirstTarget()), Zone.HAND, source, game);
    }
}
