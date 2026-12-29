// UNF 167 UNCOMMON Dee Kay, Finder of the Lost
// UNF 259 UNCOMMON Dee Kay, Finder of the Lost
// UNF 453 UNCOMMON Dee Kay, Finder of the Lost
// UNF 510 UNCOMMON Dee Kay, Finder of the Lost
package convoke.cards;

import convoke.attractions.OpenAttractionEffect;
import convoke.attractions.RollTriggeredAbility;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.effects.common.GainLifeEffect;
import mage.abilities.effects.common.LoseLifeOpponentsEffect;
import mage.abilities.effects.common.MayTapOrUntapTargetEffect;
import mage.abilities.effects.common.ReturnFromGraveyardToHandTargetEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.constants.SuperType;
import mage.filter.StaticFilters;
import mage.target.TargetPermanent;
import mage.target.common.TargetCardInYourGraveyard;

public final class DeeKayFinderOfTheLost extends CardImpl {

    public DeeKayFinderOfTheLost(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{1}{U}{B}");
        this.supertype.add(SuperType.LEGENDARY);
        this.subtype.add(SubType.ZOMBIE);
        this.subtype.add(SubType.EMPLOYEE);
        this.power = new MageInt(1);
        this.toughness = new MageInt(4);

        // When Dee Kay enters, open an Attraction.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new OpenAttractionEffect()));

        // Whenever you roll a 2, each opponent loses 1 life and you gain 1 life.
        Ability ability = new RollTriggeredAbility(2, new LoseLifeOpponentsEffect(1));
        ability.addEffect(new GainLifeEffect(1).concatBy("and"));
        this.addAbility(ability);

        // Whenever you roll a 4, you may tap or untap target artifact or creature.
        ability = new RollTriggeredAbility(4, new MayTapOrUntapTargetEffect());
        ability.addTarget(new TargetPermanent(StaticFilters.FILTER_PERMANENT_ARTIFACT_OR_CREATURE));
        this.addAbility(ability);

        // Whenever you roll a 6, return target creature card from your graveyard to your hand.
        ability = new RollTriggeredAbility(6, new ReturnFromGraveyardToHandTargetEffect());
        ability.addTarget(new TargetCardInYourGraveyard(StaticFilters.FILTER_CARD_CREATURE_YOUR_GRAVEYARD));
        this.addAbility(ability);
    }

    private DeeKayFinderOfTheLost(final DeeKayFinderOfTheLost card) {
        super(card);
    }

    @Override
    public DeeKayFinderOfTheLost copy() {
        return new DeeKayFinderOfTheLost(this);
    }
}
