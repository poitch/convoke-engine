// UNF 57 COMMON Prize Wall
package convoke.cards;

import convoke.stickers.PutStickerEffect;
import convoke.stickers.StickerFilters;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.ActivateAsSorceryActivatedAbility;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.effects.common.counter.GetTicketCountersControllerEffect;
import mage.abilities.keyword.DefenderAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class PrizeWall extends CardImpl implements UsesStickers {

    public PrizeWall(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{1}{U}");
        this.subtype.add(SubType.WALL);
        this.power = new MageInt(0);
        this.toughness = new MageInt(4);

        // Defender
        this.addAbility(DefenderAbility.getInstance());

        // {U}, {T}: You get {TK}.
        Ability ability = new SimpleActivatedAbility(new GetTicketCountersControllerEffect(1), new ManaCostsImpl<>("{U}"));
        ability.addCost(new TapSourceCost());
        this.addAbility(ability);

        // {4}{U}, {T}: You may put a sticker on a nonland permanent you own. Activate only as a sorcery.
        ability = new ActivateAsSorceryActivatedAbility(new PutStickerEffect(null, StickerFilters.NONLAND), new ManaCostsImpl<>("{4}{U}"));
        ability.addCost(new TapSourceCost());
        this.addAbility(ability);
    }

    private PrizeWall(final PrizeWall card) {
        super(card);
    }

    @Override
    public PrizeWall copy() {
        return new PrizeWall(this);
    }
}
