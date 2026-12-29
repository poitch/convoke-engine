// UNF 382 COMMON Xenosquirrels
// UNF 96 COMMON Xenosquirrels
package convoke.cards;

import convoke.dice.AfterRollAbility;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.EntersBattlefieldWithCountersAbility;
import mage.abilities.costs.common.RemoveCountersSourceCost;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.counters.CounterType;

public final class Xenosquirrels extends CardImpl {

    public Xenosquirrels(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{1}{B}");
        this.subtype.add(SubType.ALIEN);
        this.subtype.add(SubType.SQUIRREL);
        this.power = new MageInt(0);
        this.toughness = new MageInt(0);

        // This creature enters with two +1/+1 counters on it.
        this.addAbility(new EntersBattlefieldWithCountersAbility(CounterType.P1P1.createInstance(2)));

        // After you roll a die, you may remove a +1/+1 counter from this creature. If you do, increase or decrease the result by 1.
        this.addAbility(new AfterRollAbility(new RemoveCountersSourceCost(CounterType.P1P1.createInstance()), false));
    }

    private Xenosquirrels(final Xenosquirrels card) {
        super(card);
    }

    @Override
    public Xenosquirrels copy() {
        return new Xenosquirrels(this);
    }
}
