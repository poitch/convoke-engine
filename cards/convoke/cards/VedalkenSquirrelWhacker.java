// UNF 349 RARE Vedalken Squirrel-Whacker
// UNF 63 RARE Vedalken Squirrel-Whacker
package convoke.cards;

import convoke.dice.ExchangeRollAbility;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.AsEntersBattlefieldAbility;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.continuous.SetBasePowerToughnessSourceEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;

public final class VedalkenSquirrelWhacker extends CardImpl {

    public VedalkenSquirrelWhacker(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{U}");
        this.subtype.add(SubType.VEDALKEN);
        this.subtype.add(SubType.GUEST);
        this.power = new MageInt(0);
        this.toughness = new MageInt(0);

        // As this creature enters, roll a six-sided die twice. Its base power becomes the first result and its base toughness becomes the second result.
        this.addAbility(new AsEntersBattlefieldAbility(new VedalkenSquirrelWhackerEffect()));

        // If you would roll one or more six-sided dice, instead roll them and you may exchange one result with this creature's base power or base toughness.
        this.addAbility(new ExchangeRollAbility());
    }

    private VedalkenSquirrelWhacker(final VedalkenSquirrelWhacker card) {
        super(card);
    }

    @Override
    public VedalkenSquirrelWhacker copy() {
        return new VedalkenSquirrelWhacker(this);
    }
}

class VedalkenSquirrelWhackerEffect extends OneShotEffect {

    VedalkenSquirrelWhackerEffect() {
        super(Outcome.Benefit);
        staticText = "roll a six-sided die twice. Its base power becomes the first result and its base toughness becomes the second result";
    }

    private VedalkenSquirrelWhackerEffect(final VedalkenSquirrelWhackerEffect effect) {
        super(effect);
    }

    @Override
    public VedalkenSquirrelWhackerEffect copy() {
        return new VedalkenSquirrelWhackerEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        if (player == null) {
            return false;
        }
        int power = player.rollDice(outcome, source, game, 6);
        int toughness = player.rollDice(outcome, source, game, 6);
        Permanent permanent = game.getPermanentEntering(source.getSourceId());
        if (permanent != null) {
            // It keeps that size when it loses its abilities.
            game.addEffect(new SetBasePowerToughnessSourceEffect(power, toughness, Duration.EndOfGame), ExchangeRollAbility.source(permanent, source, game));
        }
        return true;
    }
}
