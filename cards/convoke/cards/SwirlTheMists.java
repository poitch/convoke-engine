// CHK 94 RARE Swirl the Mists
package convoke.cards;

import convoke.rules.SwirledWordsEffect;
import java.util.UUID;
import mage.abilities.common.AsEntersBattlefieldAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.common.ChooseColorEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;

public final class SwirlTheMists extends CardImpl {

    public SwirlTheMists(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ENCHANTMENT}, "{2}{U}{U}");

        // As this enchantment enters, choose a color word.
        this.addAbility(new AsEntersBattlefieldAbility(new ChooseColorEffect(Outcome.Neutral).setText("choose a color word")));

        // All instances of color words in the text of spells and permanents are changed to the chosen color word.
        this.addAbility(new SimpleStaticAbility(new SwirledWordsEffect()));
    }

    private SwirlTheMists(final SwirlTheMists card) {
        super(card);
    }

    @Override
    public SwirlTheMists copy() {
        return new SwirlTheMists(this);
    }
}
