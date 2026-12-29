// CNS 57 RARE Cogwork Grinder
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

public final class CogworkGrinder extends CardImpl {

    public CogworkGrinder(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT, CardType.CREATURE}, "{6}");
        this.subtype.add(SubType.CONSTRUCT);
        this.power = new MageInt(0);
        this.toughness = new MageInt(0);

        // Draft this card face up. As you draft a card, you may remove it from the draft face down. <i>(Those cards aren't in your card pool.)</i>
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("Draft {this} face up. As you draft a card, you may remove it from the draft face down. <i>(Those cards aren't in your card pool.)</i>")));

        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("{this} enters with X +1/+1 counters on it, where X is the number of cards you removed from the draft with cards named Cogwork Grinder.")));
    }

    private CogworkGrinder(final CogworkGrinder card) {
        super(card);
    }

    @Override
    public CogworkGrinder copy() {
        return new CogworkGrinder(this);
    }
}
