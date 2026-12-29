// ALL 38 UNCOMMON Suffocation
package convoke.cards;

import convoke.rules.SpellDamageWatcher;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.common.CastOnlyIfConditionIsTrueAbility;
import mage.abilities.common.delayed.AtTheBeginOfNextUpkeepDelayedTriggeredAbility;
import mage.abilities.condition.Condition;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.CreateDelayedTriggeredAbilityEffect;
import mage.abilities.effects.common.DrawCardSourceControllerEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.game.Game;
import mage.players.Player;

public final class Suffocation extends CardImpl {

    public Suffocation(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.INSTANT}, "{1}{U}");

        // Cast this spell only if you were dealt damage this turn by a red instant or sorcery spell.
        this.addAbility(new CastOnlyIfConditionIsTrueAbility(SuffocationCondition.instance,
                "Cast this spell only if you were dealt damage this turn by a red instant or sorcery spell."), new SpellDamageWatcher());

        // Suffocation deals 4 damage to the controller of the last red instant or sorcery spell that dealt damage to you this turn.
        this.getSpellAbility().addEffect(new SuffocationEffect());

        // Draw a card at the beginning of the next turn's upkeep.
        this.getSpellAbility().addEffect(new CreateDelayedTriggeredAbilityEffect(
                new AtTheBeginOfNextUpkeepDelayedTriggeredAbility(new DrawCardSourceControllerEffect(1)), false).concatBy("<br>"));
    }

    private Suffocation(final Suffocation card) {
        super(card);
    }

    @Override
    public Suffocation copy() {
        return new Suffocation(this);
    }
}

enum SuffocationCondition implements Condition {
    instance;

    @Override
    public boolean apply(Game game, Ability source) {
        SpellDamageWatcher watcher = game.getState().getWatcher(SpellDamageWatcher.class);
        return watcher != null && watcher.lastRed(source.getControllerId()) != null;
    }

    @Override
    public String toString() {
        return "you were dealt damage this turn by a red instant or sorcery spell";
    }
}

class SuffocationEffect extends OneShotEffect {

    SuffocationEffect() {
        super(Outcome.Damage);
        staticText = "{this} deals 4 damage to the controller of the last red instant or sorcery spell that dealt damage to you this turn";
    }

    private SuffocationEffect(final SuffocationEffect effect) {
        super(effect);
    }

    @Override
    public SuffocationEffect copy() {
        return new SuffocationEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        SpellDamageWatcher watcher = game.getState().getWatcher(SpellDamageWatcher.class);
        Player player = watcher == null ? null : game.getPlayer(watcher.lastRed(source.getControllerId()));
        return player != null && player.damage(4, source.getSourceId(), source, game) > 0;
    }
}
