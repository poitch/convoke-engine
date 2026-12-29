// UNF 365 RARE "Lifetime" Pass Holder
// UNF 79 RARE "Lifetime" Pass Holder
package convoke.cards;

import convoke.attractions.AttractionEvent;
import convoke.attractions.AttractionTriggeredAbility;
import convoke.attractions.OpenAttractionEffect;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.DiesSourceTriggeredAbility;
import mage.abilities.common.EntersBattlefieldTappedAbility;
import mage.abilities.effects.common.ReturnSourceFromGraveyardToBattlefieldEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.constants.Zone;

public final class LifetimePassHolder extends CardImpl {

    public LifetimePassHolder(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{B}");
        this.subtype.add(SubType.ZOMBIE);
        this.subtype.add(SubType.GUEST);
        this.power = new MageInt(2);
        this.toughness = new MageInt(1);

        // This creature enters tapped.
        this.addAbility(new EntersBattlefieldTappedAbility());

        // When this creature dies, open an Attraction.
        this.addAbility(new DiesSourceTriggeredAbility(new OpenAttractionEffect()));

        // Whenever you roll to visit your Attractions, if you roll a 6, you may return this card from your graveyard to the battlefield.
        this.addAbility(new AttractionTriggeredAbility(Zone.GRAVEYARD, AttractionEvent.ROLLED, 6, new ReturnSourceFromGraveyardToBattlefieldEffect(), true));
    }

    private LifetimePassHolder(final LifetimePassHolder card) {
        super(card);
    }

    @Override
    public LifetimePassHolder copy() {
        return new LifetimePassHolder(this);
    }
}
