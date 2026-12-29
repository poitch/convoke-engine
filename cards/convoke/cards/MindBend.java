// MIR 77 UNCOMMON Mind Bend
// 8ED 92 RARE Mind Bend
// 8ED 92★ RARE Mind Bend
// 9ED 87 RARE Mind Bend
// 9ED 87★ RARE Mind Bend
// 10E 93 RARE Mind Bend
// 10E 93★ RARE Mind Bend
package convoke.cards;

import convoke.rules.ChangeWordsTargetEffect;
import java.util.UUID;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.target.TargetPermanent;

public final class MindBend extends CardImpl {

    public MindBend(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.INSTANT}, "{U}");

        // Change the text of target permanent by replacing all instances of one color word with another or one basic land type with another.
        this.getSpellAbility().addEffect(new ChangeWordsTargetEffect(ChangeWordsTargetEffect.Kind.COLORS_OR_LANDS, Duration.Custom, "permanent"));
        this.getSpellAbility().addTarget(new TargetPermanent());
    }

    private MindBend(final MindBend card) {
        super(card);
    }

    @Override
    public MindBend copy() {
        return new MindBend(this);
    }
}
