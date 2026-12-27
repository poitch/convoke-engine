package convoke.stickers;

import mage.MageObject;
import mage.filter.predicate.Predicate;
import mage.game.Game;

/** Whether there is a sticker of some kind on a card or a permanent. */
public class StickeredPredicate implements Predicate<MageObject> {

    private final StickerKind kind;

    /** @param kind null for any sticker */
    public StickeredPredicate(StickerKind kind) {
        this.kind = kind;
    }

    @Override
    public boolean apply(MageObject input, Game game) {
        return kind == null
                ? !Stickers.on(input.getId(), game).isEmpty()
                : !Stickers.on(input.getId(), kind, game).isEmpty();
    }

    @Override
    public String toString() {
        return "Stickered(" + kind + ')';
    }
}
