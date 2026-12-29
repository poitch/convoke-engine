// LEG 77 UNCOMMON Silhouette
package convoke.cards;

import java.util.Collection;
import java.util.Collections;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.PreventionEffectImpl;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.game.Game;
import mage.game.events.DamageEvent;
import mage.game.events.GameEvent;
import mage.game.stack.Spell;
import mage.game.stack.StackObject;
import mage.target.Target;
import mage.target.common.TargetCreaturePermanent;

public final class Silhouette extends CardImpl {

    public Silhouette(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.INSTANT}, "{1}{U}");

        // Choose target creature. If a spell or ability that targets that creature would cause a source to deal damage to that creature this turn, prevent that damage.
        this.getSpellAbility().addEffect(new SilhouetteEffect());
        this.getSpellAbility().addTarget(new TargetCreaturePermanent());
    }

    private Silhouette(final Silhouette card) {
        super(card);
    }

    @Override
    public Silhouette copy() {
        return new Silhouette(this);
    }
}

class SilhouetteEffect extends PreventionEffectImpl {

    SilhouetteEffect() {
        super(Duration.EndOfTurn, Integer.MAX_VALUE, false);
        staticText = "Choose target creature. If a spell or ability that targets that creature would cause a source to deal damage to that creature this turn, prevent that damage";
    }

    private SilhouetteEffect(final SilhouetteEffect effect) {
        super(effect);
    }

    @Override
    public SilhouetteEffect copy() {
        return new SilhouetteEffect(this);
    }

    @Override
    public boolean applies(GameEvent event, Ability source, Game game) {
        UUID creatureId = getTargetPointer().getFirst(game, source);
        if (!super.applies(event, source, game) || !(event instanceof DamageEvent) || ((DamageEvent) event).isCombatDamage()
                || creatureId == null || !creatureId.equals(event.getTargetId())) {
            return false;
        }
        // What causes it is what resolves, and that is still on top of the stack.
        StackObject cause = game.getStack().getFirstOrNull();
        if (cause == null) {
            return false;
        }
        Collection<? extends Ability> abilities = cause instanceof Spell ? ((Spell) cause).getSpellAbilities() : Collections.singletonList(cause.getStackAbility());
        for (Ability ability : abilities) {
            for (UUID modeId : ability.getModes().getSelectedModes()) {
                for (Target target : ability.getModes().get(modeId).getTargets()) {
                    if (!target.isNotTarget() && target.getTargets().contains(creatureId)) {
                        return true;
                    }
                }
            }
        }
        return false;
    }
}
