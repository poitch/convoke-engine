// P02 93 RARE Cunning Giant
package convoke.cards;

import convoke.rules.AimedDamageAbility;
import java.util.UUID;
import mage.MageInt;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class CunningGiant extends CardImpl {

    public CunningGiant(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{5}{R}");
        this.subtype.add(SubType.GIANT);
        this.power = new MageInt(4);
        this.toughness = new MageInt(4);

        // If this creature is unblocked, you may have it assign its combat damage to a creature defending player controls.
        this.addAbility(new AimedDamageAbility());
    }

    private CunningGiant(final CunningGiant card) {
        super(card);
    }

    @Override
    public CunningGiant copy() {
        return new CunningGiant(this);
    }
}
