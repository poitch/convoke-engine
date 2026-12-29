package convoke.rules;

import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.DelayedTriggeredAbility;
import mage.abilities.effects.ContinuousRuleModifyingEffectImpl;
import mage.abilities.effects.OneShotEffect;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.events.ZoneChangeEvent;
import mage.game.permanent.Permanent;

/** Untaps a target and has it phase out, for as long as the thing that did it is there. */
public class HoldOutEffect extends OneShotEffect {

    private final boolean tapped;

    /** With `tapped`, for as long as that remains tapped, and the end of it is a triggered ability. */
    public HoldOutEffect(boolean tapped, String text) {
        super(Outcome.Benefit);
        this.tapped = tapped;
        staticText = text;
    }

    private HoldOutEffect(final HoldOutEffect effect) {
        super(effect);
        this.tapped = effect.tapped;
    }

    @Override
    public HoldOutEffect copy() {
        return new HoldOutEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Permanent permanent = game.getPermanent(getTargetPointer().getFirst(game, source));
        if (permanent == null) {
            return false;
        }
        permanent.untap(game);
        MageObjectReference holder = new MageObjectReference(source.getSourceId(), source.getStackMomentSourceZCC(), game);
        Permanent there = holder.getPermanent(game);
        if (there == null && !tapped) {
            // It would be back before it was gone.
            return true;
        }
        MageObjectReference held = new MageObjectReference(permanent, game);
        permanent.phaseOut(game);
        if (there != null && (!tapped || there.isTapped())) {
            game.addEffect(new HeldOutEffect(held, holder, tapped), source);
            game.addDelayedTriggeredAbility(new LetInAbility(held, holder, tapped), source);
        }
        return true;
    }
}

class HeldOutEffect extends ContinuousRuleModifyingEffectImpl {

    private final MageObjectReference held;
    private final MageObjectReference holder;
    private final boolean tapped;

    HeldOutEffect(MageObjectReference held, MageObjectReference holder, boolean tapped) {
        super(Duration.Custom, Outcome.Neutral);
        this.held = held;
        this.holder = holder;
        this.tapped = tapped;
    }

    private HeldOutEffect(final HeldOutEffect effect) {
        super(effect);
        this.held = effect.held;
        this.holder = effect.holder;
        this.tapped = effect.tapped;
    }

    @Override
    public HeldOutEffect copy() {
        return new HeldOutEffect(this);
    }

    @Override
    public boolean checksEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.PHASE_IN;
    }

    @Override
    public boolean applies(GameEvent event, Ability source, Game game) {
        Permanent there = holder.getPermanent(game);
        if (there == null || tapped && !there.isTapped()) {
            discard();
            return false;
        }
        return held.refersTo(event.getTargetId(), game);
    }
}

class LetInAbility extends DelayedTriggeredAbility {

    private final MageObjectReference holder;
    private final boolean tapped;

    LetInAbility(MageObjectReference held, MageObjectReference holder, boolean tapped) {
        super(new LetInEffect(held), Duration.Custom, true, false);
        this.holder = holder;
        this.tapped = tapped;
        this.usesStack = tapped;
    }

    private LetInAbility(final LetInAbility ability) {
        super(ability);
        this.holder = ability.holder;
        this.tapped = ability.tapped;
    }

    @Override
    public LetInAbility copy() {
        return new LetInAbility(this);
    }

    @Override
    public boolean checkEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.ZONE_CHANGE
                || tapped && event.getType() == GameEvent.EventType.UNTAPPED;
    }

    @Override
    public boolean checkTrigger(GameEvent event, Game game) {
        return event.getTargetId().equals(holder.getSourceId())
                && (event.getType() == GameEvent.EventType.UNTAPPED || ((ZoneChangeEvent) event).getFromZone() == Zone.BATTLEFIELD);
    }

    @Override
    public String getRule() {
        return "When {this} becomes untapped or leaves the battlefield, that permanent phases in.";
    }
}

class LetInEffect extends OneShotEffect {

    private final MageObjectReference held;

    LetInEffect(MageObjectReference held) {
        super(Outcome.Benefit);
        this.held = held;
        staticText = "that permanent phases in";
    }

    private LetInEffect(final LetInEffect effect) {
        super(effect);
        this.held = effect.held;
    }

    @Override
    public LetInEffect copy() {
        return new LetInEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Permanent permanent = held.getPermanent(game);
        return permanent != null && !permanent.isPhasedIn() && permanent.phaseIn(game);
    }
}
