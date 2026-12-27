package convoke.rules;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import mage.cards.Card;
import mage.cards.Cards;
import mage.cards.CardsImpl;
import mage.constants.Zone;
import mage.game.Game;

/**
 * Cards that a player reveals from their hand are told by name. In the order they are held they would tell which was
 * drawn last. Those from a library are revealed in their order there.
 */
public final class Shown {

    private Shown() {
    }

    public static Cards byName(Cards cards, Game game) {
        List<Card> all = new ArrayList<>(cards.getCards(game));
        if (all.stream().anyMatch(card -> game.getState().getZone(card.getId()) != Zone.HAND)) {
            return cards;
        }
        all.sort(Comparator.comparing(Card::getName).thenComparing(Card::getExpansionSetCode).thenComparing(Card::getCardNumber));
        Cards sorted = new CardsImpl();
        all.forEach(sorted::add);
        return sorted;
    }
}
