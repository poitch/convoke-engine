// UNF 379 COMMON Soul Swindler
// UNF 93 COMMON Soul Swindler
package convoke.cards;

import convoke.attractions.OpenAttractionEffect;
import convoke.attractions.VisitedAttractionCondition;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.decorator.ConditionalContinuousEffect;
import mage.abilities.effects.common.continuous.GainAbilitySourceEffect;
import mage.abilities.keyword.IndestructibleAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.SubType;

public final class SoulSwindler extends CardImpl {

    public SoulSwindler(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{4}{B}");
        this.subtype.add(SubType.DEMON);
        this.subtype.add(SubType.EMPLOYEE);
        this.power = new MageInt(5);
        this.toughness = new MageInt(3);

        // As long as you've visited an Attraction this turn, this creature has indestructible.
        this.addAbility(new SimpleStaticAbility(new ConditionalContinuousEffect(
                new GainAbilitySourceEffect(IndestructibleAbility.getInstance(), Duration.WhileOnBattlefield),
                VisitedAttractionCondition.instance, "as long as you've visited an Attraction this turn, {this} has indestructible")));

        // When this creature enters, open an Attraction.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new OpenAttractionEffect()));
    }

    private SoulSwindler(final SoulSwindler card) {
        super(card);
    }

    @Override
    public SoulSwindler copy() {
        return new SoulSwindler(this);
    }
}
