// UNF 38 UNCOMMON Bioluminary
package convoke.cards;

import convoke.stickers.PutStickerEffect;
import convoke.stickers.StickerFilters;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.DealsCombatDamageToAPlayerTriggeredAbility;
import mage.abilities.effects.common.counter.GetTicketCountersControllerEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class Bioluminary extends CardImpl implements UsesStickers {

    public Bioluminary(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{U}");
        this.subtype.add(SubType.MERFOLK);
        this.subtype.add(SubType.PERFORMER);
        this.power = new MageInt(1);
        this.toughness = new MageInt(3);

        // Whenever Bioluminary deals combat damage to a player, you get {TK}{TK}, then you may put a sticker on a nonland permanent you own.
        Ability ability = new DealsCombatDamageToAPlayerTriggeredAbility(new GetTicketCountersControllerEffect(2));
        ability.addEffect(new PutStickerEffect(null, StickerFilters.NONLAND).concatBy(", then"));
        this.addAbility(ability);
    }

    private Bioluminary(final Bioluminary card) {
        super(card);
    }

    @Override
    public Bioluminary copy() {
        return new Bioluminary(this);
    }
}
