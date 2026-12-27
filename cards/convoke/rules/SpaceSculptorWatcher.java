package convoke.rules;

import mage.constants.WatcherScope;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.watchers.Watcher;

/** It watches nothing. That it is there tells that a card with space sculptor is in the game. */
public class SpaceSculptorWatcher extends Watcher {

    public SpaceSculptorWatcher() {
        super(WatcherScope.GAME);
    }

    @Override
    public void watch(GameEvent event, Game game) {
    }
}
