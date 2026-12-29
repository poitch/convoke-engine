package convoke.rules;

import java.util.Locale;
import java.util.UUID;
import java.util.regex.Pattern;
import mage.abilities.Ability;
import mage.abilities.Mode;
import mage.abilities.effects.Effect;
import mage.constants.WatcherScope;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.stack.StackObject;
import mage.watchers.Watcher;

/**
 * Counts the spells and abilities that had players guess, or put cards or permanents into piles, this turn. Whatever
 * has a player choose a pile by <code>choosePile</code> is counted there. That is about half of the cards that make
 * piles. The others, and those that have somebody guess, each ask in a way of their own, so they are known by what
 * they say as they resolve. Sixy Beast has somebody guess as it enters, when nothing resolves, and is counted by
 * <code>guessing</code>.
 */
public class PilesWatcher extends Watcher {

    /** Is on an effect that says those words of what others did. */
    public interface LooksBack {
    }

    /** Somebody guesses, or something is put into a pile. To take a card from one is neither. */
    private static final Pattern WORDS = Pattern.compile("\\bguess(es)?\\b|\\bin(to)? [^.]*\\bpiles?\\b");

    private int count = 0;
    /**
     * What resolves now, and whether it is counted already. A spell of several modes says that it resolves once for
     * each. A card that is cast again has the same id as before, so this also says which time it is.
     */
    private String resolving = null;
    private boolean counted = false;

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
        String now = top.getId() + " " + ability.getStackMomentSourceZCC();
        if (!now.equals(resolving)) {
            resolving = now;
            counted = false;
        }
        for (UUID modeId : ability.getModes().getSelectedModes()) {
            Mode mode = ability.getModes().get(modeId);
            if (mode == null) {
                continue;
            }
            for (Effect effect : mode.getEffects()) {
                String text = effect instanceof LooksBack ? null : effect.getText(mode);
                if (text != null && WORDS.matcher(text.toLowerCase(Locale.ENGLISH)).find()) {
                    countOnce();
                }
            }
        }
    }

    private void countOnce() {
        if (!counted) {
            counted = true;
            count++;
        }
    }

    @Override
    public void reset() {
        super.reset();
        count = 0;
        resolving = null;
        counted = false;
    }

    /** A player is about to choose a pile, for what resolves now. */
    public static void choosing(Game game) {
        PilesWatcher watcher = game.getState().getWatcher(PilesWatcher.class);
        if (watcher != null) {
            watcher.countOnce();
        }
    }

    /** A player is about to guess for an ability that does not use the stack. */
    public static void guessing(Game game) {
        PilesWatcher watcher = game.getState().getWatcher(PilesWatcher.class);
        if (watcher != null) {
            watcher.count++;
        }
    }

    public static int count(Game game) {
        PilesWatcher watcher = game.getState().getWatcher(PilesWatcher.class);
        return watcher == null ? 0 : watcher.count;
    }
}
