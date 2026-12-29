// UNF 234a RARE Tunnel of Love
// UNF 234b RARE Tunnel of Love
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Lights;
import convoke.attractions.VisitAbility;
import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.ExileReturnBattlefieldNextEndStepTargetEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.filter.StaticFilters;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.target.TargetPermanent;
import mage.target.common.TargetOpponent;
import mage.target.targetpointer.FixedTargets;

public final class TunnelOfLove extends CardImpl implements Attraction {

    public TunnelOfLove(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Choose an opponent. They choose a creature they control, then you choose a creature you control. You may exile the chosen creatures. If you do, return them to the battlefield under their owners' control at the beginning of the next end step. Otherwise, the chosen creatures fight each other.
        this.addAbility(new VisitAbility(Lights.of(setInfo, "26", "36"), new TunnelOfLoveEffect()));
    }

    private TunnelOfLove(final TunnelOfLove card) {
        super(card);
    }

    @Override
    public TunnelOfLove copy() {
        return new TunnelOfLove(this);
    }
}

class TunnelOfLoveEffect extends OneShotEffect {

    TunnelOfLoveEffect() {
        super(Outcome.Benefit);
        staticText = "choose an opponent. They choose a creature they control, then you choose a creature you control. You may exile the chosen creatures. If you do, return them to the battlefield under their owners' control at the beginning of the next end step. Otherwise, the chosen creatures fight each other";
    }

    private TunnelOfLoveEffect(final TunnelOfLoveEffect effect) {
        super(effect);
    }

    @Override
    public TunnelOfLoveEffect copy() {
        return new TunnelOfLoveEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        if (player == null) {
            return false;
        }
        TargetOpponent opponents = new TargetOpponent(true);
        if (!player.choose(Outcome.Neutral, opponents, source, game)) {
            return false;
        }
        Permanent theirs = choose(game.getPlayer(opponents.getFirstTarget()), source, game);
        Permanent mine = choose(player, source, game);
        List<Permanent> both = new ArrayList<>();
        if (theirs != null) {
            both.add(theirs);
        }
        if (mine != null) {
            both.add(mine);
        }
        if (both.isEmpty()) {
            return false;
        }
        String names = theirs == null ? mine.getLogName() : mine == null ? theirs.getLogName() : theirs.getLogName() + " and " + mine.getLogName();
        if (player.chooseUse(Outcome.Neutral, "Exile " + names + " until the next end step?", both.size() == 2 ? "Otherwise they fight" : null, "Exile", both.size() == 2 ? "Fight" : "Don't", source, game)) {
            return new ExileReturnBattlefieldNextEndStepTargetEffect().returnExiledOnly(true)
                    .setTargetPointer(new FixedTargets(both, game)).apply(game, source);
        }
        return both.size() < 2 || mine.fight(theirs, source, game);
    }

    private static Permanent choose(Player player, Ability source, Game game) {
        if (player == null) {
            return null;
        }
        TargetPermanent target = new TargetPermanent(1, 1, StaticFilters.FILTER_CONTROLLED_CREATURE, true);
        if (!target.canChoose(player.getId(), source, game) || !player.choose(Outcome.Neutral, target, source, game)) {
            return null;
        }
        Permanent permanent = game.getPermanent(target.getFirstTarget());
        if (permanent != null) {
            game.informPlayers(player.getLogName() + " chooses " + permanent.getLogName());
        }
        return permanent;
    }
}
