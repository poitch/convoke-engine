package convoke;

import java.util.ArrayList;
import java.util.Collection;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import mage.ConditionalMana;
import mage.Mana;
import mage.abilities.Ability;
import mage.abilities.condition.Condition;
import mage.abilities.costs.mana.ManaCost;
import mage.abilities.costs.mana.ManaSymbols;
import mage.abilities.mana.ActivatedManaAbilityImpl;
import mage.abilities.mana.AnyColorManaAbility;
import mage.cards.Card;
import mage.filter.common.FilterCreatureForCombatBlock;
import mage.filter.predicate.permanent.ControllerIdPredicate;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.player.ai.SimulationNode2;
import mage.players.Player;
import mage.target.Target;
import mage.util.ManaUtil;

/** What XMage does itself, for the few cases in which it goes wrong. */
public class Fixes {
    private static boolean seated;

    /** Everybody sits where they are listed. XMage seats them at random at every match. */
    public static void keepSeats() {
        seated = true;
    }

    public static boolean seated() {
        return seated;
    }

    /**
     * The mana abilities of one thing that a player may want to pay with. XMage settles on one where it
     * can, even if that one costs a life and another does not, and on the first if none makes just the
     * color that is missing, though another makes any. Here it does so only among those that cost the
     * same. Where no color is missing it takes one that costs nothing, which is as it should be.
     */
    public static Map<UUID, ActivatedManaAbilityImpl> ways(ManaCost unpaid, Map<UUID, ActivatedManaAbilityImpl> usable) {
        if (!seated || unpaid == null || usable.size() < 2 || ManaSymbols.buildFromManaCost(unpaid).isEmpty()) {
            return ManaUtil.tryToAutoPay(unpaid, usable);
        }
        Map<String, Map<UUID, ActivatedManaAbilityImpl>> alike = new LinkedHashMap<>();
        for (Map.Entry<UUID, ActivatedManaAbilityImpl> one : usable.entrySet()) {
            ActivatedManaAbilityImpl ability = one.getValue();
            String price = ability.getCosts().size() + " " + ability.getEffects().size() + " " + (ability instanceof AnyColorManaAbility);
            alike.computeIfAbsent(price, x -> new LinkedHashMap<>()).put(one.getKey(), ability);
        }
        Map<UUID, ActivatedManaAbilityImpl> ways = new LinkedHashMap<>();
        for (Map<UUID, ActivatedManaAbilityImpl> some : alike.values()) {
            ways.putAll(ManaUtil.tryToAutoPay(unpaid, some));
        }
        return ways;
    }

    /** Whom something attacks that enters attacking, such as a token. XMage does not say what is asked about. */
    public static void attacking(Target target, UUID id, Game game) {
        Permanent creature = game.getPermanent(id);
        if (creature != null) {
            target.withTargetName("player, planeswalker, or battle for " + creature.getName() + " to attack");
        }
    }

    /**
     * Whether mana that can only be spent on some things can just as well be spent on them together
     * with this. XMage has every option once with such mana and once without, so a dozen creatures
     * exiled to Food Chain were thousands of options, and twenty would never have been counted. With
     * it is as good as without, though, when the option has the same limits already.
     */
    public static boolean limited(Mana option, Mana added) {
        if (!(option instanceof ConditionalMana) || !(added instanceof ConditionalMana)) {
            return false;
        }
        for (Condition condition : ((ConditionalMana) added).getConditions()) {
            if (!known((ConditionalMana) option, condition)) {
                return false;
            }
        }
        return sameScope((ConditionalMana) option, (ConditionalMana) added);
    }

    /** The option with that mana as well, and the limits it has. */
    public static Mana sum(Mana option, Mana added) {
        Mana more = new Mana();
        more.setToMana(added);
        Mana sum = option.copy();
        sum.add(more);
        return sum;
    }

    /** Whether it has that limit already. */
    public static boolean known(ConditionalMana mana, Condition condition) {
        for (Condition has : mana.getConditions()) {
            if (alike(has, condition)) {
                return true;
            }
        }
        return false;
    }

    /** Whether both are of one class and have the same in all their fields. Done in Rust, as is the next. */
    private static native boolean alike(Condition one, Condition other);

    /**
     * Says that these cards were shuffled, as a library is or a face-down pile. Whoever knew which is which
     * does not any more, and what they are called by then must not say it.
     */
    public static void shuffled(Collection<?> cards, Game game) {
        if (!game.isSimulation()) {
            tell(cards);
        }
    }

    /** The same cards as a pile that was shuffled, for a card with which XMage forgets to. */
    public static Set<Card> shuffle(Set<Card> cards, Game game) {
        List<Card> pile = new ArrayList<>(cards);
        Collections.shuffle(pile);
        shuffled(pile, game);
        return new LinkedHashSet<>(pile);
    }

    /** Done in Rust: it becomes an event of the name `shuffled`. */
    private static native void tell(Collection<?> cards);

    /** Whether all limits have to be met, for both of them. */
    private static native boolean sameScope(ConditionalMana one, ConditionalMana other);

    /**
     * XMage asks for blocks until they are allowed, but asks nobody whose creatures all block. When
     * such blocks are not allowed, as when the only one is of a creature that can't block alone, it
     * never stops. So this takes them back, and the player is asked again.
     */
    public static void block(Player player, int tries, Ability source, Game game, UUID defender) {
        if (tries > 1 && player.isHuman()) {
            FilterCreatureForCombatBlock free = new FilterCreatureForCombatBlock();
            free.add(new ControllerIdPredicate(defender));
            if (game.getBattlefield().count(free, player.getId(), source, game) == 0) {
                for (UUID id : new ArrayList<>(game.getCombat().getBlockers())) {
                    Permanent blocker = game.getPermanent(id);
                    if (blocker != null && blocker.isControlledBy(defender)) {
                        game.getCombat().removeBlocker(id, game);
                    }
                }
            }
        }
        player.selectBlockers(source, game, defender);
    }

    /**
     * Once a computer player has decided, only the moves they mean to make are looked at again. XMage
     * keeps every position they tried until they next think, and each is a copy of the whole game.
     */
    public static SimulationNode2 chosen(SimulationNode2 first) {
        SimulationNode2 node = first;
        while (node != null) {
            node.game = null;
            node.parent = null;
            List<SimulationNode2> next = node.children;
            node = next.isEmpty() ? null : next.get(0);
            next.clear();
            if (node != null) {
                next.add(node);
            }
        }
        return first;
    }
}
