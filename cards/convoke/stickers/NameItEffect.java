package convoke.stickers;

import mage.abilities.Ability;
import mage.abilities.effects.OneShotEffect;
import mage.constants.Outcome;
import mage.game.Game;

/** You may put a name sticker on this permanent, and then something happens that goes by the sticker. */
public abstract class NameItEffect extends OneShotEffect {

    protected NameItEffect(Outcome outcome, String then) {
        super(outcome);
        staticText = "you may put a name sticker on it" + then;
    }

    protected NameItEffect(final NameItEffect effect) {
        super(effect);
    }

    @Override
    public final boolean apply(Game game, Ability source) {
        Sticker sticker = Stickers.mayPut(StickerKind.NAME, source.getSourcePermanentIfItStillExists(game), source, game);
        if (sticker != null) {
            named(sticker, game, source);
        }
        return true;
    }

    protected abstract void named(Sticker sticker, Game game, Ability source);
}
