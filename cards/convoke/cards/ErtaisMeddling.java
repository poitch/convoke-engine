// TMP 61 RARE Ertai's Meddling
package convoke.cards;

import convoke.rules.SwirledWordsEffect;
import java.util.UUID;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.DelayedTriggeredAbility;
import mage.abilities.SpellAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.costs.CostAdjuster;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.InfoEffect;
import mage.cards.Card;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.Zone;
import mage.counters.CounterType;
import mage.game.Game;
import mage.game.ZoneChangeInfo;
import mage.game.ZonesHandler;
import mage.game.events.GameEvent;
import mage.game.events.ZoneChangeEvent;
import mage.game.stack.Spell;
import mage.players.Player;
import mage.target.TargetSpell;
import mage.util.CardUtil;

public final class ErtaisMeddling extends CardImpl {

    public ErtaisMeddling(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.INSTANT}, "{X}{U}");

        // X can't be 0.
        Ability ability = new SimpleStaticAbility(Zone.ALL, new InfoEffect("X can't be 0"));
        ability.setRuleAtTheTop(true);
        this.addAbility(ability);
        this.getSpellAbility().setCostAdjuster(ErtaisMeddlingAdjuster.instance);

        // Target spell's controller exiles it with X delay counters on it.
        // At the beginning of each of that player's upkeeps, if that card is exiled, remove a delay counter from it. If the card has no delay counters on it, the player puts it onto the stack as a copy of the original spell.
        this.getSpellAbility().addEffect(new ErtaisMeddlingEffect());
        this.getSpellAbility().addTarget(new TargetSpell());
    }

    private ErtaisMeddling(final ErtaisMeddling card) {
        super(card);
    }

    @Override
    public ErtaisMeddling copy() {
        return new ErtaisMeddling(this);
    }
}

enum ErtaisMeddlingAdjuster implements CostAdjuster {
    instance;

    @Override
    public void prepareX(Ability ability, Game game) {
        ability.setVariableCostsMinMax(1, Integer.MAX_VALUE);
    }
}

class ErtaisMeddlingEffect extends OneShotEffect {

    ErtaisMeddlingEffect() {
        super(Outcome.Detriment);
        staticText = "Target spell's controller exiles it with X delay counters on it.<br>At the beginning of each of that player's upkeeps, if that card is exiled, remove a delay counter from it. If the card has no delay counters on it, the player puts it onto the stack as a copy of the original spell";
    }

    private ErtaisMeddlingEffect(final ErtaisMeddlingEffect effect) {
        super(effect);
    }

    @Override
    public ErtaisMeddlingEffect copy() {
        return new ErtaisMeddlingEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Spell spell = game.getStack().getSpell(getTargetPointer().getFirst(game, source));
        Player player = spell == null ? null : game.getPlayer(spell.getControllerId());
        int x = CardUtil.getSourceCostsTag(game, source, "X", 0);
        if (player == null || x < 1) {
            return false;
        }
        // A copy has none of the words that were changed in the text of the original.
        Spell original = new Spell(spell, game);
        Card card = game.getCard(spell.getSourceId());
        if (!player.moveCards(spell, Zone.EXILED, source, game) || spell.isCopy() || card == null
                || game.getState().getZone(card.getMainCard().getId()) != Zone.EXILED) {
            return true;
        }
        card = card.getMainCard();
        card.addCounters(CounterType.DELAY.createInstance(x), player.getId(), source, game);
        String key = "delayed spell " + card.getId() + " " + card.getZoneChangeCounter(game);
        game.getState().setValue(key, original);
        game.addDelayedTriggeredAbility(new ErtaisMeddlingAbility(player.getId(), new MageObjectReference(card, game), key), source);
        return true;
    }
}

class ErtaisMeddlingAbility extends DelayedTriggeredAbility {

    private final UUID playerId;
    private final MageObjectReference exiled;

    ErtaisMeddlingAbility(UUID playerId, MageObjectReference exiled, String key) {
        super(new ErtaisMeddlingCounterEffect(playerId, exiled, key), Duration.Custom, false);
        this.playerId = playerId;
        this.exiled = exiled;
        setTriggerPhrase("At the beginning of each of that player's upkeeps, if that card is exiled, ");
    }

    private ErtaisMeddlingAbility(final ErtaisMeddlingAbility ability) {
        super(ability);
        this.playerId = ability.playerId;
        this.exiled = ability.exiled;
    }

    @Override
    public ErtaisMeddlingAbility copy() {
        return new ErtaisMeddlingAbility(this);
    }

    @Override
    public boolean checkEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.UPKEEP_STEP_PRE;
    }

    static boolean there(MageObjectReference exiled, Game game) {
        return game.getState().getZone(exiled.getSourceId()) == Zone.EXILED
                && game.getState().getZoneChangeCounter(exiled.getSourceId()) == exiled.getZoneChangeCounter();
    }

    @Override
    public boolean checkTrigger(GameEvent event, Game game) {
        return game.isActivePlayer(playerId) && there(exiled, game);
    }

    @Override
    public boolean isInactive(Game game) {
        return !there(exiled, game);
    }
}

class ErtaisMeddlingCounterEffect extends OneShotEffect {

    private final UUID playerId;
    private final MageObjectReference exiled;
    private final String key;

    ErtaisMeddlingCounterEffect(UUID playerId, MageObjectReference exiled, String key) {
        super(Outcome.Neutral);
        this.playerId = playerId;
        this.exiled = exiled;
        this.key = key;
        staticText = "remove a delay counter from it. If the card has no delay counters on it, the player puts it onto the stack as a copy of the original spell";
    }

    private ErtaisMeddlingCounterEffect(final ErtaisMeddlingCounterEffect effect) {
        super(effect);
        this.playerId = effect.playerId;
        this.exiled = effect.exiled;
        this.key = effect.key;
    }

    @Override
    public ErtaisMeddlingCounterEffect copy() {
        return new ErtaisMeddlingCounterEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Card card = game.getCard(exiled.getSourceId());
        Player player = game.getPlayer(playerId);
        if (card == null || player == null || !ErtaisMeddlingAbility.there(exiled, game)) {
            return false;
        }
        card.removeCounters(CounterType.DELAY.getName(), 1, source, game);
        if (card.getCounters(game).getCount(CounterType.DELAY) > 0) {
            return true;
        }
        // It is not cast. It has the choices and the targets that the spell had.
        Spell spell = ((Spell) game.getState().getValue(key)).copy();
        spell.setControllerId(playerId);
        SwirledWordsEffect.see(spell, game);
        ZoneChangeEvent event = new ZoneChangeEvent(card.getId(), source, playerId, Zone.EXILED, Zone.STACK);
        if (!ZonesHandler.cast(new ZoneChangeInfo.Stack(event, spell), source, game)) {
            return false;
        }
        for (SpellAbility ability : spell.getSpellAbilities()) {
            ability.initSourceObjectZoneChangeCounter(game, true);
        }
        game.informPlayers(player.getLogName() + " puts " + spell.getLogName() + " onto the stack from exile");
        return true;
    }
}
