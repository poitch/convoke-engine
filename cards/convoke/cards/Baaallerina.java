// UNF 35 UNCOMMON Baaallerina
package convoke.cards;

import convoke.stickers.PutStickerEffect;
import convoke.stickers.StickerFilters;
import convoke.stickers.StickerKind;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.effects.common.continuous.GainAbilityTargetEffect;
import mage.abilities.keyword.FlyingAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.SubType;
import mage.target.TargetPermanent;

public final class Baaallerina extends CardImpl implements UsesStickers {

    public Baaallerina(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{U}");
        this.subtype.add(SubType.SHEEP);
        this.subtype.add(SubType.PERFORMER);
        this.power = new MageInt(3);
        this.toughness = new MageInt(3);

        // Flying
        this.addAbility(FlyingAbility.getInstance());

        // When this creature enters, you may put a name sticker on a nonland permanent you own.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new PutStickerEffect(StickerKind.NAME, StickerFilters.NONLAND)));

        // {2}{U}: Another target creature with a name sticker on it gains flying until end of turn.
        Ability ability = new SimpleActivatedAbility(
                new GainAbilityTargetEffect(FlyingAbility.getInstance(), Duration.EndOfTurn), new ManaCostsImpl<>("{2}{U}"));
        ability.addTarget(new TargetPermanent(StickerFilters.anotherCreature(StickerKind.NAME)));
        this.addAbility(ability);
    }

    private Baaallerina(final Baaallerina card) {
        super(card);
    }

    @Override
    public Baaallerina copy() {
        return new Baaallerina(this);
    }
}
