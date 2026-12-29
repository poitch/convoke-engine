// UNF 223a COMMON Pick-a-Beeble
// UNF 223b COMMON Pick-a-Beeble
// UNF 223c COMMON Pick-a-Beeble
// UNF 223d COMMON Pick-a-Beeble
// UNF 223e COMMON Pick-a-Beeble
// UNF 223f COMMON Pick-a-Beeble
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Attractions;
import convoke.attractions.Lights;
import convoke.attractions.VisitAbility;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.OneShotEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.counters.CounterType;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.game.permanent.token.TreasureToken;
import mage.players.Player;

public final class PickABeeble extends CardImpl implements Attraction {

    public PickABeeble(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Roll a six-sided die. Put a number of luck counters on Pick-a-Beeble equal to the result and create a Treasure token. Then if there are six or more luck counters on Pick-a-Beeble, claim the prize!
        // Prize — Create two Treasure tokens, then sacrifice Pick-a-Beeble and open an Attraction.
        this.addAbility(new VisitAbility(Lights.of(setInfo, Lights.THREE), new PickABeebleEffect()));
    }

    private PickABeeble(final PickABeeble card) {
        super(card);
    }

    @Override
    public PickABeeble copy() {
        return new PickABeeble(this);
    }
}

class PickABeebleEffect extends OneShotEffect {

    PickABeebleEffect() {
        super(Outcome.Benefit);
        staticText = "roll a six-sided die. Put a number of luck counters on {this} equal to the result and create a Treasure token. Then if there are six or more luck counters on {this}, claim the prize!<br>Prize &mdash; Create two Treasure tokens, then sacrifice {this} and open an Attraction";
    }

    private PickABeebleEffect(final PickABeebleEffect effect) {
        super(effect);
    }

    @Override
    public PickABeebleEffect copy() {
        return new PickABeebleEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        if (player == null) {
            return false;
        }
        int result = player.rollDice(outcome, source, game, 6);
        Permanent permanent = source.getSourcePermanentIfItStillExists(game);
        if (permanent != null) {
            permanent.addCounters(CounterType.LUCK.createInstance(result), player.getId(), source, game);
        }
        new TreasureToken().putOntoBattlefield(1, game, source);
        if (permanent == null || permanent.getCounters(game).getCount(CounterType.LUCK) < 6) {
            return true;
        }
        Attractions.claim(source, game);
        new TreasureToken().putOntoBattlefield(2, game, source);
        permanent.sacrifice(source, game);
        Attractions.open(player.getId(), source, game);
        return true;
    }
}
