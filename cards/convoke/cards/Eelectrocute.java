// UNF 106 COMMON Eelectrocute
// UNF 392 COMMON Eelectrocute
package convoke.cards;

import convoke.dice.RollsWatcher;
import java.util.HashSet;
import java.util.Set;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.AsThoughEffectImpl;
import mage.abilities.effects.ReplacementEffectImpl;
import mage.abilities.effects.common.DamageTargetEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.AsThoughEffectType;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.WatcherScope;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.events.ZoneChangeEvent;
import mage.game.stack.Spell;
import mage.target.common.TargetAnyTarget;
import mage.watchers.Watcher;

public final class Eelectrocute extends CardImpl {

    public Eelectrocute(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.INSTANT}, "{1}{R}");

        // Eelectrocute deals 2 damage to any target.
        this.getSpellAbility().addEffect(new DamageTargetEffect(2));
        this.getSpellAbility().addTarget(new TargetAnyTarget());

        // You may cast this card from your graveyard as long as you've rolled a 6 this turn. If you cast it this way and it would be put into your graveyard, exile it instead.
        Ability ability = new SimpleStaticAbility(Zone.ALL, new EelectrocuteCastEffect());
        ability.addEffect(new EelectrocuteExileEffect());
        this.addAbility(ability, new RollsWatcher());
        this.getSpellAbility().addWatcher(new EelectrocuteWatcher());
    }

    private Eelectrocute(final Eelectrocute card) {
        super(card);
    }

    @Override
    public Eelectrocute copy() {
        return new Eelectrocute(this);
    }
}

class EelectrocuteCastEffect extends AsThoughEffectImpl {

    EelectrocuteCastEffect() {
        super(AsThoughEffectType.CAST_FROM_NOT_OWN_HAND_ZONE, Duration.EndOfGame, Outcome.Benefit);
        staticText = "You may cast this card from your graveyard as long as you've rolled a 6 this turn";
    }

    private EelectrocuteCastEffect(final EelectrocuteCastEffect effect) {
        super(effect);
    }

    @Override
    public EelectrocuteCastEffect copy() {
        return new EelectrocuteCastEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        return true;
    }

    @Override
    public boolean applies(UUID objectId, Ability source, UUID affectedControllerId, Game game) {
        RollsWatcher watcher = game.getState().getWatcher(RollsWatcher.class);
        return objectId.equals(source.getSourceId()) && source.isControlledBy(affectedControllerId)
                && game.getState().getZone(objectId) == Zone.GRAVEYARD && watcher != null && watcher.six(affectedControllerId);
    }
}

class EelectrocuteExileEffect extends ReplacementEffectImpl {

    EelectrocuteExileEffect() {
        super(Duration.EndOfGame, Outcome.Exile);
        staticText = "If you cast it this way and it would be put into your graveyard, exile it instead";
    }

    private EelectrocuteExileEffect(final EelectrocuteExileEffect effect) {
        super(effect);
    }

    @Override
    public EelectrocuteExileEffect copy() {
        return new EelectrocuteExileEffect(this);
    }

    @Override
    public boolean checksEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.ZONE_CHANGE;
    }

    @Override
    public boolean applies(GameEvent event, Ability source, Game game) {
        ZoneChangeEvent change = (ZoneChangeEvent) event;
        Spell spell = event.getTargetId().equals(source.getSourceId()) ? game.getSpell(event.getTargetId()) : null;
        EelectrocuteWatcher watcher = game.getState().getWatcher(EelectrocuteWatcher.class);
        return spell != null && change.getFromZone() == Zone.STACK && change.getToZone() == Zone.GRAVEYARD
                && watcher != null && watcher.thisWay(spell.getSourceId(), game);
    }

    @Override
    public boolean replaceEvent(GameEvent event, Ability source, Game game) {
        ((ZoneChangeEvent) event).setToZone(Zone.EXILED);
        return false;
    }
}

/** Which of them were cast by their own permission, and not by another's. */
class EelectrocuteWatcher extends Watcher {

    private final Set<String> cast = new HashSet<>();

    EelectrocuteWatcher() {
        super(WatcherScope.GAME);
    }

    private static String key(UUID cardId, Game game) {
        return cardId + " " + game.getState().getZoneChangeCounter(cardId);
    }

    @Override
    public void watch(GameEvent event, Game game) {
        if (event.getType() == GameEvent.EventType.SPELL_CAST && event.getApprovingObject() != null
                && event.getApprovingObject().getApprovingAbility().getEffects().stream().anyMatch(EelectrocuteCastEffect.class::isInstance)) {
            cast.add(key(event.getSourceId(), game));
        }
    }

    @Override
    public void reset() {
        super.reset();
        cast.clear();
    }

    boolean thisWay(UUID cardId, Game game) {
        return cast.contains(key(cardId, game));
    }
}
