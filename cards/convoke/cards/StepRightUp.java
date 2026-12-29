// UNF 380 COMMON Step Right Up
// UNF 94 COMMON Step Right Up
package convoke.cards;

import convoke.attractions.OpenAttractionEffect;
import java.util.UUID;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;

public final class StepRightUp extends CardImpl {

    public StepRightUp(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.SORCERY}, "{3}{B}");

        // Open two Attractions.
        this.getSpellAbility().addEffect(new OpenAttractionEffect(2));
    }

    private StepRightUp(final StepRightUp card) {
        super(card);
    }

    @Override
    public StepRightUp copy() {
        return new StepRightUp(this);
    }
}
