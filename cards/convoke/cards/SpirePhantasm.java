// CN2 37 UNCOMMON Spire Phantasm
package convoke.cards;

import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.abilities.keyword.FlyingAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.constants.Zone;

public final class SpirePhantasm extends CardImpl {

    public SpirePhantasm(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{U}{U}");
        this.subtype.add(SubType.GARGOYLE);
        this.subtype.add(SubType.ILLUSION);
        this.power = new MageInt(3);
        this.toughness = new MageInt(2);

        // Reveal this card as you draft it. The next time a player drafts a card from this booster pack, guess that card's name. Then that player reveals the drafted card.
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("Reveal {this} as you draft it. The next time a player drafts a card from this booster pack, guess that card's name. Then that player reveals the drafted card.")));

        // Flying
        this.addAbility(FlyingAbility.getInstance());

        // When this creature enters, if you guessed correctly for a card named Spire Phantasm, draw a card.
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("When {this} enters, if you guessed correctly for a card named Spire Phantasm, draw a card.")));
    }

    private SpirePhantasm(final SpirePhantasm card) {
        super(card);
    }

    @Override
    public SpirePhantasm copy() {
        return new SpirePhantasm(this);
    }
}
