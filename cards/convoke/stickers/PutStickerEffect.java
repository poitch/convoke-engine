package convoke.stickers;

import mage.abilities.Ability;
import mage.abilities.effects.OneShotEffect;
import mage.constants.Outcome;
import mage.filter.FilterPermanent;
import mage.game.Game;
import mage.util.CardUtil;

/** You may put a sticker on a permanent of your choice, or on this one. */
public class PutStickerEffect extends OneShotEffect {

    private final StickerKind kind;
    private final FilterPermanent filter;

    /** On the permanent this ability is of. */
    public PutStickerEffect(StickerKind kind) {
        this(kind, null);
    }

    /** @param kind what the sticker has to be, or null if it can be any */
    public PutStickerEffect(StickerKind kind, FilterPermanent filter) {
        super(Outcome.Benefit);
        this.kind = kind;
        this.filter = filter;
        staticText = "you may put " + (kind == null ? "a sticker" : kind.withArticle()) + " on "
                + (filter == null ? "it" : CardUtil.addArticle(filter.getMessage()));
    }

    private PutStickerEffect(final PutStickerEffect effect) {
        super(effect);
        this.kind = effect.kind;
        this.filter = effect.filter;
    }

    @Override
    public PutStickerEffect copy() {
        return new PutStickerEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        if (filter != null) {
            Stickers.mayPutOnOne(kind, filter, source, game);
        } else {
            Stickers.mayPut(kind, source.getSourcePermanentIfItStillExists(game), source, game);
        }
        return true;
    }
}
