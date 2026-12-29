// CN2 59 RARE Volatile Chimera
package convoke.cards;

import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.effects.common.InfoEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.constants.Zone;

public final class VolatileChimera extends CardImpl {

    public VolatileChimera(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{R}");
        this.subtype.add(SubType.ELEMENTAL);
        this.subtype.add(SubType.CHIMERA);
        this.power = new MageInt(3);
        this.toughness = new MageInt(2);

        // Before you shuffle your deck to start the game, you may reveal this card from your deck and exile three or more creature cards you drafted that aren't in your deck.
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("Before you shuffle your deck to start the game, you may reveal {this} from your deck and exile three or more creature cards you drafted that aren't in your deck.")));

        // {1}{R}: Choose a card at random you exiled with cards named Volatile Chimera. This creature becomes a copy of that card, except it has this ability.
        this.addAbility(new SimpleActivatedAbility(new InfoEffect("Choose a card at random you exiled with cards named Volatile Chimera. {this} becomes a copy of that card, except it has this ability"), new ManaCostsImpl<>("{1}{R}")));
    }

    private VolatileChimera(final VolatileChimera card) {
        super(card);
    }

    @Override
    public VolatileChimera copy() {
        return new VolatileChimera(this);
    }
}
