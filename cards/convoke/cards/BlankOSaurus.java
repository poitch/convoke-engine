// UNF 148 COMMON _____-o-saurus
package convoke.cards;

import convoke.stickers.NameItEffect;
import convoke.stickers.Sticker;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.keyword.TrampleAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.counters.CounterType;
import mage.game.Game;
import mage.game.permanent.Permanent;

public final class BlankOSaurus extends CardImpl implements UsesStickers {

    public BlankOSaurus(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{4}{G}{G}");
        this.subtype.add(SubType.ALIEN);
        this.subtype.add(SubType.DINOSAUR);
        this.power = new MageInt(3);
        this.toughness = new MageInt(3);

        // Trample
        this.addAbility(TrampleAbility.getInstance());

        this.addAbility(new EntersBattlefieldTriggeredAbility(new BlankOSaurusEffect()));
    }

    private BlankOSaurus(final BlankOSaurus card) {
        super(card);
    }

    @Override
    public BlankOSaurus copy() {
        return new BlankOSaurus(this);
    }
}

class BlankOSaurusEffect extends NameItEffect {

    BlankOSaurusEffect() {
        super(Outcome.BoostCreature, ". Put a +1/+1 counter on it for each unique vowel on that sticker. <i>(The vowels are A, E, I, O, U, and Y.)</i>");
    }

    private BlankOSaurusEffect(final BlankOSaurusEffect effect) {
        super(effect);
    }

    @Override
    public BlankOSaurusEffect copy() {
        return new BlankOSaurusEffect(this);
    }

    @Override
    protected void named(Sticker sticker, Game game, Ability source) {
        Permanent permanent = source.getSourcePermanentIfItStillExists(game);
        if (permanent != null && sticker.uniqueVowels() > 0) {
            permanent.addCounters(CounterType.P1P1.createInstance(sticker.uniqueVowels()), source.getControllerId(), source, game);
        }
    }
}
