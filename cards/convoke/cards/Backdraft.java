// LEG 132 UNCOMMON Backdraft
package convoke.cards;

import convoke.rules.Computers;
import convoke.rules.SpellDamageWatcher;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.OneShotEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.choices.Choice;
import mage.choices.ChoiceImpl;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.filter.FilterPlayer;
import mage.filter.predicate.Predicate;
import mage.game.Game;
import mage.players.Player;
import mage.target.TargetPlayer;

public final class Backdraft extends CardImpl {

    public Backdraft(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.INSTANT}, "{1}{R}");

        // Choose a player who cast one or more sorcery spells this turn. Backdraft deals damage to that player equal to half the damage dealt by one of those sorcery spells this turn, rounded down.
        this.getSpellAbility().addEffect(new BackdraftEffect());
        this.getSpellAbility().addWatcher(new SpellDamageWatcher());
    }

    private Backdraft(final Backdraft card) {
        super(card);
    }

    @Override
    public Backdraft copy() {
        return new Backdraft(this);
    }
}

class BackdraftPredicate implements Predicate<Player> {

    private final Set<UUID> players;

    BackdraftPredicate(Set<UUID> players) {
        this.players = players;
    }

    @Override
    public boolean apply(Player input, Game game) {
        return players.contains(input.getId());
    }

    @Override
    public String toString() {
        return "Cast a sorcery spell this turn";
    }
}

class BackdraftEffect extends OneShotEffect {

    BackdraftEffect() {
        super(Outcome.Damage);
        staticText = "Choose a player who cast one or more sorcery spells this turn. {this} deals damage to that player equal to half the damage dealt by one of those sorcery spells this turn, rounded down";
    }

    private BackdraftEffect(final BackdraftEffect effect) {
        super(effect);
    }

    @Override
    public BackdraftEffect copy() {
        return new BackdraftEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player controller = game.getPlayer(source.getControllerId());
        SpellDamageWatcher watcher = game.getState().getWatcher(SpellDamageWatcher.class);
        if (controller == null || watcher == null || watcher.sorcerers().isEmpty()) {
            return false;
        }
        FilterPlayer filter = new FilterPlayer("player who cast a sorcery spell this turn");
        filter.add(new BackdraftPredicate(watcher.sorcerers()));
        TargetPlayer target = new TargetPlayer(1, 1, true, filter);
        if (!target.canChoose(controller.getId(), source, game) || !controller.choose(outcome, target, source, game)) {
            return false;
        }
        Player player = game.getPlayer(target.getFirstTarget());
        if (player == null) {
            return false;
        }
        List<UUID> spells = watcher.sorceries(player.getId());
        UUID chosen = spells.get(0);
        for (UUID spellId : spells) {
            chosen = watcher.damage(spellId) > watcher.damage(chosen) ? spellId : chosen;
        }
        if (spells.size() > 1 && !Computers.decides(controller)) {
            Choice choice = new ChoiceImpl(true);
            choice.setMessage("Choose a sorcery spell");
            Map<String, String> names = new LinkedHashMap<>();
            for (UUID spellId : spells) {
                names.put(spellId.toString(), watcher.name(spellId) + " (" + watcher.damage(spellId) + " damage)");
            }
            choice.setKeyChoices(names);
            if (controller.choose(outcome, choice, game) && choice.getChoiceKey() != null) {
                chosen = UUID.fromString(choice.getChoiceKey());
            }
        }
        player.damage(watcher.damage(chosen) / 2, source.getSourceId(), source, game);
        return true;
    }
}
