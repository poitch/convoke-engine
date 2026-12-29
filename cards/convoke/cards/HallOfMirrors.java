// UNF 216a RARE Hall of Mirrors
// UNF 216b RARE Hall of Mirrors
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Lights;
import convoke.attractions.VisitAbility;
import java.util.UUID;
import mage.MageObject;
import mage.abilities.Ability;
import mage.abilities.effects.OneShotEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.SuperType;
import mage.filter.StaticFilters;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.target.common.TargetControlledCreaturePermanent;
import mage.util.functions.CopyApplier;

public final class HallOfMirrors extends CardImpl implements Attraction {

    public HallOfMirrors(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Choose target creature you control. Each other creature you control becomes a copy of that creature until end of turn, except it isn't legendary.
        Ability ability = new VisitAbility(Lights.of(setInfo, "26", "46"), new HallOfMirrorsEffect());
        ability.addTarget(new TargetControlledCreaturePermanent());
        this.addAbility(ability);
    }

    private HallOfMirrors(final HallOfMirrors card) {
        super(card);
    }

    @Override
    public HallOfMirrors copy() {
        return new HallOfMirrors(this);
    }
}

class HallOfMirrorsEffect extends OneShotEffect {

    HallOfMirrorsEffect() {
        super(Outcome.Copy);
        staticText = "choose target creature you control. Each other creature you control becomes a copy of that creature until end of turn, except it isn't legendary";
    }

    private HallOfMirrorsEffect(final HallOfMirrorsEffect effect) {
        super(effect);
    }

    @Override
    public HallOfMirrorsEffect copy() {
        return new HallOfMirrorsEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Permanent mirrored = game.getPermanent(getTargetPointer().getFirst(game, source));
        if (mirrored == null) {
            return false;
        }
        for (Permanent permanent : game.getBattlefield().getActivePermanents(StaticFilters.FILTER_CONTROLLED_CREATURE, source.getControllerId(), source, game)) {
            if (!permanent.getId().equals(mirrored.getId())) {
                game.copyPermanent(Duration.EndOfTurn, mirrored, permanent.getId(), source, new HallOfMirrorsApplier());
            }
        }
        return true;
    }
}

class HallOfMirrorsApplier extends CopyApplier {

    @Override
    public boolean apply(Game game, MageObject blueprint, Ability source, UUID targetObjectId) {
        blueprint.removeSuperType(SuperType.LEGENDARY);
        return true;
    }
}
