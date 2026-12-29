// CN2 62 RARE Caller of the Untamed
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

public final class CallerOfTheUntamed extends CardImpl {

    public CallerOfTheUntamed(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{G}");
        this.subtype.add(SubType.ELF);
        this.subtype.add(SubType.SHAMAN);
        this.power = new MageInt(2);
        this.toughness = new MageInt(4);

        // Before you shuffle your deck to start the game, you may reveal this card from your deck and exile a creature card you drafted that isn't in your deck.
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("Before you shuffle your deck to start the game, you may reveal {this} from your deck and exile a creature card you drafted that isn't in your deck.")));

        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("{X}, {T}: Create a token that's a copy of a card you exiled with cards named Caller of the Untamed. X is the mana value of that card.")));
    }

    private CallerOfTheUntamed(final CallerOfTheUntamed card) {
        super(card);
    }

    @Override
    public CallerOfTheUntamed copy() {
        return new CallerOfTheUntamed(this);
    }
}
