package convoke.rules;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import mage.constants.WatcherScope;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.stack.Spell;
import mage.watchers.Watcher;

/** What the instant and sorcery spells of this turn have done: who cast the sorceries, and whom each has hurt how much. */
public class SpellDamageWatcher extends Watcher {

    /** Sorcery spells in the order they were cast, each with "player name". */
    private final Map<UUID, UUID> casters = new LinkedHashMap<>();
    private final Map<UUID, String> names = new HashMap<>();
    private final Map<UUID, Integer> damage = new HashMap<>();
    /** Who controlled the last red instant or sorcery spell that dealt damage to a player. */
    private final Map<UUID, UUID> lastRed = new HashMap<>();

    public SpellDamageWatcher() {
        super(WatcherScope.GAME);
    }

    @Override
    public void watch(GameEvent event, Game game) {
        Spell spell;
        switch (event.getType()) {
            case SPELL_CAST:
                spell = game.getStack().getSpell(event.getTargetId());
                if (spell != null && spell.isSorcery(game)) {
                    casters.put(spell.getId(), event.getPlayerId());
                    names.put(spell.getId(), spell.getName());
                }
                break;
            case DAMAGED_PLAYER:
            case DAMAGED_PERMANENT:
                spell = game.getStack().getSpell(event.getSourceId());
                if (spell == null || !spell.isInstantOrSorcery(game)) {
                    break;
                }
                damage.merge(spell.getId(), event.getAmount(), Integer::sum);
                if (event.getType() == GameEvent.EventType.DAMAGED_PLAYER && spell.getColor(game).isRed()) {
                    lastRed.put(event.getTargetId(), spell.getControllerId());
                }
                break;
        }
    }

    @Override
    public void reset() {
        super.reset();
        casters.clear();
        names.clear();
        damage.clear();
        lastRed.clear();
    }

    public Set<UUID> sorcerers() {
        return new LinkedHashSet<>(casters.values());
    }

    public List<UUID> sorceries(UUID playerId) {
        List<UUID> spells = new ArrayList<>();
        for (Map.Entry<UUID, UUID> entry : casters.entrySet()) {
            if (entry.getValue().equals(playerId)) {
                spells.add(entry.getKey());
            }
        }
        return spells;
    }

    public int damage(UUID spellId) {
        return damage.getOrDefault(spellId, 0);
    }

    public String name(UUID spellId) {
        return names.get(spellId);
    }

    public UUID lastRed(UUID playerId) {
        return lastRed.get(playerId);
    }
}
