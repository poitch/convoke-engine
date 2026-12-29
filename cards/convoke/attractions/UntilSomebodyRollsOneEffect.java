package convoke.attractions;

import mage.abilities.Ability;
import mage.abilities.effects.common.continuous.GainAbilityTargetEffect;
import mage.constants.Duration;
import mage.game.Game;

/** Target creature gains an ability until end of turn, or until any player rolls a 1. */
public class UntilSomebodyRollsOneEffect extends GainAbilityTargetEffect {

    private int ones = 0;

    public UntilSomebodyRollsOneEffect(Ability ability) {
        super(ability, Duration.EndOfTurn);
        staticText = "target creature gains " + ability.getRule()
                + " until end of turn, or until any player rolls a 1, whichever comes first";
    }

    private UntilSomebodyRollsOneEffect(final UntilSomebodyRollsOneEffect effect) {
        super(effect);
        this.ones = effect.ones;
    }

    @Override
    public UntilSomebodyRollsOneEffect copy() {
        return new UntilSomebodyRollsOneEffect(this);
    }

    @Override
    public void init(Ability source, Game game) {
        super.init(source, game);
        ones = Attractions.ones(game);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        if (Attractions.ones(game) > ones) {
            discard();
            return false;
        }
        return super.apply(game, source);
    }
}
