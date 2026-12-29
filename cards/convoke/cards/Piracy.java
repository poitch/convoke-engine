// P02 42 RARE Piracy
// S99 45 RARE Piracy
package convoke.cards;

import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.OneShotEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.game.Game;

public final class Piracy extends CardImpl {

    public Piracy(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.SORCERY}, "{U}{U}");

        // Until end of turn, you may tap lands you don't control for mana. Spend this mana only to cast spells.
        this.getSpellAbility().addEffect(new PiracyEffect());
    }

    private Piracy(final Piracy card) {
        super(card);
    }

    @Override
    public Piracy copy() {
        return new Piracy(this);
    }
}

class PiracyEffect extends OneShotEffect {

    PiracyEffect() {
        super(Outcome.Benefit);
        staticText = "until end of turn, you may tap lands you don't control for mana. Spend this mana only to cast spells";
    }

    private PiracyEffect(final PiracyEffect effect) {
        super(effect);
    }

    @Override
    public PiracyEffect copy() {
        return new PiracyEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        convoke.rules.Piracy.begin(source.getControllerId(), game);
        return true;
    }
}
