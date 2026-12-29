// CN2 52 COMMON Garbage Fire
package convoke.cards;

import java.util.UUID;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.common.DamageTargetEffect;
import mage.abilities.effects.common.InfoEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Zone;
import mage.target.common.TargetCreaturePermanent;

public final class GarbageFire extends CardImpl {

    public GarbageFire(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.INSTANT}, "{2}{R}");

        // Reveal this card as you draft it and note how many cards you've drafted this draft round, including this card.
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("Reveal {this} as you draft it and note how many cards you've drafted this draft round, including {this}.")));

        // Garbage Fire deals damage to target creature equal to the highest number you noted for cards named Garbage Fire.
        this.getSpellAbility().addEffect(new DamageTargetEffect(0).setText("{this} deals damage to target creature equal to the highest number you noted for cards named Garbage Fire"));
        this.getSpellAbility().addTarget(new TargetCreaturePermanent());
    }

    private GarbageFire(final GarbageFire card) {
        super(card);
    }

    @Override
    public GarbageFire copy() {
        return new GarbageFire(this);
    }
}
