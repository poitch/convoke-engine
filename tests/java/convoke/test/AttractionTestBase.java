package convoke.test;

import convoke.attractions.Attractions;
import java.util.ArrayList;
import java.util.List;
import mage.cards.Card;
import mage.cards.repository.CardRepository;
import mage.constants.Zone;
import org.junit.Assert;
import org.mage.test.player.TestPlayer;

abstract class AttractionTestBase extends RichTestBase {

    /** Player A has an Attraction deck of these too, by their numbers in UNF. */
    protected void ready(String... numbers) {
        ready();
        bring(playerA, numbers);
    }

    protected void bring(TestPlayer player, String... numbers) {
        List<Card> cards = new ArrayList<>();
        for (String number : numbers) {
            cards.add(CardRepository.instance.findCard("UNF", number).createCard());
        }
        Attractions.bring(player.getId(), cards);
    }

    /** One on the battlefield that player A visits as the turn's main phase begins. A 6 is lit on every one of them. */
    protected void visit(String attraction) {
        addCard(Zone.BATTLEFIELD, playerA, attraction);
        setDieRollResult(playerA, 6);
    }

    /** What is in a player's junkyard, and nowhere else. */
    protected void assertJunkyard(TestPlayer player, String... names) {
        Attractions all = (Attractions) currentGame.getState().getValue("attractions");
        List<String> there = new ArrayList<>();
        for (java.util.UUID id : all.getJunkyard()) {
            Card card = currentGame.getCard(id);
            if (card.isOwnedBy(player.getId())) {
                Assert.assertEquals(Zone.COMMAND, currentGame.getState().getZone(id));
                there.add(card.getName());
            }
        }
        Assert.assertEquals(java.util.Arrays.asList(names), there);
        Assert.assertTrue("it is no commander", currentGame.getState().getCommand().isEmpty());
    }

    protected void assertAttractionsLeft(TestPlayer player, int count) {
        Assert.assertEquals(count, Attractions.left(player.getId(), currentGame));
    }
}
