// DRK 91 UNCOMMON Whippoorwill
package convoke.cards;

import convoke.rules.StaysPut;
import java.util.UUID;
import mage.MageInt;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.DelayedTriggeredAbility;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.effects.ContinuousRuleModifyingEffectImpl;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.ExileTargetEffect;
import mage.abilities.effects.common.ruleModifying.CantRegenerateTargetEffect;
import mage.cards.Card;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.events.ZoneChangeEvent;
import mage.game.permanent.Permanent;
import mage.target.common.TargetCreaturePermanent;
import mage.target.targetpointer.FixedTarget;

public final class Whippoorwill extends CardImpl {

    public Whippoorwill(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{G}");
        this.subtype.add(SubType.BIRD);
        this.power = new MageInt(1);
        this.toughness = new MageInt(1);

        // {G}{G}, {T}: Target creature can't be regenerated this turn. Damage that would be dealt to that creature this turn can't be prevented or dealt instead to another permanent or player. When the creature dies this turn, exile the creature.
        Ability ability = new SimpleActivatedAbility(new CantRegenerateTargetEffect(Duration.EndOfTurn, "target creature"), new ManaCostsImpl<>("{G}{G}"));
        ability.addEffect(new WhippoorwillDamageEffect());
        ability.addEffect(new WhippoorwillEffect());
        ability.addCost(new TapSourceCost());
        ability.addTarget(new TargetCreaturePermanent());
        this.addAbility(ability);
    }

    private Whippoorwill(final Whippoorwill card) {
        super(card);
    }

    @Override
    public Whippoorwill copy() {
        return new Whippoorwill(this);
    }
}

class WhippoorwillDamageEffect extends ContinuousRuleModifyingEffectImpl {

    WhippoorwillDamageEffect() {
        super(Duration.EndOfTurn, Outcome.Detriment);
        staticText = "Damage that would be dealt to that creature this turn can't be prevented or dealt instead to another permanent or player";
    }

    private WhippoorwillDamageEffect(final WhippoorwillDamageEffect effect) {
        super(effect);
    }

    @Override
    public WhippoorwillDamageEffect copy() {
        return new WhippoorwillDamageEffect(this);
    }

    @Override
    public boolean checksEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.PREVENT_DAMAGE;
    }

    @Override
    public boolean applies(GameEvent event, Ability source, Game game) {
        return event.getTargetId() != null && event.getTargetId().equals(getTargetPointer().getFirst(game, source));
    }
}

class WhippoorwillEffect extends OneShotEffect {

    WhippoorwillEffect() {
        super(Outcome.Exile);
        staticText = "When the creature dies this turn, exile the creature";
    }

    private WhippoorwillEffect(final WhippoorwillEffect effect) {
        super(effect);
    }

    @Override
    public WhippoorwillEffect copy() {
        return new WhippoorwillEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Permanent permanent = game.getPermanent(getTargetPointer().getFirst(game, source));
        if (permanent == null) {
            return false;
        }
        StaysPut.add(permanent.getId(), game);
        game.addDelayedTriggeredAbility(new WhippoorwillAbility(new MageObjectReference(permanent, game)), source);
        return true;
    }
}

class WhippoorwillAbility extends DelayedTriggeredAbility {

    private final MageObjectReference creature;

    WhippoorwillAbility(MageObjectReference creature) {
        super(new ExileTargetEffect("exile the creature"), Duration.EndOfTurn, true);
        this.creature = creature;
        setTriggerPhrase("When the creature dies this turn, ");
    }

    private WhippoorwillAbility(final WhippoorwillAbility ability) {
        super(ability);
        this.creature = ability.creature;
    }

    @Override
    public WhippoorwillAbility copy() {
        return new WhippoorwillAbility(this);
    }

    @Override
    public boolean checkEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.ZONE_CHANGE;
    }

    @Override
    public boolean checkTrigger(GameEvent event, Game game) {
        ZoneChangeEvent change = (ZoneChangeEvent) event;
        Card card = game.getCard(event.getTargetId());
        if (!change.isDiesEvent() || !event.getTargetId().equals(creature.getSourceId())
                || change.getTarget().getZoneChangeCounter(game) != creature.getZoneChangeCounter() || card == null) {
            return false;
        }
        getEffects().setTargetPointer(new FixedTarget(card, game));
        return true;
    }
}
