// UNF 30 UNCOMMON Sword-Swallowing Seraph
package convoke.cards;

import convoke.stickers.PutStickerEffect;
import convoke.stickers.StickerFilters;
import convoke.stickers.StickerKind;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.ActivateAsSorceryActivatedAbility;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.effects.common.counter.AddCountersTargetEffect;
import mage.abilities.keyword.FlyingAbility;
import mage.abilities.keyword.VigilanceAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.counters.CounterType;
import mage.target.TargetPermanent;

public final class SwordSwallowingSeraph extends CardImpl implements UsesStickers {

    public SwordSwallowingSeraph(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{4}{W}{W}");
        this.subtype.add(SubType.ANGEL);
        this.subtype.add(SubType.PERFORMER);
        this.power = new MageInt(4);
        this.toughness = new MageInt(4);

        // Flying, vigilance
        this.addAbility(FlyingAbility.getInstance());
        this.addAbility(VigilanceAbility.getInstance());

        // When this creature enters, you may put a name sticker on a nonland permanent you own.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new PutStickerEffect(StickerKind.NAME, StickerFilters.NONLAND)));

        // {1}{W}, {T}: Put a +1/+1 counter on another target creature with a name sticker on it. Activate only as a sorcery.
        Ability ability = new ActivateAsSorceryActivatedAbility(
                new AddCountersTargetEffect(CounterType.P1P1.createInstance()), new ManaCostsImpl<>("{1}{W}"));
        ability.addCost(new TapSourceCost());
        ability.addTarget(new TargetPermanent(StickerFilters.anotherCreature(StickerKind.NAME)));
        this.addAbility(ability);
    }

    private SwordSwallowingSeraph(final SwordSwallowingSeraph card) {
        super(card);
    }

    @Override
    public SwordSwallowingSeraph copy() {
        return new SwordSwallowingSeraph(this);
    }
}
