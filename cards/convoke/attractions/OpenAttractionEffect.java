package convoke.attractions;

import mage.abilities.Ability;
import mage.abilities.effects.OneShotEffect;
import mage.constants.Outcome;
import mage.game.Game;
import mage.util.CardUtil;

/** Open an Attraction, or several, one after the other. */
public class OpenAttractionEffect extends OneShotEffect {

    private final int count;

    public OpenAttractionEffect() {
        this(1);
    }

    public OpenAttractionEffect(int count) {
        super(Outcome.PutCardInPlay);
        this.count = count;
        staticText = count == 1
                ? "open an Attraction. <i>(Put the top card of your Attraction deck onto the battlefield.)</i>"
                : "open " + CardUtil.numberToText(count) + " Attractions. <i>(Put the top " + CardUtil.numberToText(count)
                + " cards of your Attraction deck onto the battlefield.)</i>";
    }

    private OpenAttractionEffect(final OpenAttractionEffect effect) {
        super(effect);
        this.count = effect.count;
    }

    @Override
    public OpenAttractionEffect copy() {
        return new OpenAttractionEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        boolean any = false;
        for (int i = 0; i < count; i++) {
            any |= Attractions.open(source.getControllerId(), source, game);
        }
        return any;
    }
}
