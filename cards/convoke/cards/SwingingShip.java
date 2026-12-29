// UNF 231a RARE Swinging Ship
// UNF 231b RARE Swinging Ship
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Lights;
import convoke.attractions.VisitAbility;
import java.util.UUID;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.DelayedTriggeredAbility;
import mage.abilities.condition.common.FirstCombatPhaseCondition;
import mage.abilities.effects.OneShotEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.TurnPhase;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.permanent.Permanent;
import mage.game.turn.TurnMod;
import mage.watchers.common.AttackedThisTurnWatcher;

public final class SwingingShip extends CardImpl implements Attraction {

    public SwingingShip(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — After the first combat phase this turn, there's an additional combat phase. At the beginning of that combat, untap all creatures that attacked this turn.
        this.addAbility(new VisitAbility(Lights.of(setInfo, "26", "46"), new SwingingShipEffect()));
    }

    private SwingingShip(final SwingingShip card) {
        super(card);
    }

    @Override
    public SwingingShip copy() {
        return new SwingingShip(this);
    }
}

class SwingingShipEffect extends OneShotEffect {

    SwingingShipEffect() {
        super(Outcome.Benefit);
        staticText = "after the first combat phase this turn, there's an additional combat phase. At the beginning of that combat, untap all creatures that attacked this turn";
    }

    private SwingingShipEffect(final SwingingShipEffect effect) {
        super(effect);
    }

    @Override
    public SwingingShipEffect copy() {
        return new SwingingShipEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        if (!FirstCombatPhaseCondition.instance.apply(game, source)) {
            return false;
        }
        TurnMod combat = new TurnMod(game.getActivePlayerId()).withExtraPhase(TurnPhase.COMBAT, TurnPhase.COMBAT);
        game.getState().getTurnMods().add(combat);
        game.addDelayedTriggeredAbility(new SwingingShipTriggeredAbility(combat.getId()), source);
        return true;
    }
}

class SwingingShipTriggeredAbility extends DelayedTriggeredAbility {

    private final UUID combatId;
    private boolean begun = false;

    SwingingShipTriggeredAbility(UUID combatId) {
        super(new SwingingShipUntapEffect(), Duration.EndOfTurn);
        this.combatId = combatId;
        setTriggerPhrase("At the beginning of that combat, ");
    }

    private SwingingShipTriggeredAbility(final SwingingShipTriggeredAbility ability) {
        super(ability);
        this.combatId = ability.combatId;
        this.begun = ability.begun;
    }

    @Override
    public SwingingShipTriggeredAbility copy() {
        return new SwingingShipTriggeredAbility(this);
    }

    @Override
    public boolean checkEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.PHASE_CHANGED || event.getType() == GameEvent.EventType.COMBAT_PHASE_PRE
                || event.getType() == GameEvent.EventType.CLEANUP_STEP_PRE;
    }

    @Override
    public boolean checkTrigger(GameEvent event, Game game) {
        switch (event.getType()) {
            case PHASE_CHANGED:
                begun = combatId.equals(event.getSourceId());
                return false;
            case CLEANUP_STEP_PRE:
                // It was for this turn only, and it would wait for the next one if this had no combat phase.
                game.getState().getTurnMods().removeIf(mod -> mod.getId().equals(combatId));
                return false;
            default:
                return begun;
        }
    }
}

class SwingingShipUntapEffect extends OneShotEffect {

    SwingingShipUntapEffect() {
        super(Outcome.Benefit);
        staticText = "untap all creatures that attacked this turn";
    }

    private SwingingShipUntapEffect(final SwingingShipUntapEffect effect) {
        super(effect);
    }

    @Override
    public SwingingShipUntapEffect copy() {
        return new SwingingShipUntapEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        AttackedThisTurnWatcher watcher = game.getState().getWatcher(AttackedThisTurnWatcher.class);
        if (watcher == null) {
            return false;
        }
        for (MageObjectReference attacker : watcher.getAttackedThisTurnCreatures()) {
            Permanent permanent = attacker.getPermanent(game);
            if (permanent != null && permanent.isCreature(game)) {
                permanent.untap(game);
            }
        }
        return true;
    }
}
