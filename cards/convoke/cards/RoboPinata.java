// UNF 25 COMMON Robo-Pinata
package convoke.cards;

import convoke.stickers.PutStickerEffect;
import convoke.stickers.StickerFilters;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.Mode;
import mage.abilities.common.DiesSourceTriggeredAbility;
import mage.abilities.effects.common.counter.GetTicketCountersControllerEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class RoboPinata extends CardImpl implements UsesStickers {

    public RoboPinata(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT, CardType.CREATURE}, "{2}{W}");
        this.subtype.add(SubType.CLOWN);
        this.subtype.add(SubType.ROBOT);
        this.power = new MageInt(2);
        this.toughness = new MageInt(1);

        // When Robo-Pinata dies, choose one --
        // * You get {TK}{TK}.
        Ability ability = new DiesSourceTriggeredAbility(new GetTicketCountersControllerEffect(2));

        // * You may put a sticker on a nonland permanent you own.
        ability.addMode(new Mode(new PutStickerEffect(null, StickerFilters.NONLAND)));
        this.addAbility(ability);
    }

    private RoboPinata(final RoboPinata card) {
        super(card);
    }

    @Override
    public RoboPinata copy() {
        return new RoboPinata(this);
    }
}
