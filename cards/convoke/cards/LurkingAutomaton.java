// CNS 63 COMMON Lurking Automaton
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

public final class LurkingAutomaton extends CardImpl {

    public LurkingAutomaton(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT, CardType.CREATURE}, "{5}");
        this.subtype.add(SubType.CONSTRUCT);
        this.power = new MageInt(0);
        this.toughness = new MageInt(0);

        // Reveal this card as you draft it and note how many cards you've drafted this draft round, including this card.
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("Reveal {this} as you draft it and note how many cards you've drafted this draft round, including {this}.")));

        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("{this} enters with X +1/+1 counters on it, where X is the highest number you noted for cards named Lurking Automaton.")));
    }

    private LurkingAutomaton(final LurkingAutomaton card) {
        super(card);
    }

    @Override
    public LurkingAutomaton copy() {
        return new LurkingAutomaton(this);
    }
}
