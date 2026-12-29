// CN2 17 UNCOMMON Noble Banneret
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

public final class NobleBanneret extends CardImpl {

    public NobleBanneret(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{W}{W}");
        this.subtype.add(SubType.HUMAN);
        this.subtype.add(SubType.KNIGHT);
        this.power = new MageInt(3);
        this.toughness = new MageInt(3);

        // Draft this card face up. As you draft a creature card, you may reveal it, note its name, then turn this card face down.
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("Draft {this} face up. As you draft a creature card, you may reveal it, note its name, then turn {this} face down.")));

        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("As long as you control one or more creatures with a name you noted for cards named Noble Banneret, {this} and those creatures get +1/+1 and have lifelink.")));
    }

    private NobleBanneret(final NobleBanneret card) {
        super(card);
    }

    @Override
    public NobleBanneret copy() {
        return new NobleBanneret(this);
    }
}
