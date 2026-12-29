// CNS 65 RARE Paliano, the High City
package convoke.cards;

import java.util.UUID;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SuperType;
import mage.constants.Zone;

public final class PalianoTheHighCity extends CardImpl {

    public PalianoTheHighCity(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.LAND}, "");
        this.supertype.add(SuperType.LEGENDARY);

        // Reveal this card as you draft it. The player to your right chooses a color, you choose another color, then the player to your left chooses a third color.
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("Reveal {this} as you draft it. The player to your right chooses a color, you choose another color, then the player to your left chooses a third color.")));

        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("{T}: Add one mana of any color chosen as you drafted cards named Paliano, the High City.")));
    }

    private PalianoTheHighCity(final PalianoTheHighCity card) {
        super(card);
    }

    @Override
    public PalianoTheHighCity copy() {
        return new PalianoTheHighCity(this);
    }
}
