// UNF 232a UNCOMMON Trash Bin
// UNF 232b UNCOMMON Trash Bin
// UNF 232c UNCOMMON Trash Bin
// UNF 232d UNCOMMON Trash Bin
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Lights;
import convoke.attractions.VisitAbility;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.common.MillCardsControllerEffect;
import mage.abilities.effects.common.ReturnFromGraveyardAtRandomEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.constants.Zone;
import mage.filter.StaticFilters;

public final class TrashBin extends CardImpl implements Attraction {

    public TrashBin(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Mill two cards, then return a card at random from your graveyard to your hand.
        Ability ability = new VisitAbility(Lights.of(setInfo, Lights.TWO), new MillCardsControllerEffect(2));
        ability.addEffect(new ReturnFromGraveyardAtRandomEffect(StaticFilters.FILTER_CARD, Zone.HAND).concatBy(", then"));
        this.addAbility(ability);
    }

    private TrashBin(final TrashBin card) {
        super(card);
    }

    @Override
    public TrashBin copy() {
        return new TrashBin(this);
    }
}
