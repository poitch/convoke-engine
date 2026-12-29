package convoke.dice;

import convoke.rules.Computers;
import convoke.rules.Entering;
import java.util.List;
import mage.abilities.Ability;
import mage.abilities.StaticAbility;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.mana.GenericManaCost;
import mage.abilities.dynamicvalue.common.StaticValue;
import mage.abilities.effects.common.InfoEffect;
import mage.abilities.effects.common.continuous.SetBasePowerToughnessSourceEffect;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.util.CardUtil;

/** If you would roll some six-sided dice, you may exchange a result with this creature's base power or toughness. */
public class ExchangeRollAbility extends StaticAbility {

    public ExchangeRollAbility() {
        super(Zone.BATTLEFIELD, new InfoEffect("If you would roll one or more six-sided dice, instead roll them and you may "
                + "exchange one result with this creature's base power or base toughness."));
    }

    private ExchangeRollAbility(final ExchangeRollAbility ability) {
        super(ability);
    }

    @Override
    public ExchangeRollAbility copy() {
        return new ExchangeRollAbility(this);
    }

    static void use(Player player, List<Integer> results, Permanent permanent, Ability ability, Game game) {
        int power = permanent.getPower().getModifiedBaseValue();
        int toughness = permanent.getToughness().getModifiedBaseValue();
        if (Computers.decides(player) || !player.chooseUse(Outcome.Benefit, "You rolled " + Rolls.texts(results) + ". Exchange a result with the base power ("
                + power + ") or toughness (" + toughness + ") of " + permanent.getLogName() + "?", ability, game)) {
            return;
        }
        int die = Rolls.choose(player, results, "Choose a result to exchange", game);
        int result = results.get(die);
        boolean withPower = player.chooseUse(Outcome.Benefit, "Exchange " + result + " with base power or base toughness?", null,
                "Power (" + power + ")", "Toughness (" + toughness + ")", ability, game);
        results.set(die, withPower ? power : toughness);
        game.addEffect(new SetBasePowerToughnessSourceEffect(withPower ? StaticValue.get(result) : null,
                withPower ? null : StaticValue.get(result), Duration.EndOfGame, ""), source(permanent, ability, game));
        game.informPlayers(player.getLogName() + " exchanges " + result + " with " + results.get(die) + ", the base "
                + (withPower ? "power" : "toughness") + " of " + permanent.getLogName() + CardUtil.getSourceLogName(game, ability));
    }

    /** An ability that is over and done with: what comes of it does not end when its permanent loses its abilities. */
    public static Ability source(Permanent permanent, Ability ability, Game game) {
        Ability source = new SimpleActivatedAbility(Zone.ALL, new InfoEffect(""), new GenericManaCost(0));
        source.setSourceId(permanent.getId());
        source.setControllerId(ability.getControllerId());
        source.setSourceObjectZoneChangeCounter(permanent.getZoneChangeCounter(game) + Entering.moves(permanent, game));
        return source;
    }
}
