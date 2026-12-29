// UNF 180 UNCOMMON Spinnerette, Arachnobat
// UNF 271 UNCOMMON Spinnerette, Arachnobat
// UNF 466 UNCOMMON Spinnerette, Arachnobat
// UNF 522 UNCOMMON Spinnerette, Arachnobat
package convoke.cards;

import convoke.attractions.AttractionFilters;
import convoke.attractions.OpenAttractionEffect;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.decorator.ConditionalContinuousEffect;
import mage.abilities.effects.common.continuous.BoostSourceEffect;
import mage.abilities.effects.common.continuous.GainAbilitySourceEffect;
import mage.abilities.keyword.MenaceAbility;
import mage.abilities.keyword.ReachAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.SubType;
import mage.constants.SuperType;

public final class SpinneretteArachnobat extends CardImpl {

    public SpinneretteArachnobat(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{B}{G}");
        this.supertype.add(SuperType.LEGENDARY);
        this.subtype.add(SubType.SPIDER);
        this.subtype.add(SubType.PERFORMER);
        this.power = new MageInt(2);
        this.toughness = new MageInt(4);

        // Reach
        this.addAbility(ReachAbility.getInstance());

        // When Spinnerette enters, open an Attraction.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new OpenAttractionEffect()));

        // As long as you control three or more Attractions, Spinnerette gets +2/+0 and has menace.
        Ability ability = new SimpleStaticAbility(new ConditionalContinuousEffect(new BoostSourceEffect(2, 0, Duration.WhileOnBattlefield),
                AttractionFilters.THREE, "as long as you control three or more Attractions, {this} gets +2/+0"));
        ability.addEffect(new ConditionalContinuousEffect(new GainAbilitySourceEffect(new MenaceAbility(false), Duration.WhileOnBattlefield),
                AttractionFilters.THREE, "and has menace"));
        this.addAbility(ability);
    }

    private SpinneretteArachnobat(final SpinneretteArachnobat card) {
        super(card);
    }

    @Override
    public SpinneretteArachnobat copy() {
        return new SpinneretteArachnobat(this);
    }
}
