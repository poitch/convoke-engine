// SLD 1582 RARE The Celestial Toymaker
package convoke.cards;

import convoke.rules.PilesWatcher;
import java.util.UUID;
import mage.MageInt;
import mage.MageObject;
import mage.abilities.Ability;
import mage.abilities.common.AttacksTriggeredAbility;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.triggers.BeginningOfEndStepTriggeredAbility;
import mage.cards.Card;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.cards.Cards;
import mage.cards.CardsImpl;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.SetTargetPointer;
import mage.constants.SubType;
import mage.constants.SuperType;
import mage.constants.TargetController;
import mage.constants.Zone;
import mage.filter.FilterCard;
import mage.game.Game;
import mage.players.Player;
import mage.target.TargetCard;

public final class TheCelestialToymaker extends CardImpl {

    public TheCelestialToymaker(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{W}{U}{B}");
        this.supertype.add(SuperType.LEGENDARY);
        this.subtype.add(SubType.ROGUE);
        this.subtype.add(SubType.ARTIFICER);
        this.power = new MageInt(2);
        this.toughness = new MageInt(4);

        // Whenever The Celestial Toymaker attacks, look at the top three cards of your library. Exile any number of them in a face-down pile and the rest in a face-up pile. Defending player chooses one of those piles. Put that pile into your hand.
        this.addAbility(new AttacksTriggeredAbility(new TheCelestialToymakerEffect(), false, null, SetTargetPointer.PLAYER));

        // At the beginning of each end step, each opponent loses 2 life for each spell or ability that caused one or more players to guess or to group cards or permanents into a pile this turn.
        Ability ability = new BeginningOfEndStepTriggeredAbility(TargetController.ANY, new TheCelestialToymakerLoseLifeEffect(), false);
        ability.addWatcher(new PilesWatcher());
        this.addAbility(ability);
    }

    private TheCelestialToymaker(final TheCelestialToymaker card) {
        super(card);
    }

    @Override
    public TheCelestialToymaker copy() {
        return new TheCelestialToymaker(this);
    }
}

class TheCelestialToymakerEffect extends OneShotEffect {

    TheCelestialToymakerEffect() {
        super(Outcome.DrawCard);
        staticText = "look at the top three cards of your library. Exile any number of them in a face-down pile and the rest in a face-up pile. Defending player chooses one of those piles. Put that pile into your hand";
    }

    private TheCelestialToymakerEffect(final TheCelestialToymakerEffect effect) {
        super(effect);
    }

    @Override
    public TheCelestialToymakerEffect copy() {
        return new TheCelestialToymakerEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player controller = game.getPlayer(source.getControllerId());
        Player defender = game.getPlayer(getTargetPointer().getFirst(game, source));
        if (controller == null) {
            return false;
        }
        Cards faceUp = new CardsImpl(controller.getLibrary().getTopCards(game, 3));
        if (faceUp.isEmpty()) {
            return false;
        }
        TargetCard target = new TargetCard(0, faceUp.size(), Zone.LIBRARY, new FilterCard("cards for the face-down pile"));
        target.withNotTarget(true);
        controller.choose(Outcome.Neutral, faceUp, target, source, game);
        Cards faceDown = new CardsImpl(target.getTargets());
        faceUp.removeAll(faceDown);
        controller.moveCardsToExile(faceDown.getCards(game), source, game, false, null, "");
        controller.moveCardsToExile(faceUp.getCards(game), source, game, true, null, "");
        faceDown.retainZone(Zone.EXILED, game);
        faceUp.retainZone(Zone.EXILED, game);
        for (Card card : faceDown.getCards(game)) {
            card.setFaceDown(true, game);
        }
        if (defender == null) {
            return true;
        }
        String names = faceUp.getCards(game).stream().map(MageObject::getLogName).collect(java.util.stream.Collectors.joining(", "));
        boolean down = defender.chooseUse(
                Outcome.Detriment, "Which pile goes into the hand of " + controller.getName() + "?",
                "Face up: " + (names.isEmpty() ? "nothing" : names),
                "The face-down pile (" + faceDown.size() + ")", "The face-up pile (" + faceUp.size() + ")", source, game
        );
        game.informPlayers(defender.getLogName() + " chooses the face-" + (down ? "down" : "up") + " pile");
        // Those of the face-down pile are turned up by moving, and nobody else is told which they were.
        controller.moveCards(down ? faceDown : faceUp, Zone.HAND, source, game);
        return true;
    }
}

class TheCelestialToymakerLoseLifeEffect extends OneShotEffect implements PilesWatcher.LooksBack {

    TheCelestialToymakerLoseLifeEffect() {
        super(Outcome.LoseLife);
        staticText = "each opponent loses 2 life for each spell or ability that caused one or more players to guess or to group cards or permanents into a pile this turn";
    }

    private TheCelestialToymakerLoseLifeEffect(final TheCelestialToymakerLoseLifeEffect effect) {
        super(effect);
    }

    @Override
    public TheCelestialToymakerLoseLifeEffect copy() {
        return new TheCelestialToymakerLoseLifeEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        int amount = 2 * PilesWatcher.count(game);
        if (amount < 1) {
            return false;
        }
        for (UUID opponentId : game.getOpponents(source.getControllerId())) {
            Player opponent = game.getPlayer(opponentId);
            if (opponent != null) {
                opponent.loseLife(amount, game, source, false);
            }
        }
        return true;
    }
}
