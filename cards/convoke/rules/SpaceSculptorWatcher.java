package convoke.rules;

import mage.constants.WatcherScope;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.watchers.Watcher;

/**
 * Notes that a card with space sculptor is in the game. Whoever wants to know cannot ask for the watcher itself:
 * XMage takes it for a mistake if there is none and logs it, and this is asked all the time.
 */
public class SpaceSculptorWatcher extends Watcher {

    private static final String KEY = "space sculptor";

    public SpaceSculptorWatcher() {
        super(WatcherScope.GAME);
    }

    @Override
    public void watch(GameEvent event, Game game) {
        if (!isNeeded(game)) {
            game.getState().setValue(KEY, true);
        }
    }

    static boolean isNeeded(Game game) {
        return game.getState().getValue(KEY) != null;
    }
}
