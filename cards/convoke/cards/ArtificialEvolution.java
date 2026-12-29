// ONS 67 RARE Artificial Evolution
package convoke.cards;

import convoke.rules.ChangeWordsTargetEffect;
import java.util.UUID;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.target.common.TargetSpellOrPermanent;

public final class ArtificialEvolution extends CardImpl {

    public ArtificialEvolution(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.INSTANT}, "{U}");

        // Change the text of target spell or permanent by replacing all instances of one creature type with another. The new creature type can't be Wall.
        this.getSpellAbility().addEffect(new ChangeWordsTargetEffect(ChangeWordsTargetEffect.Kind.CREATURES, Duration.Custom, "spell or permanent"));
        this.getSpellAbility().addTarget(new TargetSpellOrPermanent());
    }

    private ArtificialEvolution(final ArtificialEvolution card) {
        super(card);
    }

    @Override
    public ArtificialEvolution copy() {
        return new ArtificialEvolution(this);
    }
}
