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

    /** The sorcery spells by their keys, in the order they were cast, each with the player who cast it. */
    private final Map<String, UUID> casters = new LinkedHashMap<>();
    private final Map<String, String> names = new HashMap<>();
    private final Map<String, Integer> damage = new HashMap<>();
    /** Who controlled the last red instant or sorcery spell that dealt damage to a player. */
    private final Map<UUID, UUID> lastRed = new HashMap<>();

    public SpellDamageWatcher() {
        super(WatcherScope.GAME);
    }

    /** A card that is cast again has the same id as before, so this also says which time it is. */
    private static String key(Spell spell) {
        return spell.getId() + " " + spell.getSpellAbility().getStackMomentSourceZCC();
    }

    @Override
    public void watch(GameEvent event, Game game) {
        Spell spell;
        switch (event.getType()) {
            case SPELL_CAST:
                spell = game.getStack().getSpell(event.getTargetId());
                if (spell != null && spell.isSorcery(game)) {
                    casters.put(key(spell), event.getPlayerId());
                    names.put(key(spell), spell.getName());
                }
                break;
            case DAMAGED_PLAYER:
            case DAMAGED_PERMANENT:
                spell = game.getStack().getSpell(event.getSourceId());
                if (spell == null || !spell.isInstantOrSorcery(game)) {
                    break;
                }
                damage.merge(key(spell), event.getAmount(), Integer::sum);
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

    /** The keys of the sorcery spells that a player has cast. */
    public List<String> sorceries(UUID playerId) {
        List<String> spells = new ArrayList<>();
        for (Map.Entry<String, UUID> entry : casters.entrySet()) {
            if (entry.getValue().equals(playerId)) {
                spells.add(entry.getKey());
            }
        }
        return spells;
    }

    public int damage(String spell) {
        return damage.getOrDefault(spell, 0);
    }

    public String name(String spell) {
        return names.get(spell);
    }

    public UUID lastRed(UUID playerId) {
        return lastRed.get(playerId);
    }
}
