// UNF 218a UNCOMMON Information Booth
// UNF 218b UNCOMMON Information Booth
// UNF 218c UNCOMMON Information Booth
// UNF 218d UNCOMMON Information Booth
package convoke.cards;

import convoke.attractions.Attraction;
import convoke.attractions.Lights;
import convoke.attractions.VisitAbility;
import java.util.UUID;
import mage.abilities.effects.common.DrawCardSourceControllerEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class InformationBooth extends CardImpl implements Attraction {

    public InformationBooth(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "");
        this.subtype.add(SubType.ATTRACTION);

        // Visit — Draw a card.
        this.addAbility(new VisitAbility(Lights.of(setInfo, Lights.TWO), new DrawCardSourceControllerEffect(1)));
    }

    private InformationBooth(final InformationBooth card) {
        super(card);
    }

    @Override
    public InformationBooth copy() {
        return new InformationBooth(this);
    }
}
