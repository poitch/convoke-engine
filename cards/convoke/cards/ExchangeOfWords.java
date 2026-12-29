// UNF 331 RARE Exchange of Words
// UNF 45 RARE Exchange of Words
package convoke.cards;

import convoke.rules.ExchangeTextEffect;
import java.util.List;
import java.util.UUID;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.effects.OneShotEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.game.Game;
import mage.target.common.TargetCreaturePermanent;

public final class ExchangeOfWords extends CardImpl {

    public ExchangeOfWords(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ENCHANTMENT}, "{1}{U}{U}");

        // When this enchantment enters, choose two target creatures. For as long as this enchantment remains on the battlefield, exchange the text boxes of those creatures.
        Ability ability = new EntersBattlefieldTriggeredAbility(new ExchangeOfWordsEffect());
        ability.addTarget(new TargetCreaturePermanent(2));
        this.addAbility(ability);
    }

    private ExchangeOfWords(final ExchangeOfWords card) {
        super(card);
    }

    @Override
    public ExchangeOfWords copy() {
        return new ExchangeOfWords(this);
    }
}

class ExchangeOfWordsEffect extends OneShotEffect {

    ExchangeOfWordsEffect() {
        super(Outcome.Neutral);
        staticText = "choose two target creatures. For as long as {this} remains on the battlefield, exchange the text boxes of those creatures";
    }

    private ExchangeOfWordsEffect(final ExchangeOfWordsEffect effect) {
        super(effect);
    }

    @Override
    public ExchangeOfWordsEffect copy() {
        return new ExchangeOfWordsEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        List<UUID> targets = getTargetPointer().getTargets(game, source);
        if (targets.size() != 2) {
            return false;
        }
        game.addEffect(new ExchangeTextEffect(Duration.UntilSourceLeavesBattlefield,
                new MageObjectReference(targets.get(0), game), new MageObjectReference(targets.get(1), game)), source);
        return true;
    }
}
