package convoke.rules;

import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import mage.Mana;
import mage.abilities.Ability;
import mage.abilities.SpellAbility;
import mage.abilities.common.PayMoreToCastAsThoughtItHadFlashAbility;
import mage.abilities.costs.mana.ManaCost;
import mage.abilities.keyword.JumpStartAbility;
import mage.abilities.keyword.RetraceAbility;
import mage.cards.Card;
import mage.constants.SpellAbilityCastMode;
import mage.constants.SpellAbilityType;
import mage.game.Game;

/** Which single cost is being paid with mana. ManaPool.pay is told of the whole, and says here what the mana is put to. */
public final class Paying {

    private static Mana used = null;
    /** Which spell was cast last, and what of its costs was there before any other was added. */
    private static UUID cast = null;
    private static List<UUID> first = new ArrayList<>();

    private Paying() {
    }

    public static void with(Mana usedManaToPay) {
        used = usedManaToPay;
    }

    /** A spell is being cast, and nothing was added to its costs yet. Perhaps they are something else than its mana cost. */
    public static void begins(Ability ability, boolean instead) {
        cast = ability.getId();
        first = new ArrayList<>();
        if (!instead) {
            for (ManaCost cost : ability.getManaCostsToPay()) {
                first.add(cost.getId());
            }
        }
    }

    /**
     * False when what is being paid is no part of the spell's mana cost: a kicker or another additional cost, or
     * whatever is paid instead of the mana cost. True also when nothing of this spell is being paid yet.
     */
    public static boolean forManaCost(Ability ability, Game game) {
        if (!(ability instanceof SpellAbility)) {
            return false;
        }
        SpellAbility spell = (SpellAbility) ability;
        // The cost of a prototype is its mana cost.
        boolean prototype = spell.getSpellAbilityCastMode() == SpellAbilityCastMode.PROTOTYPE;
        if (!prototype && instead(spell)) {
            return false;
        }
        Card card = game.getCard(spell.getSourceId());
        List<UUID> printed = new ArrayList<>();
        for (ManaCost cost : prototype || card == null ? spell.getManaCosts() : card.getManaCost()) {
            printed.add(cost.getId());
        }
        if (spell.getId().equals(cast)) {
            // None of it, if the spell is free.
            printed.retainAll(first);
        }
        for (ManaCost cost : spell.getManaCostsToPay()) {
            // What is printed goes by the same id among the costs that are to be paid. So does a kicker that is
            // written like it, but that comes after.
            boolean mana = printed.remove(cost.getId());
            if (cost.getUsedManaToPay() == used) {
                return mana;
            }
        }
        return true;
    }

    /** Whether this is another way to cast the card, for a cost that is not its mana cost but may be written just like it. */
    private static boolean instead(SpellAbility spell) {
        if (spell instanceof RetraceAbility || spell instanceof JumpStartAbility || spell instanceof PayMoreToCastAsThoughtItHadFlashAbility) {
            // These cost more, and not something else.
            return false;
        }
        return spell.getSpellAbilityCastMode() != SpellAbilityCastMode.NORMAL || spell.getSpellAbilityType() == SpellAbilityType.BASE_ALTERNATE;
    }
}
