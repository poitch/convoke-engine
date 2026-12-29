// UNF 61 UNCOMMON _____ _____ _____ Trespasser
package convoke.cards;

import convoke.stickers.NameStickersCount;
import convoke.stickers.PutStickerEffect;
import convoke.stickers.StickerKind;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.dynamicvalue.common.StaticValue;
import mage.abilities.effects.common.combat.CantBeBlockedSourceEffect;
import mage.abilities.effects.common.continuous.BoostSourceEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.SubType;

public final class BlankBlankBlankTrespasser extends CardImpl implements UsesStickers {

    public BlankBlankBlankTrespasser(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{1}{U}");
        this.subtype.add(SubType.HUMAN);
        this.subtype.add(SubType.ROGUE);
        this.subtype.add(SubType.GUEST);
        this.power = new MageInt(2);
        this.toughness = new MageInt(1);

        // When this creature enters, you may put a name sticker on it.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new PutStickerEffect(StickerKind.NAME)));

        // {3}{U}: This creature gets +1/+0 until end of turn for each name sticker on it. It can't be blocked this turn.
        Ability ability = new SimpleActivatedAbility(new BoostSourceEffect(
                NameStickersCount.ALL, StaticValue.get(0), Duration.EndOfTurn
        ).setText("{this} gets +1/+0 until end of turn for each name sticker on it"), new ManaCostsImpl<>("{3}{U}"));
        ability.addEffect(new CantBeBlockedSourceEffect(Duration.EndOfTurn).setText("It can't be blocked this turn"));
        this.addAbility(ability);
    }

    private BlankBlankBlankTrespasser(final BlankBlankBlankTrespasser card) {
        super(card);
    }

    @Override
    public BlankBlankBlankTrespasser copy() {
        return new BlankBlankBlankTrespasser(this);
    }
}
