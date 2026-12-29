// FRA 364 RARE Extrapolate the Impossible
// FRA 55 RARE Extrapolate the Impossible
package convoke.cards;

import java.util.HashSet;
import java.util.Set;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.hint.common.OpenSideboardHint;
import mage.cards.Card;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.cards.Cards;
import mage.cards.CardsImpl;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.Zone;
import mage.filter.FilterCard;
import mage.game.Game;
import mage.players.Player;
import mage.target.TargetCard;
import mage.target.common.TargetOpponent;
import mage.util.CardUtil;

public final class ExtrapolateTheImpossible extends CardImpl {

    public ExtrapolateTheImpossible(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.SORCERY}, "{1}{B}");

        // You may reveal exactly two cards you own with different names from outside the game. An opponent chooses one of them. You put that card into your hand.
        this.getSpellAbility().addEffect(new ExtrapolateTheImpossibleEffect());
        this.getSpellAbility().addHint(OpenSideboardHint.instance);
    }

    private ExtrapolateTheImpossible(final ExtrapolateTheImpossible card) {
        super(card);
    }

    @Override
    public ExtrapolateTheImpossible copy() {
        return new ExtrapolateTheImpossible(this);
    }
}

class ExtrapolateTheImpossibleEffect extends OneShotEffect {

    ExtrapolateTheImpossibleEffect() {
        super(Outcome.Benefit);
        staticText = "you may reveal exactly two cards you own with different names from outside the game. An opponent chooses one of them. You put that card into your hand";
    }

    private ExtrapolateTheImpossibleEffect(final ExtrapolateTheImpossibleEffect effect) {
        super(effect);
    }

    @Override
    public ExtrapolateTheImpossibleEffect copy() {
        return new ExtrapolateTheImpossibleEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player controller = game.getPlayer(source.getControllerId());
        if (controller == null) {
            return false;
        }
        Set<String> names = new HashSet<>();
        for (Card card : controller.getSideboard().getCards(game)) {
            names.add(card.getName());
        }
        if (names.size() < 2 || !controller.chooseUse(outcome, "Reveal two cards you own with different names from outside the game?", source, game)) {
            return true;
        }
        Cards cards = new CardsImpl();
        Cards sideboard = new CardsImpl(controller.getSideboard().getCards(game));
        while (cards.size() < 2) {
            TargetCard target = new TargetCard(1, Zone.ALL, new FilterCard("card to reveal" + (cards.isEmpty() ? "" : ", with another name")));
            target.withNotTarget(true);
            if (!controller.choose(outcome, sideboard, target, source, game)) {
                return true;
            }
            Card card = game.getCard(target.getFirstTarget());
            if (card == null) {
                return true;
            }
            cards.add(card);
            sideboard.removeIf(cardId -> CardUtil.haveSameNames(card, game.getCard(cardId)));
        }
        controller.revealCards(source, cards, game);
        TargetOpponent chooser = new TargetOpponent(true);
        controller.choose(outcome, chooser, source, game);
        Player opponent = game.getPlayer(chooser.getFirstTarget());
        if (opponent == null) {
            return true;
        }
        TargetCard chosen = new TargetCard(1, Zone.ALL, new FilterCard("card to put into " + controller.getName() + "'s hand"));
        chosen.withNotTarget(true);
        opponent.choose(Outcome.Detriment, cards, chosen, source, game);
        Card card = game.getCard(chosen.getFirstTarget());
        return card != null && controller.moveCards(card, Zone.HAND, source, game);
    }
}
