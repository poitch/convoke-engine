// UNF 366 COMMON Line Cutter
// UNF 80 COMMON Line Cutter
package convoke.cards;

import convoke.attractions.RollToVisitEffect;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class LineCutter extends CardImpl {

    public LineCutter(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{B}");
        this.subtype.add(SubType.HUMAN);
        this.subtype.add(SubType.ROGUE);
        this.subtype.add(SubType.GUEST);
        this.power = new MageInt(3);
        this.toughness = new MageInt(4);

        // When this creature enters, roll to visit your Attractions.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new RollToVisitEffect()));
    }

    private LineCutter(final LineCutter card) {
        super(card);
    }

    @Override
    public LineCutter copy() {
        return new LineCutter(this);
    }
}
