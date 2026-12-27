package convoke.dice;

import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import mage.constants.RollDieType;
import mage.constants.WatcherScope;
import mage.game.Game;
import mage.game.events.DieRolledEvent;
import mage.game.events.GameEvent;
import mage.watchers.Watcher;

/** How many dice each player has rolled this turn, and who has rolled a 6. */
public class RollsWatcher extends Watcher {

    private final Map<UUID, Integer> dice = new HashMap<>();
    private final Set<UUID> sixes = new HashSet<>();

    public RollsWatcher() {
        super(WatcherScope.GAME);
    }

    @Override
    public void watch(GameEvent event, Game game) {
        if (event.getType() != GameEvent.EventType.DIE_ROLLED) {
            return;
        }
        dice.put(event.getTargetId(), dice(event.getTargetId()) + 1);
        DieRolledEvent rolled = (DieRolledEvent) event;
        if (rolled.getRollDieType() == RollDieType.NUMERICAL && rolled.getResult() == 6) {
            sixes.add(event.getTargetId());
        }
    }

    @Override
    public void reset() {
        super.reset();
        dice.clear();
        sixes.clear();
    }

    public int dice(UUID playerId) {
        Integer count = dice.get(playerId);
        return count == null ? 0 : count;
    }

    public boolean six(UUID playerId) {
        return sixes.contains(playerId);
    }
}
