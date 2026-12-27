package convoke.rules;

import java.util.Locale;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.Mode;
import mage.constants.WatcherScope;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.stack.StackObject;
import mage.watchers.Watcher;

/**
 * Counts the spells and abilities that had players guess, or put cards or permanents into piles, this turn. It goes
 * by their words, because those are all they have in common: only half of the cards that make piles have a player
 * choose one by <code>choosePile</code>, and each that has somebody guess asks in a way of its own.
 */
public class PilesWatcher extends Watcher {

    private static final java.util.regex.Pattern WORDS = java.util.regex.Pattern.compile("\\b(piles?|guess|guesses|guessed)\\b");

    private int count = 0;

    public PilesWatcher() {
        super(WatcherScope.GAME);
    }

    @Override
    public void watch(GameEvent event, Game game) {
        if (event.getType() != GameEvent.EventType.RESOLVING_ABILITY) {
            return;
        }
        // What resolves is on top of the stack. A mana ability is not on it.
        StackObject top = game.getStack().getFirstOrNull();
        if (top == null || top.getStackAbility() == null) {
            return;
        }
        Ability ability = top.getStackAbility();
        if (!ability.getOriginalId().equals(event.getTargetId())) {
            return;
        }
        for (UUID modeId : ability.getModes().getSelectedModes()) {
            Mode mode = ability.getModes().get(modeId);
            String text = mode == null ? "" : mode.getEffects().getText(mode).toLowerCase(Locale.ENGLISH);
            // What counts them says those words too, and has nobody do it.
            if (WORDS.matcher(text).find() && !text.contains("caused one or more players to")) {
                count++;
                return;
            }
        }
    }

    @Override
    public void reset() {
        super.reset();
        count = 0;
    }

    public static int count(Game game) {
        PilesWatcher watcher = game.getState().getWatcher(PilesWatcher.class);
        return watcher == null ? 0 : watcher.count;
    }
}
