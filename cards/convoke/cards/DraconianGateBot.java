// UNF 188 COMMON Draconian Gate-Bot
// UNF 474 COMMON Draconian Gate-Bot
package convoke.cards;

import convoke.attractions.AttractionFilters;
import convoke.attractions.OpenAttractionEffect;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.Mode;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.effects.common.DestroyTargetEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.target.TargetPermanent;

public final class DraconianGateBot extends CardImpl {

    public DraconianGateBot(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT, CardType.CREATURE}, "{5}");
        this.subtype.add(SubType.ROBOT);
        this.power = new MageInt(4);
        this.toughness = new MageInt(2);

        // When this creature enters, choose one —
        // • Open an Attraction.
        Ability ability = new EntersBattlefieldTriggeredAbility(new OpenAttractionEffect());

        // • Destroy target Attraction. (It's put into its owner's junkyard.)
        Mode mode = new Mode(new DestroyTargetEffect("destroy target Attraction. <i>(It's put into its owner's junkyard.)</i>"));
        mode.addTarget(new TargetPermanent(AttractionFilters.ANY));
        ability.addMode(mode);
        this.addAbility(ability);
    }

    private DraconianGateBot(final DraconianGateBot card) {
        super(card);
    }

    @Override
    public DraconianGateBot copy() {
        return new DraconianGateBot(this);
    }
}
