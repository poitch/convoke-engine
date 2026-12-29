// CLB 264 RARE Alaundo the Seer
// CLB 412 RARE Alaundo the Seer
// CLB 523 RARE Alaundo the Seer
package convoke.cards;

import java.util.UUID;
import mage.MageInt;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.TriggeredAbilityImpl;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.effects.ContinuousEffectImpl;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.keyword.HasteAbility;
import mage.cards.Card;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Layer;
import mage.constants.Outcome;
import mage.constants.SubLayer;
import mage.constants.SubType;
import mage.constants.SuperType;
import mage.constants.Zone;
import mage.counters.CounterType;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.permanent.Permanent;
import mage.game.stack.Spell;
import mage.game.stack.StackObject;
import mage.players.Player;
import mage.target.TargetCard;
import mage.target.common.TargetCardInHand;
import mage.util.CardUtil;

public final class AlaundoTheSeer extends CardImpl {

    public AlaundoTheSeer(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{G}{U}");
        this.supertype.add(SuperType.LEGENDARY);
        this.subtype.add(SubType.HUMAN);
        this.subtype.add(SubType.SHAMAN);
        this.power = new MageInt(3);
        this.toughness = new MageInt(5);

        // {T}: Draw a card, then exile a card from your hand and put a number of time counters on it equal to its mana value. It gains "When the last time counter is removed from this card, if it's exiled, you may cast it without paying its mana cost. If you cast a creature spell this way, it gains haste until end of turn." Then remove a time counter from each other card you own in exile.
        this.addAbility(new SimpleActivatedAbility(new AlaundoTheSeerEffect(), new TapSourceCost()));
    }

    private AlaundoTheSeer(final AlaundoTheSeer card) {
        super(card);
    }

    @Override
    public AlaundoTheSeer copy() {
        return new AlaundoTheSeer(this);
    }
}

class AlaundoTheSeerEffect extends OneShotEffect {

    AlaundoTheSeerEffect() {
        super(Outcome.DrawCard);
        staticText = "draw a card, then exile a card from your hand and put a number of time counters on it equal to its mana value. It gains \"When the last time counter is removed from this card, if it's exiled, you may cast it without paying its mana cost. If you cast a creature spell this way, it gains haste until end of turn.\" Then remove a time counter from each other card you own in exile";
    }

    private AlaundoTheSeerEffect(final AlaundoTheSeerEffect effect) {
        super(effect);
    }

    @Override
    public AlaundoTheSeerEffect copy() {
        return new AlaundoTheSeerEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player controller = game.getPlayer(source.getControllerId());
        if (controller == null) {
            return false;
        }
        controller.drawCards(1, source, game);
        Card exiled = null;
        if (!controller.getHand().isEmpty()) {
            TargetCard target = new TargetCardInHand().withChooseHint("to exile");
            controller.choose(Outcome.Exile, controller.getHand(), target, source, game);
            Card card = controller.getHand().get(target.getFirstTarget(), game);
            if (card != null) {
                exiled = card.getMainCard();
                controller.moveCards(card, Zone.EXILED, source, game);
                if (game.getState().getZone(exiled.getId()) == Zone.EXILED) {
                    game.addEffect(new AlaundoTheSeerGainEffect(new MageObjectReference(exiled, game)), source);
                    exiled.addCounters(CounterType.TIME.createInstance(exiled.getManaValue()), source.getControllerId(), source, game);
                }
            }
        }
        for (Card card : game.getExile().getCardsOwned(game, controller.getId())) {
            if ((exiled == null || !card.getMainCard().getId().equals(exiled.getId())) && card.getCounters(game).getCount(CounterType.TIME) > 0) {
                card.removeCounters(CounterType.TIME.createInstance(), source, game);
            }
        }
        return true;
    }
}

class AlaundoTheSeerGainEffect extends ContinuousEffectImpl {

    private final MageObjectReference exiled;
    private final Ability ability;

    AlaundoTheSeerGainEffect(MageObjectReference exiled) {
        super(Duration.Custom, Layer.AbilityAddingRemovingEffects_6, SubLayer.NA, Outcome.AddAbility);
        this.exiled = exiled;
        this.ability = new AlaundoTheSeerTriggeredAbility();
    }

    private AlaundoTheSeerGainEffect(final AlaundoTheSeerGainEffect effect) {
        super(effect);
        this.exiled = effect.exiled;
        this.ability = effect.ability.copy();
    }

    @Override
    public AlaundoTheSeerGainEffect copy() {
        return new AlaundoTheSeerGainEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Card card = game.getCard(exiled.getSourceId());
        if (card == null || !exiled.refersTo(card, game) || game.getState().getZone(card.getId()) != Zone.EXILED) {
            discard();
            return false;
        }
        game.getState().addOtherAbility(card, ability, false);
        return true;
    }
}

class AlaundoTheSeerTriggeredAbility extends TriggeredAbilityImpl {

    AlaundoTheSeerTriggeredAbility() {
        super(Zone.EXILED, new AlaundoTheSeerCastEffect());
    }

    private AlaundoTheSeerTriggeredAbility(final AlaundoTheSeerTriggeredAbility ability) {
        super(ability);
    }

    @Override
    public AlaundoTheSeerTriggeredAbility copy() {
        return new AlaundoTheSeerTriggeredAbility(this);
    }

    @Override
    public boolean checkEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.COUNTER_REMOVED;
    }

    @Override
    public boolean checkTrigger(GameEvent event, Game game) {
        Card card = game.getCard(getSourceId());
        return card != null && event.getTargetId().equals(getSourceId()) && event.getData().equals(CounterType.TIME.getName())
                && game.getState().getZone(card.getId()) == Zone.EXILED && card.getCounters(game).getCount(CounterType.TIME) == 0;
    }

    @Override
    public boolean checkInterveningIfClause(Game game) {
        return game.getState().getZone(getSourceId()) == Zone.EXILED;
    }

    @Override
    public String getRule() {
        return "When the last time counter is removed from this card, if it's exiled, you may cast it without paying its mana cost. "
                + "If you cast a creature spell this way, it gains haste until end of turn.";
    }
}

class AlaundoTheSeerCastEffect extends OneShotEffect {

    AlaundoTheSeerCastEffect() {
        super(Outcome.PlayForFree);
        staticText = "you may cast it without paying its mana cost. If you cast a creature spell this way, it gains haste until end of turn";
    }

    private AlaundoTheSeerCastEffect(final AlaundoTheSeerCastEffect effect) {
        super(effect);
    }

    @Override
    public AlaundoTheSeerCastEffect copy() {
        return new AlaundoTheSeerCastEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        Card card = game.getCard(source.getSourceId());
        if (player == null || card == null || !CardUtil.castSpellWithAttributesForFree(player, source, game, card)) {
            return false;
        }
        for (StackObject object : game.getStack()) {
            if (object instanceof Spell && !((Spell) object).isCopy() && ((Spell) object).getMainCard().getId().equals(card.getMainCard().getId()) && object.isCreature(game)) {
                Card cast = ((Spell) object).getCard();
                game.addEffect(new AlaundoTheSeerHasteEffect(new MageObjectReference(cast.getId(), cast.getZoneChangeCounter(game) + 1, game)), source);
                break;
            }
        }
        return true;
    }
}

class AlaundoTheSeerHasteEffect extends ContinuousEffectImpl {

    private final MageObjectReference creature;

    AlaundoTheSeerHasteEffect(MageObjectReference creature) {
        super(Duration.EndOfTurn, Layer.AbilityAddingRemovingEffects_6, SubLayer.NA, Outcome.AddAbility);
        this.creature = creature;
    }

    private AlaundoTheSeerHasteEffect(final AlaundoTheSeerHasteEffect effect) {
        super(effect);
        this.creature = effect.creature;
    }

    @Override
    public AlaundoTheSeerHasteEffect copy() {
        return new AlaundoTheSeerHasteEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Permanent permanent = creature.getPermanent(game);
        if (permanent == null) {
            return false;
        }
        permanent.addAbility(HasteAbility.getInstance(), source.getSourceId(), game);
        return true;
    }
}
