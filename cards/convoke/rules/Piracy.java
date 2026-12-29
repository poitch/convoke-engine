package convoke.rules;

import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import mage.ConditionalMana;
import mage.Mana;
import mage.abilities.Ability;
import mage.abilities.ActivatedAbility;
import mage.abilities.SpellAbility;
import mage.abilities.costs.Cost;
import mage.abilities.costs.common.SacrificeSourceCost;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.mana.ActivatedManaAbilityImpl;
import mage.abilities.mana.conditional.ManaCondition;
import mage.constants.AbilityType;
import mage.game.Game;
import mage.game.permanent.Permanent;

/** Until end of turn, a player may tap lands they don't control for mana, and spend it only to cast spells. */
public final class Piracy {

    private Piracy() {
    }

    private static String key(UUID playerId) {
        return "piracy" + playerId;
    }

    public static void begin(UUID playerId, Game game) {
        game.getState().setValue(key(playerId), game.getTurnNum());
    }

    private static boolean sails(UUID playerId, Game game) {
        return Integer.valueOf(game.getTurnNum()).equals(game.getState().getValue(key(playerId)));
    }

    private static boolean abroad(Permanent land, UUID playerId, Game game) {
        return land != null && land.isLand(game) && !land.isControlledBy(playerId);
    }

    /** ActivatedAbilityImpl asks here when the ability is not the player's own. */
    public static boolean may(ActivatedAbility ability, UUID playerId, Game game) {
        return ability instanceof ActivatedManaAbilityImpl
                && sails(playerId, game)
                && ability.getCosts().stream().anyMatch(TapSourceCost.class::isInstance)
                // Nobody can sacrifice what somebody else controls.
                && ability.getCosts().stream().noneMatch(SacrificeSourceCost.class::isInstance)
                && abroad(game.getPermanent(ability.getSourceId()), playerId, game);
    }

    /** The lands of others that could help to pay. */
    public static List<Permanent> lands(UUID playerId, Ability paying, Game game) {
        List<Permanent> lands = new ArrayList<>();
        if (paying.getAbilityType() == AbilityType.SPELL && sails(playerId, game)) {
            for (Permanent permanent : game.getBattlefield().getAllActivePermanents()) {
                if (abroad(permanent, playerId, game)) {
                    lands.add(permanent);
                }
            }
        }
        return lands;
    }

    /** The mana of an ability: ManaEffect asks here before it goes into a pool. */
    public static Mana only(Mana mana, Ability source, Game game) {
        if (mana == null || mana.count() == 0 || !(source instanceof ActivatedManaAbilityImpl)
                || !sails(source.getControllerId(), game)
                || !abroad(game.getPermanentOrLKIBattlefield(source.getSourceId()), source.getControllerId(), game)) {
            return mana;
        }
        return new PirateMana(mana);
    }
}

class PirateMana extends ConditionalMana {

    PirateMana(Mana mana) {
        super(mana);
        staticText = "Spend this mana only to cast spells.";
        addCondition(new PirateManaCondition(mana instanceof ConditionalMana ? (ConditionalMana) mana : null));
    }

    private PirateMana(final PirateMana mana) {
        super(mana);
    }

    @Override
    public PirateMana copy() {
        return new PirateMana(this);
    }
}

/** Only for spells, and for what the land itself allows. */
class PirateManaCondition extends ManaCondition {

    private final ConditionalMana before;

    PirateManaCondition(ConditionalMana before) {
        this.before = before;
    }

    @Override
    public boolean apply(Game game, Ability source) {
        return source instanceof SpellAbility && !source.isActivated();
    }

    @Override
    public boolean apply(Game game, Ability source, UUID originalId, Cost costToPay) {
        return apply(game, source) && (before == null || before.apply(source, game, originalId, costToPay));
    }
}
