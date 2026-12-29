// UNF 356 UNCOMMON Discourtesy Clerk
// UNF 70 UNCOMMON Discourtesy Clerk
package convoke.cards;

import convoke.attractions.AttractionFilters;
import convoke.attractions.OpenAttractionEffect;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.effects.common.DrawCardSourceControllerEffect;
import mage.abilities.effects.common.LoseLifeSourceControllerEffect;
import mage.abilities.triggers.BeginningOfEndStepTriggeredAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.constants.TargetController;

public final class DiscourtesyClerk extends CardImpl {

    public DiscourtesyClerk(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{B}");
        this.subtype.add(SubType.VAMPIRE);
        this.subtype.add(SubType.EMPLOYEE);
        this.power = new MageInt(3);
        this.toughness = new MageInt(2);

        // When this creature enters, open an Attraction.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new OpenAttractionEffect()));

        // At the beginning of your end step, if you control three or more Attractions, you draw a card and you lose 1 life.
        Ability ability = new BeginningOfEndStepTriggeredAbility(TargetController.YOU, new DrawCardSourceControllerEffect(1, true), false, AttractionFilters.THREE);
        ability.addEffect(new LoseLifeSourceControllerEffect(1).concatBy("and"));
        this.addAbility(ability);
    }

    private DiscourtesyClerk(final DiscourtesyClerk card) {
        super(card);
    }

    @Override
    public DiscourtesyClerk copy() {
        return new DiscourtesyClerk(this);
    }
}
