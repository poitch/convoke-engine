// UNF 135 COMMON Coming Attraction
// UNF 421 COMMON Coming Attraction
package convoke.cards;

import convoke.attractions.OpenAttractionEffect;
import java.util.UUID;
import mage.abilities.effects.common.search.SearchLibraryPutInPlayEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.filter.StaticFilters;
import mage.target.common.TargetCardInLibrary;

public final class ComingAttraction extends CardImpl {

    public ComingAttraction(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.SORCERY}, "{2}{G}");

        // Search your library for a basic land card, put it onto the battlefield tapped, then shuffle. Open an Attraction.
        this.getSpellAbility().addEffect(new SearchLibraryPutInPlayEffect(new TargetCardInLibrary(StaticFilters.FILTER_CARD_BASIC_LAND), true));
        this.getSpellAbility().addEffect(new OpenAttractionEffect());
    }

    private ComingAttraction(final ComingAttraction card) {
        super(card);
    }

    @Override
    public ComingAttraction copy() {
        return new ComingAttraction(this);
    }
}
