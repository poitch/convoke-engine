// DRK 106 UNCOMMON Reflecting Mirror
package convoke.cards;

import java.util.HashSet;
import java.util.UUID;
import mage.MageItem;
import mage.abilities.Ability;
import mage.abilities.SpellAbility;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.CostAdjuster;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.costs.mana.GenericManaCost;
import mage.abilities.effects.OneShotEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.TargetController;
import mage.filter.FilterPlayer;
import mage.filter.FilterSpell;
import mage.filter.predicate.Predicate;
import mage.filter.predicate.mageobject.TargetsPlayerPredicate;
import mage.filter.predicate.other.NumberOfTargetsPredicate;
import mage.game.Game;
import mage.game.stack.Spell;
import mage.players.Player;
import mage.target.Target;
import mage.target.TargetPlayer;
import mage.target.TargetSpell;
import mage.util.CardUtil;

public final class ReflectingMirror extends CardImpl {

    public ReflectingMirror(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "{4}");

        // {X}, {T}: Change the target of target spell with a single target if that target is you. The new target must be a player. X is twice the mana value of that spell.
        this.addAbility(new ReflectingMirrorAbility());
    }

    private ReflectingMirror(final ReflectingMirror card) {
        super(card);
    }

    @Override
    public ReflectingMirror copy() {
        return new ReflectingMirror(this);
    }
}

class ReflectingMirrorAbility extends SimpleActivatedAbility {

    private static final FilterPlayer you = new FilterPlayer("you");
    private static final FilterSpell filter = new FilterSpell("spell with a single target if that target is you");

    static {
        you.add(TargetController.YOU.getPlayerPredicate());
        filter.add(new NumberOfTargetsPredicate(1));
        filter.add(new TargetsPlayerPredicate(you));
    }

    ReflectingMirrorAbility() {
        super(new ReflectingMirrorEffect(), new GenericManaCost(0));
        this.addCost(new TapSourceCost());
        this.addTarget(new TargetSpell(filter));
        this.setCostAdjuster(ReflectingMirrorAdjuster.instance);
    }

    private ReflectingMirrorAbility(final ReflectingMirrorAbility ability) {
        super(ability);
    }

    @Override
    public ReflectingMirrorAbility copy() {
        return new ReflectingMirrorAbility(this);
    }

    @Override
    public String getRule() {
        return "{X}, {T}: Change the target of target spell with a single target if that target is you. "
                + "The new target must be a player. X is twice the mana value of that spell.";
    }
}

enum ReflectingMirrorAdjuster implements CostAdjuster {
    instance;

    @Override
    public void increaseCost(Ability ability, Game game) {
        int least = Integer.MAX_VALUE;
        for (UUID spellId : game.inCheckPlayableState()
                ? ability.getTargets().get(0).possibleTargets(ability.getControllerId(), ability, game)
                : new HashSet<>(ability.getTargets().get(0).getTargets())) {
            Spell spell = game.getSpell(spellId);
            least = spell == null ? least : Math.min(least, spell.getManaValue());
        }
        if (least < Integer.MAX_VALUE) {
            CardUtil.increaseCost(ability, 2 * least);
        }
    }
}

class ReflectingMirrorEffect extends OneShotEffect {

    ReflectingMirrorEffect() {
        super(Outcome.Benefit);
        staticText = "change the target of target spell with a single target if that target is you. The new target must be a player";
    }

    private ReflectingMirrorEffect(final ReflectingMirrorEffect effect) {
        super(effect);
    }

    @Override
    public ReflectingMirrorEffect copy() {
        return new ReflectingMirrorEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player controller = game.getPlayer(source.getControllerId());
        Spell spell = game.getStack().getSpell(getTargetPointer().getFirst(game, source));
        if (controller == null || spell == null) {
            return false;
        }
        // The Mirror's controller says which, among those the spell could have been aimed at.
        FilterPlayer filter = new FilterPlayer("player to be the new target of " + spell.getName());
        filter.add((Predicate<Player>) (player, inGame) -> couldBe(player.getId(), spell, inGame));
        TargetPlayer other = new TargetPlayer(1, 1, true, filter);
        if (!other.canChoose(controller.getId(), source, game)
                || !controller.choose(outcome, other, source, game) || other.getFirstTarget() == null) {
            return false;
        }
        UUID playerId = other.getFirstTarget();
        return spell.chooseNewTargets(game, controller.getId(), true, true, (Predicate<MageItem>) (item, inGame) -> item.getId().equals(playerId));
    }

    /** Whether that is another player than the spell is aimed at, and a legal target for it. */
    private static boolean couldBe(UUID playerId, Spell spell, Game game) {
        for (SpellAbility ability : spell.getSpellAbilities()) {
            for (UUID modeId : ability.getModes().getSelectedModes()) {
                for (Target target : ability.getModes().get(modeId).getTargets()) {
                    if (!target.getTargets().isEmpty()) {
                        return !target.contains(playerId) && target.canTarget(ability.getControllerId(), playerId, ability, game);
                    }
                }
            }
        }
        return false;
    }
}
