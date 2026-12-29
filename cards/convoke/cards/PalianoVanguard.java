// CN2 20 RARE Paliano Vanguard
package convoke.cards;

import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.constants.Zone;

public final class PalianoVanguard extends CardImpl {

    public PalianoVanguard(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{1}{W}");
        this.subtype.add(SubType.HUMAN);
        this.subtype.add(SubType.SOLDIER);
        this.power = new MageInt(2);
        this.toughness = new MageInt(2);

        // Draft this card face up. As you draft a creature card, you may reveal it, note its creature types, then turn this card face down.
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("Draft {this} face up. As you draft a creature card, you may reveal it, note its creature types, then turn {this} face down.")));

        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("Other creatures you control of a type you noted for cards named Paliano Vanguard get +1/+1.")));
    }

    private PalianoVanguard(final PalianoVanguard card) {
        super(card);
    }

    @Override
    public PalianoVanguard copy() {
        return new PalianoVanguard(this);
    }
}
