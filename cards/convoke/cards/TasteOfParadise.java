// ALL 100a COMMON Taste of Paradise
// ALL 100b COMMON Taste of Paradise
package convoke.cards;

import convoke.rules.MayPayAbility;
import convoke.rules.MayPayCount;
import java.util.UUID;
import mage.abilities.dynamicvalue.IntPlusDynamicValue;
import mage.abilities.dynamicvalue.MultipliedValue;
import mage.abilities.effects.common.GainLifeEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;

public final class TasteOfParadise extends CardImpl {

    public TasteOfParadise(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.SORCERY}, "{3}{G}");

        // As an additional cost to cast this spell, you may pay {1}{G} any number of times.
        this.addAbility(new MayPayAbility("As an additional cost to cast this spell, you may pay {1}{G} any number of times.", true, "{1}{G}"));

        // You gain 3 life plus an additional 3 life for each additional {1}{G} you paid.
        this.getSpellAbility().addEffect(new GainLifeEffect(new IntPlusDynamicValue(3, new MultipliedValue(new MayPayCount("{1}{G}"), 3)))
                .setText("You gain 3 life plus an additional 3 life for each additional {1}{G} you paid"));
    }

    private TasteOfParadise(final TasteOfParadise card) {
        super(card);
    }

    @Override
    public TasteOfParadise copy() {
        return new TasteOfParadise(this);
    }
}
