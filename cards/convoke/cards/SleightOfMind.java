// LEA 78 RARE Sleight of Mind
// LEB 79 RARE Sleight of Mind
// 2ED 79 RARE Sleight of Mind
// 3ED 81 RARE Sleight of Mind
// SUM 81 RARE Sleight of Mind
// 4ED 102 RARE Sleight of Mind
// ICE 99 UNCOMMON Sleight of Mind
// 5ED 124 RARE Sleight of Mind
// 30A 375 RARE Sleight of Mind
// 30A 78 RARE Sleight of Mind
package convoke.cards;

import convoke.rules.ChangeWordsTargetEffect;
import java.util.UUID;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.target.common.TargetSpellOrPermanent;

public final class SleightOfMind extends CardImpl {

    public SleightOfMind(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.INSTANT}, "{U}");

        // Change the text of target spell or permanent by replacing all instances of one color word with another.
        this.getSpellAbility().addEffect(new ChangeWordsTargetEffect(ChangeWordsTargetEffect.Kind.COLORS, Duration.Custom, "spell or permanent"));
        this.getSpellAbility().addTarget(new TargetSpellOrPermanent());
    }

    private SleightOfMind(final SleightOfMind card) {
        super(card);
    }

    @Override
    public SleightOfMind copy() {
        return new SleightOfMind(this);
    }
}
