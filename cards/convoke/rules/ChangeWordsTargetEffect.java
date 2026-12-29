package convoke.rules;

import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.OneShotEffect;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.game.Game;
import mage.players.Player;

/** "Change the text of target spell or permanent by replacing all instances of one color word with another." */
public class ChangeWordsTargetEffect extends OneShotEffect {

    public enum Kind {
        COLORS("one color word with another"),
        LANDS("one basic land type with another"),
        COLORS_OR_LANDS("one color word with another or one basic land type with another"),
        CREATURES("one creature type with another. The new creature type can't be Wall");

        private final String text;

        Kind(String text) {
            this.text = text;
        }
    }

    private final Kind kind;
    private final Duration duration;

    public ChangeWordsTargetEffect(Kind kind, Duration duration, String target) {
        super(Outcome.Neutral);
        this.kind = kind;
        this.duration = duration;
        staticText = "Change the text of target " + target + " by replacing all instances of " + kind.text
                + (duration == Duration.EndOfTurn ? " until end of turn" : "");
    }

    private ChangeWordsTargetEffect(final ChangeWordsTargetEffect effect) {
        super(effect);
        this.kind = effect.kind;
        this.duration = effect.duration;
    }

    @Override
    public ChangeWordsTargetEffect copy() {
        return new ChangeWordsTargetEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        UUID targetId = getTargetPointer().getFirst(game, source);
        if (player == null || targetId == null) {
            return false;
        }
        Words words = Words.choose(player, kind != Kind.LANDS, kind != Kind.COLORS, kind == Kind.CREATURES, outcome, source, game);
        return words != null && ChangedWordsEffect.change(targetId, words, duration, source, game);
    }
}
