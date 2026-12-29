// LEA 249 RARE Illusionary Mask
// LEB 250 RARE Illusionary Mask
// 2ED 250 RARE Illusionary Mask
// 30A 246 RARE Illusionary Mask
// 30A 543 RARE Illusionary Mask
package convoke.cards;

import convoke.rules.MaskedSpellAbility;
import convoke.rules.Payment;
import java.util.List;
import java.util.UUID;
import mage.Mana;
import mage.abilities.Ability;
import mage.abilities.common.ActivateAsSorceryActivatedAbility;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.effects.OneShotEffect;
import mage.cards.Card;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.filter.FilterCard;
import mage.filter.common.FilterCreatureCard;
import mage.filter.predicate.Predicate;
import mage.game.Game;
import mage.players.Player;
import mage.target.TargetCard;
import mage.target.common.TargetCardInHand;

public final class IllusionaryMask extends CardImpl {

    public IllusionaryMask(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "{2}");

        // {X}: You may choose a creature card in your hand whose mana cost could be paid by some amount of, or all of, the mana you spent on {X}. If you do, you may cast that card face down as a 2/2 creature spell without paying its mana cost. If the creature that spell becomes as it resolves has not been turned face up and would assign or deal damage, be dealt damage, or become tapped, instead it's turned face up and assigns or deals damage, is dealt damage, or becomes tapped. Activate only as a sorcery.
        this.addAbility(new ActivateAsSorceryActivatedAbility(new IllusionaryMaskEffect(), new ManaCostsImpl<>("{X}")));
    }

    private IllusionaryMask(final IllusionaryMask card) {
        super(card);
    }

    @Override
    public IllusionaryMask copy() {
        return new IllusionaryMask(this);
    }
}

class IllusionaryMaskPredicate implements Predicate<Card> {

    private final Mana mana;

    IllusionaryMaskPredicate(Mana mana) {
        this.mana = mana;
    }

    @Override
    public boolean apply(Card input, Game game) {
        List<String> symbols = input.getManaCostSymbols();
        return !symbols.isEmpty() && Payment.covers(symbols, mana);
    }

    @Override
    public String toString() {
        return "Payable with the mana spent";
    }
}

class IllusionaryMaskEffect extends OneShotEffect {

    IllusionaryMaskEffect() {
        super(Outcome.PutCreatureInPlay);
        staticText = "you may choose a creature card in your hand whose mana cost could be paid by some amount of, or all of, the mana you spent on {X}. If you do, you may cast that card face down as a 2/2 creature spell without paying its mana cost. If the creature that spell becomes as it resolves has not been turned face up and would assign or deal damage, be dealt damage, or become tapped, instead it's turned face up and assigns or deals damage, is dealt damage, or becomes tapped";
    }

    private IllusionaryMaskEffect(final IllusionaryMaskEffect effect) {
        super(effect);
    }

    @Override
    public IllusionaryMaskEffect copy() {
        return new IllusionaryMaskEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        if (player == null) {
            return false;
        }
        FilterCard filter = new FilterCreatureCard("creature card to cast face down");
        filter.add(new IllusionaryMaskPredicate(source.getManaCostsToPay().getUsedManaToPay()));
        TargetCard target = new TargetCardInHand(0, 1, filter);
        target.withNotTarget(true);
        if (player.getHand().count(filter, source.getControllerId(), source, game) < 1 || !player.choose(outcome, target, source, game)) {
            return true;
        }
        Card card = game.getCard(target.getFirstTarget());
        return card == null || MaskedSpellAbility.cast(card, player, source, game);
    }
}
