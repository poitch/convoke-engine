// UNF 21 UNCOMMON Park Bleater
package convoke.cards;

import convoke.stickers.PutStickerEffect;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldAllTriggeredAbility;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.effects.common.counter.GetTicketCountersControllerEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.constants.TargetController;
import mage.filter.FilterPermanent;
import mage.filter.common.FilterCreaturePermanent;
import mage.filter.predicate.mageobject.AnotherPredicate;
import mage.filter.predicate.permanent.EnteredThisTurnPredicate;

public final class ParkBleater extends CardImpl implements UsesStickers {

    private static final FilterPermanent another = new FilterCreaturePermanent("another creature you own");
    private static final FilterPermanent entered = new FilterCreaturePermanent("creature you own that entered this turn");

    static {
        another.add(AnotherPredicate.instance);
        another.add(TargetController.YOU.getOwnerPredicate());
        entered.add(TargetController.YOU.getOwnerPredicate());
        entered.add(EnteredThisTurnPredicate.instance);
    }

    public ParkBleater(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{W}");
        this.subtype.add(SubType.GOAT);
        this.subtype.add(SubType.EMPLOYEE);
        this.power = new MageInt(2);
        this.toughness = new MageInt(2);

        // Whenever another creature you own enters, you get {TK}.
        this.addAbility(new EntersBattlefieldAllTriggeredAbility(new GetTicketCountersControllerEffect(1), another));

        // {W}, {T}: You may put a sticker on a creature you own that entered this turn.
        Ability ability = new SimpleActivatedAbility(new PutStickerEffect(null, entered), new ManaCostsImpl<>("{W}"));
        ability.addCost(new TapSourceCost());
        this.addAbility(ability);
    }

    private ParkBleater(final ParkBleater card) {
        super(card);
    }

    @Override
    public ParkBleater copy() {
        return new ParkBleater(this);
    }
}
