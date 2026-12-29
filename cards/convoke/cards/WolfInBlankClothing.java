// UNF 95 COMMON Wolf in _____ Clothing
package convoke.cards;

import convoke.stickers.NameItEffect;
import convoke.stickers.Sticker;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.common.delayed.ReflexiveTriggeredAbility;
import mage.abilities.effects.common.continuous.BoostTargetEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.game.Game;
import mage.target.common.TargetCreaturePermanent;

public final class WolfInBlankClothing extends CardImpl implements UsesStickers {

    public WolfInBlankClothing(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{B}");
        this.subtype.add(SubType.WOLF);
        this.subtype.add(SubType.GUEST);
        this.power = new MageInt(2);
        this.toughness = new MageInt(3);

        this.addAbility(new EntersBattlefieldTriggeredAbility(new WolfInBlankClothingEffect()));
    }

    private WolfInBlankClothing(final WolfInBlankClothing card) {
        super(card);
    }

    @Override
    public WolfInBlankClothing copy() {
        return new WolfInBlankClothing(this);
    }
}

class WolfInBlankClothingEffect extends NameItEffect {

    WolfInBlankClothingEffect() {
        super(Outcome.UnboostCreature, ". When you do, up to X target creatures each get -1/-1 until end of turn, "
                + "where X is the number of unique vowels on that sticker. <i>(The vowels are A, E, I, O, U, and Y.)</i>");
    }

    private WolfInBlankClothingEffect(final WolfInBlankClothingEffect effect) {
        super(effect);
    }

    @Override
    public WolfInBlankClothingEffect copy() {
        return new WolfInBlankClothingEffect(this);
    }

    @Override
    protected void named(Sticker sticker, Game game, Ability source) {
        ReflexiveTriggeredAbility ability = new ReflexiveTriggeredAbility(
                new BoostTargetEffect(-1, -1, Duration.EndOfTurn), false,
                "up to X target creatures each get -1/-1 until end of turn, where X is the number of unique vowels on that sticker");
        if (sticker.uniqueVowels() > 0) {
            ability.addTarget(new TargetCreaturePermanent(0, sticker.uniqueVowels()));
        }
        game.fireReflexiveTriggeredAbility(ability, source);
    }
}
