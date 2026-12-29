// CNS 53 RARE Aether Searcher
package convoke.cards;

import convoke.rules.NeverNotedPredicate;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.abilities.effects.common.search.SearchLibraryPutInHandEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.constants.Zone;
import mage.filter.FilterCard;
import mage.target.common.TargetCardInLibrary;

public final class AetherSearcher extends CardImpl {

    private static final FilterCard filter = new FilterCard("card with a name you noted");

    static {
        filter.add(NeverNotedPredicate.instance);
    }

    public AetherSearcher(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT, CardType.CREATURE}, "{7}");
        this.subtype.add(SubType.CONSTRUCT);
        this.power = new MageInt(6);
        this.toughness = new MageInt(4);

        // Reveal this card as you draft it. Reveal the next card you draft and note its name.
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("Reveal {this} as you draft it. Reveal the next card you draft and note its name.")));

        // When this creature enters, you may search your library for a card with a name you noted, reveal it, put it into your hand, then shuffle.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new SearchLibraryPutInHandEffect(new TargetCardInLibrary(0, 1, filter), true)
                .setText("search your hand and/or library for a card with a name noted as you drafted cards named Aether Searcher. You may cast it without paying its mana cost. If you search your library this way, shuffle"), true));
    }

    private AetherSearcher(final AetherSearcher card) {
        super(card);
    }

    @Override
    public AetherSearcher copy() {
        return new AetherSearcher(this);
    }
}
