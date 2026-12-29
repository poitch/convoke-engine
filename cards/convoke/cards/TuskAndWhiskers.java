// UNF 182 UNCOMMON Tusk and Whiskers
package convoke.cards;

import convoke.stickers.PutStickerEffect;
import convoke.stickers.PutStickerTriggeredAbility;
import convoke.stickers.StickerFilters;
import convoke.stickers.StickerKind;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.effects.common.counter.AddCountersTargetEffect;
import mage.abilities.effects.common.counter.GetTicketCountersControllerEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.constants.SuperType;
import mage.constants.Zone;
import mage.counters.CounterType;

public final class TuskAndWhiskers extends CardImpl implements UsesStickers {

    public TuskAndWhiskers(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{G}{W}");
        this.supertype.add(SuperType.LEGENDARY);
        this.subtype.add(SubType.ELEPHANT);
        this.subtype.add(SubType.MOUSE);
        this.subtype.add(SubType.PERFORMER);
        this.power = new MageInt(4);
        this.toughness = new MageInt(4);

        // Whenever you put an ability sticker on a creature, put a +1/+1 counter on that creature.
        this.addAbility(new PutStickerTriggeredAbility(Zone.BATTLEFIELD, new AddCountersTargetEffect(CounterType.P1P1.createInstance())
                .setText("put a +1/+1 counter on that creature"), false, StickerKind.ABILITY, PutStickerTriggeredAbility.On.CREATURE));

        // {2}{G}{W}, {T}: You get {TK}. You may put a sticker on a nonland permanent you own.
        Ability ability = new SimpleActivatedAbility(new GetTicketCountersControllerEffect(1), new ManaCostsImpl<>("{2}{G}{W}"));
        ability.addCost(new TapSourceCost());
        ability.addEffect(new PutStickerEffect(null, StickerFilters.NONLAND));
        this.addAbility(ability);
    }

    private TuskAndWhiskers(final TuskAndWhiskers card) {
        super(card);
    }

    @Override
    public TuskAndWhiskers copy() {
        return new TuskAndWhiskers(this);
    }
}
