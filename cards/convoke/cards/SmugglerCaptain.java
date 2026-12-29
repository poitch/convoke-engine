// CN2 47 UNCOMMON Smuggler Captain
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

public final class SmugglerCaptain extends CardImpl {

    private static final FilterCard filter = new FilterCard("card with a name you noted");

    static {
        filter.add(NeverNotedPredicate.instance);
    }

    public SmugglerCaptain(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{B}");
        this.subtype.add(SubType.HUMAN);
        this.subtype.add(SubType.PIRATE);
        this.power = new MageInt(2);
        this.toughness = new MageInt(2);

        // Draft this card face up. As you draft a card, you may reveal it, note its name, then turn this card face down.
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new InfoEffect("Draft {this} face up. As you draft a card, you may reveal it, note its name, then turn {this} face down.")));

        // When this creature enters, you may search your library for a card with a name you noted, reveal it, put it into your hand, then shuffle.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new SearchLibraryPutInHandEffect(new TargetCardInLibrary(0, 1, filter), true)
                .setText("search your library for a card with a name you noted for cards named Smuggler Captain, reveal it, put it into your hand, then shuffle"), true));
    }

    private SmugglerCaptain(final SmugglerCaptain card) {
        super(card);
    }

    @Override
    public SmugglerCaptain copy() {
        return new SmugglerCaptain(this);
    }
}
