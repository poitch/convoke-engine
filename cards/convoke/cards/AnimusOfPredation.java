// CN2 60 UNCOMMON Animus of Predation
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

public final class AnimusOfPredation extends CardImpl {

    public AnimusOfPredation(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{4}{G}");
        this.subtype.add(SubType.AVATAR);
        this.power = new MageInt(4);
        this.toughness = new MageInt(4);

        // Draft this card face up. As you draft a card, you may remove it from the draft face up. <i>(It isn't in your card pool.)</i>
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("Draft {this} face up. As you draft a card, you may remove it from the draft face up. <i>(It isn't in your card pool.)</i>")));

        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("If you removed a creature card with flying from the draft with cards named Animus of Predation, {this} has flying. The same is true for first strike, double strike, deathtouch, haste, hexproof, indestructible, lifelink, menace, reach, and vigilance.")));
    }

    private AnimusOfPredation(final AnimusOfPredation card) {
        super(card);
    }

    @Override
    public AnimusOfPredation copy() {
        return new AnimusOfPredation(this);
    }
}
