// UNF 229a RARE Storybook Ride
// UNF 229b RARE Storybook Ride
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Attractions;
import convoke.attractions.Lights;
import convoke.attractions.VisitAbility;
import java.util.Set;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.common.delayed.AtTheBeginOfNextEndStepDelayedTriggeredAbility;
import mage.abilities.effects.Effect;
import mage.abilities.effects.OneShotEffect;
import mage.cards.Card;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.cards.Cards;
import mage.cards.CardsImpl;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.Zone;
import mage.game.Game;
import mage.players.Player;
import mage.target.targetpointer.FixedTargets;
import mage.util.CardUtil;

public final class StorybookRide extends CardImpl implements Attraction {

    public StorybookRide(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Exile the top X cards of your library, where X is the number of Attractions you've visited this turn (including this one). You may play those cards this turn. At the beginning of the next end step, if any of those cards remain exiled, put them on the bottom of your library in any order.
        this.addAbility(new VisitAbility(Lights.of(setInfo, "256", "346"), new StorybookRideEffect()));
    }

    private StorybookRide(final StorybookRide card) {
        super(card);
    }

    @Override
    public StorybookRide copy() {
        return new StorybookRide(this);
    }
}

class StorybookRideEffect extends OneShotEffect {

    StorybookRideEffect() {
        super(Outcome.PlayForFree);
        staticText = "exile the top X cards of your library, where X is the number of Attractions you've visited this turn (including this one). You may play those cards this turn. At the beginning of the next end step, if any of those cards remain exiled, put them on the bottom of your library in any order";
    }

    private StorybookRideEffect(final StorybookRideEffect effect) {
        super(effect);
    }

    @Override
    public StorybookRideEffect copy() {
        return new StorybookRideEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        if (player == null) {
            return false;
        }
        Set<Card> cards = player.getLibrary().getTopCards(game, Attractions.visited(player.getId(), game));
        if (cards.isEmpty()) {
            return false;
        }
        player.moveCardsToExile(cards, source, game, true, CardUtil.getExileZoneId(game, source), CardUtil.getSourceName(game, source));
        cards.removeIf(card -> game.getState().getZone(card.getId()) != Zone.EXILED);
        if (cards.isEmpty()) {
            return true;
        }
        for (Card card : cards) {
            CardUtil.makeCardPlayable(game, source, card, false, Duration.EndOfTurn, false);
        }
        Effect back = new StorybookRideReturnEffect().setTargetPointer(new FixedTargets(cards, game));
        game.addDelayedTriggeredAbility(new AtTheBeginOfNextEndStepDelayedTriggeredAbility(back), source);
        return true;
    }
}

class StorybookRideReturnEffect extends OneShotEffect {

    StorybookRideReturnEffect() {
        super(Outcome.Benefit);
        staticText = "if any of those cards remain exiled, put them on the bottom of your library in any order";
    }

    private StorybookRideReturnEffect(final StorybookRideReturnEffect effect) {
        super(effect);
    }

    @Override
    public StorybookRideReturnEffect copy() {
        return new StorybookRideReturnEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        Cards cards = new CardsImpl(getTargetPointer().getTargets(game, source));
        cards.retainZone(Zone.EXILED, game);
        return player != null && !cards.isEmpty() && player.putCardsOnBottomOfLibrary(cards, game, source, true);
    }
}
