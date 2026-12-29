// LEG 288 RARE North Star
package convoke.cards;

import convoke.rules.Paying;
import convoke.rules.Payment;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.costs.mana.GenericManaCost;
import mage.abilities.costs.mana.ManaCost;
import mage.abilities.effects.AsThoughEffectImpl;
import mage.abilities.effects.AsThoughManaEffect;
import mage.abilities.effects.OneShotEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.AsThoughEffectType;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.ManaType;
import mage.constants.Outcome;
import mage.constants.WatcherScope;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.stack.Spell;
import mage.players.ManaPoolItem;
import mage.watchers.Watcher;

public final class NorthStar extends CardImpl {

    public NorthStar(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "{4}");

        // {4}, {T}: For one spell this turn, you may spend mana as though it were mana of any type to pay that spell's mana cost. (Additional costs are still paid normally.)
        Ability ability = new SimpleActivatedAbility(new NorthStarEffect(), new GenericManaCost(4));
        ability.addEffect(new NorthStarManaEffect());
        ability.addCost(new TapSourceCost());
        this.addAbility(ability, new NorthStarWatcher());
    }

    private NorthStar(final NorthStar card) {
        super(card);
    }

    @Override
    public NorthStar copy() {
        return new NorthStar(this);
    }
}

class NorthStarEffect extends OneShotEffect {

    NorthStarEffect() {
        super(Outcome.Benefit);
        staticText = "For one spell this turn, you may spend mana as though it were mana of any type to pay that spell's mana cost. <i>(Additional costs are still paid normally.)</i>";
    }

    private NorthStarEffect(final NorthStarEffect effect) {
        super(effect);
    }

    @Override
    public NorthStarEffect copy() {
        return new NorthStarEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        NorthStarWatcher watcher = game.getState().getWatcher(NorthStarWatcher.class);
        if (watcher == null) {
            return false;
        }
        watcher.add(source.getControllerId());
        return true;
    }
}

class NorthStarManaEffect extends AsThoughEffectImpl implements AsThoughManaEffect {

    NorthStarManaEffect() {
        super(AsThoughEffectType.SPEND_OTHER_MANA, Duration.EndOfTurn, Outcome.Benefit);
        staticText = "";
    }

    private NorthStarManaEffect(final NorthStarManaEffect effect) {
        super(effect);
    }

    @Override
    public NorthStarManaEffect copy() {
        return new NorthStarManaEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        return true;
    }

    @Override
    public boolean applies(UUID objectId, Ability source, UUID affectedControllerId, Game game) {
        return false;
    }

    @Override
    public boolean applies(UUID objectId, Ability affectedAbility, Ability source, Game game, UUID playerId) {
        NorthStarWatcher watcher = game.getState().getWatcher(NorthStarWatcher.class);
        return Paying.forManaCost(affectedAbility, game) && source.isControlledBy(playerId) && watcher != null && watcher.left(playerId);
    }

    @Override
    public ManaType getAsThoughManaType(ManaType manaType, ManaPoolItem mana, UUID affectedControllerId, Ability source, Game game) {
        return mana.getFirstAvailable();
    }
}

/** How many spells may still be paid for with other mana. One that its own mana paid for has not used any of them up. */
class NorthStarWatcher extends Watcher {

    private final Map<UUID, Integer> left = new HashMap<>();

    NorthStarWatcher() {
        super(WatcherScope.GAME);
    }

    void add(UUID playerId) {
        left.merge(playerId, 1, Integer::sum);
    }

    boolean left(UUID playerId) {
        return left.getOrDefault(playerId, 0) > 0;
    }

    @Override
    public void watch(GameEvent event, Game game) {
        if (event.getType() != GameEvent.EventType.SPELL_CAST || !left(event.getPlayerId())) {
            return;
        }
        Spell spell = game.getStack().getSpell(event.getTargetId());
        if (spell == null) {
            return;
        }
        List<String> symbols = new ArrayList<>();
        for (ManaCost cost : spell.getSpellAbility().getManaCostsToPay()) {
            symbols.addAll(Arrays.asList(cost.getText().replace("}{", "} {").split(" ")));
        }
        if (!Payment.covers(symbols, spell.getSpellAbility().getManaCostsToPay().getUsedManaToPay())) {
            left.merge(event.getPlayerId(), -1, Integer::sum);
        }
    }

    @Override
    public void reset() {
        super.reset();
        left.clear();
    }
}
