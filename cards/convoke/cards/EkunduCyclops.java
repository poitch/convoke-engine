// MIR 171 COMMON Ekundu Cyclops
package convoke.cards;

import convoke.rules.FollowsAttackersAbility;
import java.util.UUID;
import mage.MageInt;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class EkunduCyclops extends CardImpl {

    public EkunduCyclops(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{R}");
        this.subtype.add(SubType.CYCLOPS);
        this.power = new MageInt(3);
        this.toughness = new MageInt(4);

        // If a creature you control attacks, this creature also attacks if able.
        this.addAbility(new FollowsAttackersAbility());
    }

    private EkunduCyclops(final EkunduCyclops card) {
        super(card);
    }

    @Override
    public EkunduCyclops copy() {
        return new EkunduCyclops(this);
    }
}
