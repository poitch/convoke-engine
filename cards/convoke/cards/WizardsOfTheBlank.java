// UNF 64 COMMON Wizards of the _____
package convoke.cards;

import convoke.stickers.NameItEffect;
import convoke.stickers.Sticker;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.effects.common.LookLibraryAndPickControllerEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.PutCards;
import mage.constants.SubType;
import mage.game.Game;

public final class WizardsOfTheBlank extends CardImpl implements UsesStickers {

    public WizardsOfTheBlank(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{U}{U}");
        this.subtype.add(SubType.HUMAN);
        this.subtype.add(SubType.WIZARD);
        this.subtype.add(SubType.PERFORMER);
        this.power = new MageInt(3);
        this.toughness = new MageInt(1);

        this.addAbility(new EntersBattlefieldTriggeredAbility(new WizardsOfTheBlankEffect()));
    }

    private WizardsOfTheBlank(final WizardsOfTheBlank card) {
        super(card);
    }

    @Override
    public WizardsOfTheBlank copy() {
        return new WizardsOfTheBlank(this);
    }
}

class WizardsOfTheBlankEffect extends NameItEffect {

    WizardsOfTheBlankEffect() {
        super(Outcome.DrawCard, ", then look at the top X cards of your library, where X is the number of unique vowels on that sticker. "
                + "Put one of those cards into your hand and the rest on the bottom of your library in any order. "
                + "<i>(The vowels are A, E, I, O, U, and Y.)</i>");
    }

    private WizardsOfTheBlankEffect(final WizardsOfTheBlankEffect effect) {
        super(effect);
    }

    @Override
    public WizardsOfTheBlankEffect copy() {
        return new WizardsOfTheBlankEffect(this);
    }

    @Override
    protected void named(Sticker sticker, Game game, Ability source) {
        new LookLibraryAndPickControllerEffect(
                sticker.uniqueVowels(), 1, PutCards.HAND, PutCards.BOTTOM_ANY).apply(game, source);
    }
}
