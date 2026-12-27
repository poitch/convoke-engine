package convoke.attractions;

import mage.abilities.condition.Condition;
import mage.abilities.condition.common.PermanentsOnTheBattlefieldCondition;
import mage.constants.ComparisonType;
import mage.constants.SubType;
import mage.filter.FilterPermanent;
import mage.filter.common.FilterControlledPermanent;

public final class AttractionFilters {

    public static final FilterPermanent ANY = new FilterPermanent(SubType.ATTRACTION, "Attraction");
    public static final Condition THREE = new PermanentsOnTheBattlefieldCondition(
            new FilterControlledPermanent(SubType.ATTRACTION, "you control three or more Attractions"), ComparisonType.MORE_THAN, 2);

    private AttractionFilters() {
    }
}
