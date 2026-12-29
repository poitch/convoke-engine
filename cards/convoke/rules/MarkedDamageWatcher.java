package convoke.rules;

import java.util.HashMap;
import java.util.Map;
import java.util.UUID;
import mage.constants.WatcherScope;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.permanent.Permanent;
import mage.watchers.Watcher;

/** How much damage each source has marked on each permanent. */
public class MarkedDamageWatcher extends Watcher {

    private final Map<String, Map<UUID, Integer>> marked = new HashMap<>();
    /** How much was marked on each in all when this last looked. */
    private final Map<String, Integer> all = new HashMap<>();

    public MarkedDamageWatcher() {
        super(WatcherScope.GAME);
    }

    private static String key(UUID permanentId, Game game) {
        return permanentId + " " + game.getState().getZoneChangeCounter(permanentId);
    }

    @Override
    public void watch(GameEvent event, Game game) {
        Permanent permanent = event.getType() == GameEvent.EventType.DAMAGED_PERMANENT ? game.getPermanent(event.getTargetId()) : null;
        if (permanent == null) {
            return;
        }
        // Damage by wither or infect is dealt and not marked.
        String key = key(permanent.getId(), game);
        if (permanent.getDamage() > all.getOrDefault(key, 0)) {
            all.put(key, permanent.getDamage());
            marked.computeIfAbsent(key, x -> new HashMap<>()).merge(event.getSourceId(), event.getAmount(), Integer::sum);
        }
    }

    @Override
    public void reset() {
        super.reset();
        marked.clear();
        all.clear();
    }

    /** All damage is removed from a permanent, as by regeneration or umbra armor. PermanentImpl says so here. */
    public static void removed(Permanent permanent, Game game) {
        MarkedDamageWatcher watcher = game == null ? null : game.getState().getWatcher(MarkedDamageWatcher.class);
        if (watcher != null) {
            watcher.marked.remove(key(permanent.getId(), game));
            watcher.all.remove(key(permanent.getId(), game));
        }
    }

    /** The most that a single source has marked on it. */
    public int most(Permanent permanent, Game game) {
        int most = 0;
        for (int amount : marked.getOrDefault(key(permanent.getId(), game), new HashMap<>()).values()) {
            most = Math.max(most, amount);
        }
        return most;
    }
}
