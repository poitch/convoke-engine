package convoke.rules;

import java.util.HashMap;
import java.util.Map;
import java.util.UUID;
import mage.MageObject;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.TriggeredAbility;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.game.permanent.PermanentImpl;
import mage.util.CardUtil;

/**
 * How much of the damage that is marked on a permanent is from which source. PermanentImpl keeps this next to the damage
 * itself, so the two are always there and gone together.
 */
public final class Marks {

    private Marks() {
    }

    /** What is marked with this damage added. */
    public static Map<MageObjectReference, Integer> add(Map<MageObjectReference, Integer> marks, UUID fromId, MageObject from, Ability source, int damage, Game game) {
        // Copies of a permanent share what there is, so it is never changed.
        Map<MageObjectReference, Integer> all = marks == null ? new HashMap<>() : new HashMap<>(marks);
        all.merge(source(fromId, from, source, game), damage, CardUtil::overflowInc);
        return all;
    }

    /**
     * A source is an object and not a card: one that is cast again, or that comes back, is another source. An ability is
     * from what had it as it went on the stack, wherever that is by now.
     */
    private static MageObjectReference source(UUID fromId, MageObject from, Ability source, Game game) {
        if (source == null || source.getStackMomentSourceZCC() == 0 || !fromId.equals(source.getSourceId())) {
            // A spell has another id than its card, and the damage goes by the card.
            return new MageObjectReference(fromId, from == null ? 0 : from.getZoneChangeCounter(game), game);
        }
        // What triggers as a permanent dies is on the stack after it has left, and still from the permanent.
        Permanent permanent = source instanceof TriggeredAbility ? source.getSourcePermanentOrLKI(game) : null;
        return permanent == null ? new MageObjectReference(source) : new MageObjectReference(permanent, game);
    }

    /** Whether a single source has marked lethal damage on a creature. How much that is can go by its power: Zilortha. */
    public static boolean lethal(Permanent permanent, Game game) {
        boolean power = game.getState().getActivePowerInsteadOfToughnessForDamageLethalityFilters().stream().anyMatch(filter -> filter.match(permanent, game));
        int lethal = power ? Math.max(permanent.getPower().getValue(), 1) : permanent.getToughness().getValue();
        Map<MageObjectReference, Integer> marks = ((PermanentImpl) permanent).marks;
        return marks != null && marks.values().stream().anyMatch(damage -> damage >= lethal);
    }
}
