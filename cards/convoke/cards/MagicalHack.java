// LEA 63 RARE Magical Hack
// LEB 64 RARE Magical Hack
// 2ED 64 RARE Magical Hack
// 3ED 65 RARE Magical Hack
// SUM 65 RARE Magical Hack
// 4ED 83 RARE Magical Hack
// 5ED 101 RARE Magical Hack
// 30A 360 RARE Magical Hack
// 30A 63 RARE Magical Hack
// SLD 2141 RARE Magical Hack
package convoke.cards;

import convoke.rules.ChangeWordsTargetEffect;
import java.util.UUID;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.target.common.TargetSpellOrPermanent;

public final class MagicalHack extends CardImpl {

    public MagicalHack(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.INSTANT}, "{U}");

        // Change the text of target spell or permanent by replacing all instances of one basic land type with another.
        this.getSpellAbility().addEffect(new ChangeWordsTargetEffect(ChangeWordsTargetEffect.Kind.LANDS, Duration.Custom, "spell or permanent"));
        this.getSpellAbility().addTarget(new TargetSpellOrPermanent());
    }

    private MagicalHack(final MagicalHack card) {
        super(card);
    }

    @Override
    public MagicalHack copy() {
        return new MagicalHack(this);
    }
}
