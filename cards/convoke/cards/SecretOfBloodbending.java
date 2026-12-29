// TLA 337 MYTHIC Secret of Bloodbending
// TLA 69 MYTHIC Secret of Bloodbending
package convoke.cards;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.condition.common.WaterbendedCondition;
import mage.abilities.decorator.ConditionalOneShotEffect;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.ExileSpellEffect;
import mage.abilities.effects.common.turn.ControlTargetPlayerNextTurnEffect;
import mage.abilities.keyword.WaterbendAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.WatcherScope;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.players.Player;
import mage.target.common.TargetOpponent;
import mage.watchers.Watcher;

public final class SecretOfBloodbending extends CardImpl {

    public SecretOfBloodbending(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.SORCERY}, "{U}{U}{U}{U}");
        this.subtype.add(SubType.LESSON);

        // As an additional cost to cast this spell, you may waterbend {10}.
        this.addAbility(new WaterbendAbility(10));

        // You control target opponent during their next combat phase. If this spell's additional cost was paid, you control that player during their next turn instead.
        this.getSpellAbility().addEffect(new ConditionalOneShotEffect(
                new ControlTargetPlayerNextTurnEffect(), new SecretOfBloodbendingEffect(), WaterbendedCondition.instance,
                "you control target opponent during their next combat phase. If this spell's additional cost was paid, you control that player during their next turn instead. "
                        + "<i>(You see all cards that player could see and make all decisions for them.)</i>"
        ));
        this.getSpellAbility().addTarget(new TargetOpponent());
        this.getSpellAbility().addWatcher(new SecretOfBloodbendingWatcher());

        // Exile Secret of Bloodbending.
        this.getSpellAbility().addEffect(new ExileSpellEffect().concatBy("<br>"));
    }

    private SecretOfBloodbending(final SecretOfBloodbending card) {
        super(card);
    }

    @Override
    public SecretOfBloodbending copy() {
        return new SecretOfBloodbending(this);
    }
}

class SecretOfBloodbendingEffect extends OneShotEffect {

    SecretOfBloodbendingEffect() {
        super(Outcome.Benefit);
        staticText = "you control target opponent during their next combat phase";
    }

    private SecretOfBloodbendingEffect(final SecretOfBloodbendingEffect effect) {
        super(effect);
    }

    @Override
    public SecretOfBloodbendingEffect copy() {
        return new SecretOfBloodbendingEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        UUID playerId = getTargetPointer().getFirst(game, source);
        if (playerId == null) {
            return false;
        }
        SecretOfBloodbendingWatcher watcher = game.getState().getWatcher(SecretOfBloodbendingWatcher.class);
        if (watcher == null) {
            return false;
        }
        watcher.await(playerId, source.getControllerId());
        return true;
    }
}

/**
 * Takes control as the phase begins, before anything can trigger, and lets go as whatever phase comes after it does.
 * To control somebody is nothing that goes on the stack.
 */
class SecretOfBloodbendingWatcher extends Watcher {

    /** By the player whose combat phase it will be: who is to control them then. */
    private final Map<UUID, List<UUID>> awaited = new HashMap<>();
    /** The players controlled in this combat phase, as often as somebody took control. */
    private final List<UUID> controlled = new ArrayList<>();

    SecretOfBloodbendingWatcher() {
        super(WatcherScope.GAME);
    }

    void await(UUID playerId, UUID controllerId) {
        awaited.computeIfAbsent(playerId, key -> new ArrayList<>()).add(controllerId);
    }

    @Override
    public void watch(GameEvent event, Game game) {
        if (event.getType() == GameEvent.EventType.PHASE_CHANGED) {
            for (UUID playerId : controlled) {
                Player player = game.getPlayer(playerId);
                if (player != null) {
                    player.setGameUnderYourControl(game, true, false);
                    game.informPlayers(player.getLogName() + " is no longer controlled by somebody else for this combat phase");
                }
            }
            controlled.clear();
        } else if (event.getType() == GameEvent.EventType.COMBAT_PHASE_PRE) {
            List<UUID> controllers = awaited.remove(game.getActivePlayerId());
            if (controllers == null) {
                return;
            }
            for (UUID controllerId : controllers) {
                Player controller = game.getPlayer(controllerId);
                if (controller != null && controller.isInGame() && controller.controlPlayersTurn(game, game.getActivePlayerId(), " (Secret of Bloodbending)")) {
                    controlled.add(game.getActivePlayerId());
                }
            }
        }
    }
}
