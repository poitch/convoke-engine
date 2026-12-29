// CN2 27 RARE Arcane Savant
package convoke.cards;

import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.constants.Zone;

public final class ArcaneSavant extends CardImpl {

    public ArcaneSavant(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{U}{U}");
        this.subtype.add(SubType.HUMAN);
        this.subtype.add(SubType.WIZARD);
        this.power = new MageInt(3);
        this.toughness = new MageInt(3);

        // Before you shuffle your deck to start the game, you may reveal this card from your deck and exile an instant or sorcery card you drafted that isn't in your deck.
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("Before you shuffle your deck to start the game, you may reveal {this} from your deck and exile an instant or sorcery card you drafted that isn't in your deck.")));

        // When this creature enters, copy a card you exiled with cards named Arcane Savant. You may cast the copy without paying its mana cost.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new InfoEffect("copy a card you exiled with cards named Arcane Savant. You may cast the copy without paying its mana cost")));
    }

    private ArcaneSavant(final ArcaneSavant card) {
        super(card);
    }

    @Override
    public ArcaneSavant copy() {
        return new ArcaneSavant(this);
    }
}
