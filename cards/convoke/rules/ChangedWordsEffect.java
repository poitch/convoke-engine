package convoke.rules;

import java.util.HashMap;
import java.util.Map;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.ContinuousEffectImpl;
import mage.cards.Card;
import mage.cards.SplitCardHalf;
import mage.constants.Duration;
import mage.constants.Layer;
import mage.constants.Outcome;
import mage.constants.SubLayer;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.game.stack.Spell;

/** Changes words in the text of one permanent, and of the spell it was before that. */
public class ChangedWordsEffect extends ContinuousEffectImpl {

    /** Where a game keeps which token became of the copy of a spell: this and the id of the card that was copied for it. */
    private static final String TOKEN = "token of ";

    private final Words words;
    private final UUID objectId;
    /** Which time it is on the battlefield. */
    private final int zcc;
    /** Only ever added to, and what is in it does not change: copies of this may have the same. */
    private final Map<UUID, Ability> changed;

    private ChangedWordsEffect(Words words, UUID objectId, int zcc, Duration duration) {
        super(duration, Layer.TextChangingEffects_3, SubLayer.NA, Outcome.Neutral);
        this.words = words;
        this.objectId = objectId;
        this.zcc = zcc;
        this.changed = new HashMap<>();
    }

    private ChangedWordsEffect(final ChangedWordsEffect effect) {
        super(effect);
        this.words = effect.words;
        this.objectId = effect.objectId;
        this.zcc = effect.zcc;
        this.changed = effect.changed;
    }

    @Override
    public ChangedWordsEffect copy() {
        return new ChangedWordsEffect(this);
    }

    /** Changes the text of a spell or a permanent. */
    public static boolean change(UUID targetId, Words words, Duration duration, Ability source, Game game) {
        Permanent permanent = game.getPermanent(targetId);
        if (permanent != null) {
            game.addEffect(new ChangedWordsEffect(words, targetId, permanent.getZoneChangeCounter(game), duration), source);
            return true;
        }
        Spell spell = game.getStack().getSpell(targetId);
        if (spell == null) {
            return false;
        }
        Words.keep(spell, game);
        words.change(spell, game);
        // A permanent keeps what was done to the spell.
        game.addEffect(new ChangedWordsEffect(words, whole(spell.getSourceId(), game), spell.getZoneChangeCounter(game) + 1, duration), source);
        return true;
    }

    /** The copy of a spell becomes a token, which is another object than the card that was copied for it. */
    public static void becomes(Ability source, Permanent token, Game game) {
        game.getState().setValue(TOKEN + whole(source.getSourceId(), game), token.getId());
    }

    /** One door of a Room is cast, and the whole card enters the battlefield. */
    private static UUID whole(UUID id, Game game) {
        Card card = game.getCard(id);
        return card instanceof SplitCardHalf ? card.getMainCard().getId() : id;
    }

    @Override
    public boolean apply(Game game, Ability source) {
        UUID token = (UUID) game.getState().getValue(TOKEN + objectId);
        Permanent permanent = game.getPermanent(token == null ? objectId : token);
        if (permanent != null && (token != null || permanent.getZoneChangeCounter(game) == zcc)) {
            words.change(permanent, changed, source, game);
            return true;
        }
        Spell spell = game.getStack().getSpell(objectId);
        if (spell != null && spell.getZoneChangeCounter(game) + 1 == zcc) {
            words.changeTypes(spell, game);
            return true;
        }
        if (game.getState().getZoneChangeCounter(objectId) > zcc) {
            discard();
        }
        return false;
    }
}
