// UNF 5 COMMON _____ Bird Gets the Worm
package convoke.cards;

import convoke.stickers.NameItEffect;
import convoke.stickers.Sticker;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.keyword.FlyingAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.game.Game;
import mage.players.Player;

public final class BlankBirdGetsTheWorm extends CardImpl implements UsesStickers {

    public BlankBirdGetsTheWorm(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{W}{W}");
        this.subtype.add(SubType.BIRD);
        this.subtype.add(SubType.GUEST);
        this.power = new MageInt(2);
        this.toughness = new MageInt(4);

        // Flying
        this.addAbility(FlyingAbility.getInstance());

        this.addAbility(new EntersBattlefieldTriggeredAbility(new BlankBirdGetsTheWormEffect()));
    }

    private BlankBirdGetsTheWorm(final BlankBirdGetsTheWorm card) {
        super(card);
    }

    @Override
    public BlankBirdGetsTheWorm copy() {
        return new BlankBirdGetsTheWorm(this);
    }
}

class BlankBirdGetsTheWormEffect extends NameItEffect {

    BlankBirdGetsTheWormEffect() {
        super(Outcome.GainLife, ". You gain X life, where X is the number of unique vowels on that sticker. <i>(The vowels are A, E, I, O, U, and Y.)</i>");
    }

    private BlankBirdGetsTheWormEffect(final BlankBirdGetsTheWormEffect effect) {
        super(effect);
    }

    @Override
    public BlankBirdGetsTheWormEffect copy() {
        return new BlankBirdGetsTheWormEffect(this);
    }

    @Override
    protected void named(Sticker sticker, Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        if (player != null) {
            player.gainLife(sticker.uniqueVowels(), game, source);
        }
    }
}
