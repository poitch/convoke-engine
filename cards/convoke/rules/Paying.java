package convoke.rules;

import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import mage.Mana;
import mage.abilities.Ability;
import mage.abilities.SpellAbility;
import mage.abilities.common.PayMoreToCastAsThoughtItHadFlashAbility;
import mage.abilities.costs.mana.ManaCost;
import mage.abilities.costs.mana.VariableManaCost;
import mage.abilities.keyword.JumpStartAbility;
import mage.abilities.keyword.RetraceAbility;
import mage.cards.Card;
import mage.constants.ManaType;
import mage.constants.SpellAbilityCastMode;
import mage.constants.SpellAbilityType;
import mage.game.Game;
import mage.players.ManaPoolItem;

/** Which part of a cost is being paid with mana. Whoever pays, or asks what could pay, says here which part it is. */
public final class Paying {

    private static Mana used = null;
    /** Which spell was cast last, and what of its costs was there before any other was added. */
    private static UUID cast = null;
    private static List<UUID> first = new ArrayList<>();

    private Paying() {
    }

    /**
     * Mana is being spent on a part of a cost, or somebody asks whether it could be. A part is known by the mana that
     * was used for it. Null when that is over.
     */
    public static void with(Mana usedManaToPay) {
        used = usedManaToPay;
    }

    /** With which mana this part of a spell's cost could be paid as though it were mana of a type, or null. */
    public static ManaType asThough(ManaType type, ManaPoolItem mana, Ability paying, ManaCost part, Game game) {
        with(part.getUsedManaToPay());
        try {
            return game.getContinuousEffects().asThoughMana(type, mana, paying.getSourceId(), paying, paying.getControllerId(), game);
        } finally {
            with(null);
        }
    }

    /** A spell is being cast, and nothing was added to its costs yet, not even for what is spliced onto it. */
    public static void begins(Ability spell) {
        cast = spell.getId();
        first = new ArrayList<>();
        for (ManaCost cost : spell.getManaCostsToPay()) {
            first.add(cost.getId());
        }
    }

    /** An alternative cost was chosen, so nothing of what is paid is the mana cost, even if it is written like it. */
    public static void alternative(Ability ability) {
        if (ability.getId().equals(cast)) {
            first.clear();
        }
    }

    /**
     * False when what is being paid is no part of the spell's mana cost: a kicker or another additional cost, or
     * whatever is paid instead of the mana cost. When nothing is being paid, this is about whether the spell can be
     * cast at all, and true unless it would be for another cost.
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
        if (used == null) {
            return true;
        }
        Card card = game.getCard(spell.getSourceId());
        List<UUID> printed = new ArrayList<>();
        UUID x = null;
        for (ManaCost cost : prototype || card == null ? spell.getManaCosts() : card.getManaCost()) {
            printed.add(cost.getId());
            x = cost instanceof VariableManaCost ? cost.getId() : x;
        }
        if (spell.getId().equals(cast)) {
            // None of it, if the spell is free.
            printed.retainAll(first);
        }
        boolean hasX = printed.contains(x);
        for (ManaCost cost : spell.getManaCostsToPay()) {
            // What is printed goes by the same id among the costs that are to be paid. So does a kicker that is
            // written like it, but that comes after.
            boolean mana = printed.remove(cost.getId());
            if (cost.getUsedManaToPay() == used) {
                // "Spend only black mana on X" is a filter that only the mana for X has, however much there is left of it.
                return mana || hasX && cost.hasColorFilter();
            }
        }
        return false;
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
