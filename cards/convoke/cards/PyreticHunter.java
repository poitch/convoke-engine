// CN2 56 UNCOMMON Pyretic Hunter
package convoke.cards;

import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.abilities.keyword.MenaceAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.constants.Zone;

public final class PyreticHunter extends CardImpl {

    public PyreticHunter(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{4}{R}");
        this.subtype.add(SubType.ELEMENTAL);
        this.subtype.add(SubType.CAT);
        this.power = new MageInt(0);
        this.toughness = new MageInt(0);

        // Reveal this card as you draft it and note how many cards you've drafted this draft round, including this card.
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("Reveal {this} as you draft it and note how many cards you've drafted this draft round, including {this}.")));

        // Menace
        this.addAbility(new MenaceAbility());

        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("{this} enters with X +1/+1 counters on it, where X is the highest number you noted for cards named Pyretic Hunter.")));
    }

    private PyreticHunter(final PyreticHunter card) {
        super(card);
    }

    @Override
    public PyreticHunter copy() {
        return new PyreticHunter(this);
    }
}
