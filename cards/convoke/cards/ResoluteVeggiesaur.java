// UNF 153 UNCOMMON Resolute Veggiesaur
// UNF 439 UNCOMMON Resolute Veggiesaur
package convoke.cards;

import convoke.dice.RollsWatcher;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.TriggeredAbilityImpl;
import mage.abilities.effects.common.counter.AddCountersSourceEffect;
import mage.abilities.keyword.TrampleAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.constants.Zone;
import mage.counters.CounterType;
import mage.game.Game;
import mage.game.events.GameEvent;

public final class ResoluteVeggiesaur extends CardImpl {

    public ResoluteVeggiesaur(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{G}");
        this.subtype.add(SubType.DINOSAUR);
        this.subtype.add(SubType.EMPLOYEE);
        this.power = new MageInt(3);
        this.toughness = new MageInt(3);

        // Trample
        this.addAbility(TrampleAbility.getInstance());

        // Whenever you roll your third die each turn, put a +1/+1 counter on this creature.
        this.addAbility(new ResoluteVeggiesaurAbility(), new RollsWatcher());
    }

    private ResoluteVeggiesaur(final ResoluteVeggiesaur card) {
        super(card);
    }

    @Override
    public ResoluteVeggiesaur copy() {
        return new ResoluteVeggiesaur(this);
    }
}

class ResoluteVeggiesaurAbility extends TriggeredAbilityImpl {

    ResoluteVeggiesaurAbility() {
        super(Zone.BATTLEFIELD, new AddCountersSourceEffect(CounterType.P1P1.createInstance()));
        setTriggerPhrase("Whenever you roll your third die each turn, ");
    }

    private ResoluteVeggiesaurAbility(final ResoluteVeggiesaurAbility ability) {
        super(ability);
    }

    @Override
    public ResoluteVeggiesaurAbility copy() {
        return new ResoluteVeggiesaurAbility(this);
    }

    @Override
    public boolean checkEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.DIE_ROLLED;
    }

    @Override
    public boolean checkTrigger(GameEvent event, Game game) {
        RollsWatcher watcher = game.getState().getWatcher(RollsWatcher.class);
        return isControlledBy(event.getTargetId()) && watcher != null && watcher.dice(getControllerId()) == 3;
    }
}
