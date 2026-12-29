// UNF 196 UNCOMMON Wicker Picker
package convoke.cards;

import convoke.stickers.StickerKickerAbility;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.common.continuous.GainAbilityControlledSpellsEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.filter.common.FilterNonlandCard;

public final class WickerPicker extends CardImpl implements UsesStickers {

    private static final FilterNonlandCard filter = new FilterNonlandCard("creature spells you cast");

    static {
        filter.add(CardType.CREATURE.getPredicate());
    }

    public WickerPicker(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT, CardType.CREATURE}, "{3}");
        this.subtype.add(SubType.SCARECROW);
        this.subtype.add(SubType.GUEST);
        this.power = new MageInt(2);
        this.toughness = new MageInt(3);

        // Creature spells you cast have sticker kicker {1}.
        this.addAbility(new SimpleStaticAbility(new GainAbilityControlledSpellsEffect(new StickerKickerAbility("{1}"), filter)
                .setText("Creature spells you cast have sticker kicker {1}. <i>(You may pay an additional {1} as you cast a creature spell. If you do, you get {TK}, then you may put a sticker on it.)</i>")));
    }

    private WickerPicker(final WickerPicker card) {
        super(card);
    }

    @Override
    public WickerPicker copy() {
        return new WickerPicker(this);
    }
}
