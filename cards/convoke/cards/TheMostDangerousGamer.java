// UNF 174 RARE The Most Dangerous Gamer
// UNF 266 RARE The Most Dangerous Gamer
// UNF 460 RARE The Most Dangerous Gamer
// UNF 517 RARE The Most Dangerous Gamer
package convoke.cards;

import convoke.attractions.AttractionEvent;
import convoke.attractions.AttractionTriggeredAbility;
import convoke.attractions.OpenAttractionEffect;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldOrAttacksSourceTriggeredAbility;
import mage.abilities.effects.common.DestroyTargetEffect;
import mage.abilities.effects.common.counter.AddCountersSourceEffect;
import mage.abilities.keyword.DeathtouchAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.constants.SuperType;
import mage.counters.CounterType;
import mage.target.TargetPermanent;

public final class TheMostDangerousGamer extends CardImpl {

    public TheMostDangerousGamer(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{B}{G}");
        this.supertype.add(SuperType.LEGENDARY);
        this.subtype.add(SubType.HUMAN);
        this.subtype.add(SubType.GAMER);
        this.subtype.add(SubType.GUEST);
        this.power = new MageInt(2);
        this.toughness = new MageInt(2);

        // Deathtouch
        this.addAbility(DeathtouchAbility.getInstance());

        // Whenever The Most Dangerous Gamer enters or attacks, open an Attraction.
        this.addAbility(new EntersBattlefieldOrAttacksSourceTriggeredAbility(new OpenAttractionEffect()));

        // Whenever you open an Attraction, put a +1/+1 counter on The Most Dangerous Gamer.
        this.addAbility(new AttractionTriggeredAbility(AttractionEvent.OPENED, new AddCountersSourceEffect(CounterType.P1P1.createInstance()), false));

        // Whenever you claim the prize of an Attraction, destroy target permanent.
        Ability ability = new AttractionTriggeredAbility(AttractionEvent.CLAIMED, new DestroyTargetEffect(), false);
        ability.addTarget(new TargetPermanent());
        this.addAbility(ability);
    }

    private TheMostDangerousGamer(final TheMostDangerousGamer card) {
        super(card);
    }

    @Override
    public TheMostDangerousGamer copy() {
        return new TheMostDangerousGamer(this);
    }
}
