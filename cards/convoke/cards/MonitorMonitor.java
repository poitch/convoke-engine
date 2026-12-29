// UNF 338 UNCOMMON Monitor Monitor
// UNF 52 UNCOMMON Monitor Monitor
package convoke.cards;

import convoke.attractions.OpenAttractionEffect;
import convoke.attractions.RerollAbility;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class MonitorMonitor extends CardImpl {

    public MonitorMonitor(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{U}{U}");
        this.subtype.add(SubType.HUMAN);
        this.subtype.add(SubType.EMPLOYEE);
        this.power = new MageInt(2);
        this.toughness = new MageInt(5);

        // When this creature enters, open an Attraction.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new OpenAttractionEffect()));

        // Once each turn, you may pay {1} to reroll one or more dice you rolled.
        this.addAbility(new RerollAbility());
    }

    private MonitorMonitor(final MonitorMonitor card) {
        super(card);
    }

    @Override
    public MonitorMonitor copy() {
        return new MonitorMonitor(this);
    }
}
