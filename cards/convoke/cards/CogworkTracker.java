// CNS 60 UNCOMMON Cogwork Tracker
package convoke.cards;

import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.AttacksEachCombatStaticAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.constants.Zone;

public final class CogworkTracker extends CardImpl {

    public CogworkTracker(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT, CardType.CREATURE}, "{4}");
        this.subtype.add(SubType.DOG);
        this.subtype.add(SubType.CONSTRUCT);
        this.power = new MageInt(4);
        this.toughness = new MageInt(4);

        // Reveal this card as you draft it and note the player who passed it to you.
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("Reveal {this} as you draft it and note the player who passed it to you.")));

        // This creature attacks each combat if able.
        this.addAbility(new AttacksEachCombatStaticAbility());

        // This creature attacks a player you noted for cards named Cogwork Tracker each combat if able.
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("{this} attacks a player you noted for cards named Cogwork Tracker each combat if able.")));
    }

    private CogworkTracker(final CogworkTracker card) {
        super(card);
    }

    @Override
    public CogworkTracker copy() {
        return new CogworkTracker(this);
    }
}
