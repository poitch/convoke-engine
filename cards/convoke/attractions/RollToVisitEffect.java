package convoke.attractions;

import mage.abilities.Ability;
import mage.abilities.effects.OneShotEffect;
import mage.constants.Outcome;
import mage.game.Game;

/** Roll to visit your Attractions, which one does even without any. */
public class RollToVisitEffect extends OneShotEffect {

    public RollToVisitEffect() {
        super(Outcome.Benefit);
        staticText = "roll to visit your Attractions";
    }

    private RollToVisitEffect(final RollToVisitEffect effect) {
        super(effect);
    }

    @Override
    public RollToVisitEffect copy() {
        return new RollToVisitEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Attractions.roll(source.getControllerId(), source, game);
        return true;
    }
}
