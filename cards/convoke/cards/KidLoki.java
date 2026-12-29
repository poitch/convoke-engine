// MSH 63 UNCOMMON Kid Loki
package convoke.cards;

import convoke.rules.Entering;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import mage.MageInt;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.common.DrawNthCardTriggeredAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.ContinuousEffectImpl;
import mage.abilities.effects.common.counter.AddCountersSourceEffect;
import mage.abilities.keyword.HexproofAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Layer;
import mage.constants.Outcome;
import mage.constants.SubLayer;
import mage.constants.SubType;
import mage.constants.SuperType;
import mage.constants.WatcherScope;
import mage.counters.CounterType;
import mage.filter.StaticFilters;
import mage.game.Game;
import mage.game.events.CountersAddedEvent;
import mage.game.events.GameEvent;
import mage.game.permanent.Permanent;
import mage.watchers.Watcher;

public final class KidLoki extends CardImpl {

    public KidLoki(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{U}");
        this.supertype.add(SuperType.LEGENDARY);
        this.subtype.add(SubType.GOD);
        this.subtype.add(SubType.HERO);
        this.subtype.add(SubType.VILLAIN);
        this.power = new MageInt(1);
        this.toughness = new MageInt(1);

        // Each creature you control that you've put one or more +1/+1 counters on this turn has hexproof.
        this.addAbility(new SimpleStaticAbility(new KidLokiEffect()), new KidLokiWatcher());

        // Whenever you draw your second card each turn, put a +1/+1 counter on Kid Loki.
        this.addAbility(new DrawNthCardTriggeredAbility(new AddCountersSourceEffect(CounterType.P1P1.createInstance()), false, 2));
    }

    private KidLoki(final KidLoki card) {
        super(card);
    }

    @Override
    public KidLoki copy() {
        return new KidLoki(this);
    }
}

class KidLokiEffect extends ContinuousEffectImpl {

    KidLokiEffect() {
        super(Duration.WhileOnBattlefield, Layer.AbilityAddingRemovingEffects_6, SubLayer.NA, Outcome.AddAbility);
        staticText = "each creature you control that you've put one or more +1/+1 counters on this turn has hexproof";
    }

    private KidLokiEffect(final KidLokiEffect effect) {
        super(effect);
    }

    @Override
    public KidLokiEffect copy() {
        return new KidLokiEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        KidLokiWatcher watcher = game.getState().getWatcher(KidLokiWatcher.class);
        if (watcher == null) {
            return false;
        }
        for (Permanent permanent : game.getBattlefield().getActivePermanents(StaticFilters.FILTER_CONTROLLED_CREATURE, source.getControllerId(), source, game)) {
            if (watcher.put(source.getControllerId(), permanent, game)) {
                permanent.addAbility(HexproofAbility.getInstance(), source.getSourceId(), game);
            }
        }
        return true;
    }
}

/** What each player has put +1/+1 counters on this turn. */
class KidLokiWatcher extends Watcher {

    private final Map<UUID, Set<MageObjectReference>> marked = new HashMap<>();

    KidLokiWatcher() {
        super(WatcherScope.GAME);
    }

    private static MageObjectReference reference(Permanent permanent, Game game) {
        // One that enters with counters has them put on it before it is there.
        return new MageObjectReference(permanent, game, Entering.moves(permanent, game));
    }

    @Override
    public void watch(GameEvent event, Game game) {
        if (event.getType() != GameEvent.EventType.COUNTERS_ADDED) {
            return;
        }
        Permanent permanent = game.getPermanent(event.getTargetId());
        if (permanent == null) {
            permanent = game.getPermanentEntering(event.getTargetId());
        }
        if (permanent == null) {
            return;
        }
        for (UUID playerId : game.getState().getPlayersInRange(permanent.getControllerId(), game)) {
            if (((CountersAddedEvent) event).hasCounters(CounterType.P1P1, playerId)) {
                marked.computeIfAbsent(playerId, x -> new HashSet<>()).add(reference(permanent, game));
            }
        }
    }

    @Override
    public void reset() {
        super.reset();
        marked.clear();
    }

    boolean put(UUID playerId, Permanent permanent, Game game) {
        return marked.containsKey(playerId) && marked.get(playerId).contains(reference(permanent, game));
    }
}
