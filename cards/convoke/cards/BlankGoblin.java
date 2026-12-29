// UNF 107 COMMON _____ Goblin
package convoke.cards;

import convoke.stickers.NameItEffect;
import convoke.stickers.Sticker;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.Mana;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.game.Game;
import mage.players.Player;

public final class BlankGoblin extends CardImpl implements UsesStickers {

    public BlankGoblin(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{R}");
        this.subtype.add(SubType.GOBLIN);
        this.subtype.add(SubType.GUEST);
        this.power = new MageInt(2);
        this.toughness = new MageInt(2);

        this.addAbility(new EntersBattlefieldTriggeredAbility(new BlankGoblinEffect()));
    }

    private BlankGoblin(final BlankGoblin card) {
        super(card);
    }

    @Override
    public BlankGoblin copy() {
        return new BlankGoblin(this);
    }
}

class BlankGoblinEffect extends NameItEffect {

    BlankGoblinEffect() {
        super(Outcome.PutManaInPool, ". Add {R} for each unique vowel on that sticker. <i>(The vowels are A, E, I, O, U, and Y.)</i>");
    }

    private BlankGoblinEffect(final BlankGoblinEffect effect) {
        super(effect);
    }

    @Override
    public BlankGoblinEffect copy() {
        return new BlankGoblinEffect(this);
    }

    @Override
    protected void named(Sticker sticker, Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        if (player != null) {
            player.getManaPool().addMana(Mana.RedMana(sticker.uniqueVowels()), game, source);
        }
    }
}
