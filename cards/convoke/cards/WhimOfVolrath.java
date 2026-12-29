// TMP 102 RARE Whim of Volrath
package convoke.cards;

import convoke.rules.ChangeWordsTargetEffect;
import java.util.UUID;
import mage.abilities.keyword.BuybackAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.target.TargetPermanent;

public final class WhimOfVolrath extends CardImpl {

    public WhimOfVolrath(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.INSTANT}, "{U}");

        // Buyback {2}
        this.addAbility(new BuybackAbility("{2}"));

        // Change the text of target permanent by replacing all instances of one color word with another or one basic land type with another until end of turn.
        this.getSpellAbility().addEffect(new ChangeWordsTargetEffect(ChangeWordsTargetEffect.Kind.COLORS_OR_LANDS, Duration.EndOfTurn, "permanent"));
        this.getSpellAbility().addTarget(new TargetPermanent());
    }

    private WhimOfVolrath(final WhimOfVolrath card) {
        super(card);
    }

    @Override
    public WhimOfVolrath copy() {
        return new WhimOfVolrath(this);
    }
}
