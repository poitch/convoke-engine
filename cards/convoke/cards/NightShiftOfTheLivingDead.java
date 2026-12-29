// UNF 367 UNCOMMON Night Shift of the Living Dead
// UNF 81 UNCOMMON Night Shift of the Living Dead
package convoke.cards;

import convoke.attractions.RollTriggeredAbility;
import convoke.dice.AfterRollAbility;
import convoke.rules.ZombieEmployeeToken;
import java.util.UUID;
import mage.abilities.costs.common.PayLifeCost;
import mage.abilities.effects.common.CreateTokenEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;

public final class NightShiftOfTheLivingDead extends CardImpl {

    public NightShiftOfTheLivingDead(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ENCHANTMENT}, "{3}{B}");

        // After you roll a die, you may pay 1 life. If you do, increase or decrease the result by 1. Do this only once each turn.
        this.addAbility(new AfterRollAbility(new PayLifeCost(1), true));

        // Whenever you roll a 6, create a 2/2 black Zombie Employee creature token.
        this.addAbility(new RollTriggeredAbility(6, new CreateTokenEffect(new ZombieEmployeeToken())));
    }

    private NightShiftOfTheLivingDead(final NightShiftOfTheLivingDead card) {
        super(card);
    }

    @Override
    public NightShiftOfTheLivingDead copy() {
        return new NightShiftOfTheLivingDead(this);
    }
}
