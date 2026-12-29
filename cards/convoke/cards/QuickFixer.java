// UNF 371 UNCOMMON Quick Fixer
// UNF 85 UNCOMMON Quick Fixer
package convoke.cards;

import convoke.attractions.OpenAttractionEffect;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.DealsCombatDamageToAPlayerTriggeredAbility;
import mage.abilities.keyword.MenaceAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class QuickFixer extends CardImpl {

    public QuickFixer(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{B}");
        this.subtype.add(SubType.AZRA);
        this.subtype.add(SubType.EMPLOYEE);
        this.power = new MageInt(2);
        this.toughness = new MageInt(3);

        // Menace
        this.addAbility(new MenaceAbility());

        // Whenever this creature deals combat damage to a player, open an Attraction.
        this.addAbility(new DealsCombatDamageToAPlayerTriggeredAbility(new OpenAttractionEffect(), false));
    }

    private QuickFixer(final QuickFixer card) {
        super(card);
    }

    @Override
    public QuickFixer copy() {
        return new QuickFixer(this);
    }
}
