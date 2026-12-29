// UNF 156 UNCOMMON Squirrel Squatters
// UNF 442 UNCOMMON Squirrel Squatters
package convoke.cards;

import convoke.attractions.AttractionsVisitedCount;
import convoke.attractions.OpenAttractionEffect;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.AttacksTriggeredAbility;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.effects.common.CreateTokenEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.game.permanent.token.SquirrelToken;

public final class SquirrelSquatters extends CardImpl {

    public SquirrelSquatters(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{G}{G}");
        this.subtype.add(SubType.SQUIRREL);
        this.power = new MageInt(4);
        this.toughness = new MageInt(4);

        // When this creature enters, open an Attraction.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new OpenAttractionEffect()));

        // Whenever this creature attacks, create a 1/1 green Squirrel creature token that's tapped and attacking for each Attraction you've visited this turn.
        this.addAbility(new AttacksTriggeredAbility(new CreateTokenEffect(new SquirrelToken(), AttractionsVisitedCount.instance, true, true)
                .setText("create a 1/1 green Squirrel creature token that's tapped and attacking for each Attraction you've visited this turn"), false));
    }

    private SquirrelSquatters(final SquirrelSquatters card) {
        super(card);
    }

    @Override
    public SquirrelSquatters copy() {
        return new SquirrelSquatters(this);
    }
}
