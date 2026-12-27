package convoke.dice;

import convoke.rules.Computers;
import mage.abilities.StaticAbility;
import mage.abilities.costs.Cost;
import mage.abilities.effects.common.InfoEffect;
import mage.constants.Outcome;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.util.CardUtil;

/** After you roll a die, you may pay something. If you do, increase or decrease the result by 1. */
public class AfterRollAbility extends StaticAbility {

    private final Cost price;
    private final boolean onceEachTurn;

    public AfterRollAbility(Cost price, boolean onceEachTurn) {
        super(Zone.BATTLEFIELD, new InfoEffect("After you roll a die, you may " + CardUtil.addCostVerb(price.getText())
                + ". If you do, increase or decrease the result by 1." + (onceEachTurn ? " Do this only once each turn." : "")));
        this.price = price;
        this.onceEachTurn = onceEachTurn;
    }

    private AfterRollAbility(final AfterRollAbility ability) {
        super(ability);
        this.price = ability.price.copy();
        this.onceEachTurn = ability.onceEachTurn;
    }

    @Override
    public AfterRollAbility copy() {
        return new AfterRollAbility(this);
    }

    int use(Player player, int result, int sides, Permanent permanent, Game game) {
        String key = "after a roll " + permanent.getId() + permanent.getZoneChangeCounter(game);
        Object used = onceEachTurn ? game.getState().getValue(key) : null;
        // A computer player makes the most of a die that is one short of it, and nothing else.
        if (used != null && (Integer) used == game.getTurnNum() || Computers.decides(player) && result != sides - 1) {
            return result;
        }
        Cost cost = price.copy();
        if (!cost.canPay(this, this, player.getId(), game)
                || !player.chooseUse(Outcome.Benefit, "You rolled " + result + ". " + CardUtil.getTextWithFirstCharUpperCase(CardUtil.addCostVerb(cost.getText()))
                + " to increase or decrease it by 1?", this, game)
                || !cost.pay(this, game, this, player.getId(), false, null)) {
            return result;
        }
        if (onceEachTurn) {
            game.getState().setValue(key, game.getTurnNum());
        }
        boolean more = Computers.decides(player) || player.chooseUse(Outcome.Benefit, "You rolled " + result + ". Increase or decrease it?", null, "Increase", "Decrease", this, game);
        int now = more ? result + 1 : result - 1;
        game.informPlayers(player.getLogName() + (more ? " increases " : " decreases ") + result + " to " + now + CardUtil.getSourceLogName(game, this));
        return now;
    }
}
