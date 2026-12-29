package convoke;

import convoke.rules.Paying;
import java.util.ArrayList;
import java.util.EnumSet;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import mage.MageObject;
import mage.ConditionalMana;
import mage.Mana;
import mage.abilities.Ability;
import mage.abilities.ActivatedAbility;
import mage.abilities.Mode;
import mage.abilities.TriggeredAbility;
import mage.abilities.costs.Cost;
import mage.abilities.costs.mana.HybridManaCost;
import mage.abilities.costs.mana.ManaCost;
import mage.abilities.costs.mana.ManaCosts;
import mage.abilities.effects.Effect;
import mage.abilities.mana.ActivatedManaAbilityImpl;
import mage.abilities.mana.ManaOptions;
import mage.cards.Card;
import mage.cards.CardImpl;
import mage.constants.AbilityType;
import mage.constants.AsThoughEffectType;
import mage.constants.ColoredManaSymbol;
import mage.constants.ManaType;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.combat.CombatGroup;
import mage.game.command.CommandObject;
import mage.game.permanent.Permanent;
import mage.game.stack.Spell;
import mage.game.stack.StackObject;
import mage.players.ManaPool;
import mage.players.ManaPoolItem;
import mage.players.PlayerImpl;
import mage.target.Target;
import mage.util.CardUtil;

/** What see.rs asks about a game that is easier to say in XMage's own terms. */
public class Look {
    private static final Set<Zone> OPEN = EnumSet.of(Zone.BATTLEFIELD, Zone.GRAVEYARD, Zone.EXILED, Zone.COMMAND);

    /**
     * All that a spell's or an ability's chosen modes aim at, each thing once. Something that has been in
     * another zone since is not what it aimed at, although XMage gives it the same id.
     */
    public static List<UUID> targets(Ability ability, Game game) {
        Set<UUID> all = new LinkedHashSet<>();
        Set<UUID> gone = new HashSet<>();
        for (UUID id : ability.getModes().getSelectedModes()) {
            Mode mode = ability.getModes().get(id);
            for (Target target : mode.getTargets()) {
                if (target.isChosen(game)) {
                    for (UUID it : target.getTargets()) {
                        (target.hasChangedZones(it, game) ? gone : all).add(it);
                    }
                }
            }
            for (Effect effect : mode.getEffects()) {
                if (effect.getTargetPointer() != null) {
                    for (UUID it : effect.getTargetPointer().getTargets(game, ability)) {
                        if (!gone.contains(it)) {
                            all.add(it);
                        }
                    }
                }
            }
        }
        return new ArrayList<>(all);
    }
    /**
     * What an ability on the stack is from, or null if that has moved since and does not lie open where it
     * went: it is face down, being cast, or in a hand or a library. If it has moved more than once nobody
     * may know that it is the same, unless it is a commander in the command zone. (What triggers when it
     * leaves counts from there.)
     */
    public static UUID source(Ability ability, Game game) {
        UUID id = ability.getSourceId();
        int then = ability.getStackMomentSourceZCC();
        int moved = game.getState().getZoneChangeCounter(id) - then;
        Card card = game.getCard(id);
        if (card == null || then == 0 || moved == 0) {
            return id;
        }
        boolean twice = moved > 1 || ability instanceof TriggeredAbility && ((TriggeredAbility) ability).isLeavesTheBattlefieldTrigger();
        boolean open = false;
        for (UUID part : CardUtil.getObjectParts(card)) {
            Permanent permanent = game.getPermanent(part);
            if (permanent != null ? permanent.isFaceDown(game) : game.getCard(part).isFaceDown(game)) {
                return null;
            }
            Zone zone = game.getState().getZone(part);
            open |= twice ? zone == Zone.COMMAND : OPEN.contains(zone);
        }
        return open ? id : null;
    }
    /**
     * Where the game is, for whoever may want to pass here: the turn's number, whose it is, the step,
     * whether something attacks this player or what is theirs, and then for each thing on the stack from
     * the top its id, whose it is, and whether it aims at this player or at something of theirs.
     */
    public static List<Object> spot(UUID player, Game game) {
        List<Object> all = new ArrayList<>();
        all.add(game.getTurnNum());
        all.add(game.getActivePlayerId());
        all.add(game.getTurnStepType() == null ? 0 : game.getTurnStepType().getIndex());
        boolean attacked = false;
        for (CombatGroup group : game.getCombat().getGroups()) {
            attacked |= !group.getAttackers().isEmpty() && belongs(group.getDefenderId(), player, game);
        }
        all.add(attacked);
        for (StackObject object : game.getStack()) {
            boolean aimed = false;
            if (!player.equals(object.getControllerId())) {
                for (UUID target : targets(object.getStackAbility(), game)) {
                    aimed |= belongs(target, player, game);
                }
            }
            all.add(object.getId());
            all.add(object.getControllerId());
            all.add(aimed);
        }
        return all;
    }
    private static boolean belongs(UUID id, UUID player, Game game) {
        return player.equals(id) || player.equals(game.getControllerId(id));
    }
    /** What an ability on top of the stack is known by: whose, what it is from and what it says. */
    public static String top(Game game) {
        StackObject top = game.getStack().getFirstOrNull();
        if (top == null || top instanceof Spell) {
            return "";
        }
        MageObject from = game.getObject(top.getSourceId());
        String name = from == null ? "" : from.getName();
        return top.getControllerId() + " " + name + " " + top.getStackAbility().getRule(name);
    }
    /** What was chosen for X, or -1. */
    public static int x(Ability ability, Game game) {
        return CardUtil.getSourceCostsTag(game, ability, "X", -1);
    }
    /** The texts of the modes that were chosen, where there was a choice. */
    public static List<String> modes(Ability ability) {
        List<String> all = new ArrayList<>();
        if (ability.isModal()) {
            for (UUID id : ability.getModes().getSelectedModes()) {
                Mode mode = ability.getModes().get(id);
                all.add(mode.getEffects().getText(mode));
            }
        }
        return all;
    }
    /** Whether something lets this player look at a card that lies face down. */
    public static boolean mayLook(Card card, UUID player, Game game) {
        return !game.getContinuousEffects().asThough(card.getId(), AsThoughEffectType.LOOK_AT_FACE_DOWN, null, player, game).isEmpty();
    }
    /** The mana it takes to cast or activate this now. X is still X. */
    public static String cost(ActivatedAbility ability, Game game) {
        ActivatedAbility copy = ability.copy();
        copy.adjustX(game);
        game.getContinuousEffects().costModification(copy, game);
        return copy.getManaCostsToPay().getText();
    }
    /**
     * The mana abilities a player can use to pay some of a cost, picked the way HumanPlayer does it
     * once a source is clicked. If none of them helps, all are there.
     */
    public static List<ActivatedManaAbilityImpl> sources(PlayerImpl player, Ability paying, ManaCost unpaid, Game game) {
        boolean cares = false;
        if (paying.getAbilityType() == AbilityType.SPELL) {
            CardImpl card = (CardImpl) game.getCard(paying.getSourceId());
            cares = card != null && card.caresAboutManaColor(game);
        }
        List<MageObject> from = new ArrayList<>();
        from.addAll(game.getBattlefield().getAllActivePermanents(player.getId()));
        from.addAll(convoke.rules.Piracy.lands(player.getId(), paying, game));
        from.addAll(player.getHand().getCards(game));
        from.addAll(player.getGraveyard().getCards(game));
        for (CommandObject object : game.getState().getCommand()) {
            if (player.getId().equals(object.getControllerId())) {
                from.add(object);
            }
        }
        List<ActivatedManaAbilityImpl> all = new ArrayList<>();
        List<ActivatedManaAbilityImpl> good = new ArrayList<>();
        ManaOptions available = null;
        for (MageObject object : from) {
            Zone zone = game.getState().getZone(object.getId());
            // Something cannot pay for itself.
            if (zone == null || paying.isManaAbility() && object.getId().equals(paying.getSourceId())) {
                continue;
            }
            Map<UUID, ActivatedManaAbilityImpl> usable = player.getUseableManaAbilities(object, zone, game);
            if (usable.isEmpty()) {
                continue;
            }
            if (!cares) {
                usable = Fixes.ways(unpaid, usable);
            }
            for (ActivatedManaAbilityImpl ability : usable.values()) {
                if (!ability.getManaCosts().isEmpty()) {
                    if (available == null) {
                        available = player.getManaAvailable(game);
                    }
                    if (!available.enough(ability.getManaCosts().getMana())) {
                        continue;
                    }
                }
                all.add(ability);
                for (Mana mana : ability.getNetMana(game)) {
                    if (helps(mana, paying, unpaid, game)) {
                        good.add(ability);
                        break;
                    }
                }
            }
        }
        return good.isEmpty() ? all : good;
    }
    /** The kinds of mana in a player's pool that can pay some of a cost, and how much of each is of use. */
    public static List<String> floating(PlayerImpl player, Ability paying, ManaCost unpaid, Game game) {
        ManaPool pool = player.getManaPool();
        List<Mana> there = new ArrayList<>();
        there.add(pool.getMana());
        for (ConditionalMana mana : pool.getConditionalMana()) {
            if (mana.apply(paying, game, mana.getManaProducerId(), unpaid)) {
                there.add(mana);
            }
        }
        List<String> out = new ArrayList<>();
        for (ManaType type : KINDS) {
            int many = 0;
            for (Mana mana : there) {
                many += mana.get(type);
            }
            if (many > 0 && pays(type, paying, unpaid, game)) {
                out.add(type.name() + " " + Math.max(1, Math.min(many, unpaid.manaValue())));
            }
        }
        return out;
    }
    private static final ManaType[] KINDS = {ManaType.WHITE, ManaType.BLUE, ManaType.BLACK, ManaType.RED, ManaType.GREEN, ManaType.COLORLESS};

    private static boolean helps(Mana mana, Ability paying, ManaCost unpaid, Game game) {
        if (mana.getAny() > 0) {
            return true;
        }
        for (ManaType type : KINDS) {
            if (mana.get(type) > 0 && pays(type, paying, unpaid, game)) {
                return true;
            }
        }
        return false;
    }
    /**
     * Whether one mana of this kind can go towards a cost, also where it counts as another kind. That can depend on
     * the part it pays: North Star is for the mana cost and not for a kicker.
     */
    private static boolean pays(ManaType type, Ability paying, ManaCost unpaid, Game game) {
        if (unpaid instanceof ManaCosts) {
            for (ManaCost part : (ManaCosts<ManaCost>) unpaid) {
                if (pays(type, paying, part, game)) {
                    return true;
                }
            }
            return false;
        }
        ManaPoolItem item = new ManaPoolItem();
        item.add(type, 1);
        Paying.with(unpaid.getUsedManaToPay());
        try {
            for (ManaType as : KINDS) {
                if (takes(unpaid, as)
                        && game.getContinuousEffects().asThoughMana(as, item, paying.getSourceId(), paying, paying.getControllerId(), game) == type) {
                    return true;
                }
            }
            return false;
        } finally {
            Paying.with(null);
        }
    }
    /** Whether a part of a cost can be paid with this kind of mana. HybridManaCost.testPay says yes to too much. */
    private static boolean takes(ManaCost cost, ManaType type) {
        Mana mana = new Mana(type);
        if (cost instanceof HybridManaCost) {
            for (ColoredManaSymbol color : ColoredManaSymbol.values()) {
                if (mana.getColor(color) > 0 && cost.containsColor(color)) {
                    return true;
                }
            }
            return false;
        }
        return cost.testPay(mana);
    }
    /** How often a mana ability can be of use for a cost: once if it taps or gives up what it is on. */
    public static int often(ActivatedManaAbilityImpl ability, ManaCost unpaid, Game game) {
        if (!ability.getManaCosts().isEmpty()) {
            return 1;
        }
        for (Cost cost : ability.getCosts()) {
            if (cost.getClass().getSimpleName().contains("Source")) {
                return 1;
            }
        }
        return Math.max(1, Math.min(ability.getMaxMoreActivationsThisTurn(game), unpaid.manaValue()));
    }
    /** The colours a player will be asked to choose between if this mana ability is used to pay a cost. */
    public static String colors(ActivatedManaAbilityImpl ability, ManaCost unpaid, Game game) {
        List<Mana> all = ability.getNetMana(game);
        String out = "";
        for (ColoredManaSymbol color : ColoredManaSymbol.values()) {
            if (!unpaid.containsColor(color)) {
                continue;
            }
            for (Mana mana : all) {
                if (mana.getAny() > 0 || all.size() > 1 && mana.getColor(color) > 0) {
                    out += color.toString();
                    break;
                }
            }
        }
        return out.length() > 1 ? out : "";
    }
}
