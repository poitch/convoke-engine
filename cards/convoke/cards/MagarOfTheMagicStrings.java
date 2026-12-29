// UNF 171 MYTHIC Magar of the Magic Strings
// UNF 263 MYTHIC Magar of the Magic Strings
// UNF 457 MYTHIC Magar of the Magic Strings
// UNF 514 MYTHIC Magar of the Magic Strings
package convoke.cards;

import java.util.Collections;
import java.util.UUID;
import mage.MageInt;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.common.DealsCombatDamageToAPlayerTriggeredAbility;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.costs.Cost;
import mage.abilities.costs.Costs;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.continuous.BecomesFaceDownCreatureEffect;
import mage.abilities.effects.common.replacement.LeaveBattlefieldExileSourceReplacementEffect;
import mage.cards.Card;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.SuperType;
import mage.constants.Zone;
import mage.filter.StaticFilters;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.target.common.TargetCardInYourGraveyard;
import mage.util.CardUtil;

public final class MagarOfTheMagicStrings extends CardImpl {

    public MagarOfTheMagicStrings(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{1}{B}{R}");
        this.supertype.add(SuperType.LEGENDARY);
        this.subtype.add(SubType.MINOTAUR);
        this.subtype.add(SubType.PERFORMER);
        this.power = new MageInt(3);
        this.toughness = new MageInt(3);

        // {1}{B}{R}: Note the name of target instant or sorcery card in your graveyard and put it onto the battlefield face down. It's a 3/3 creature with "Whenever this creature deals combat damage to a player, you may create a copy of the card with the noted name. You may cast the copy without paying its mana cost" and "If this creature would leave the battlefield, exile it instead of putting it anywhere else."
        Ability ability = new SimpleActivatedAbility(new MagarOfTheMagicStringsEffect(), new ManaCostsImpl<>("{1}{B}{R}"));
        ability.addTarget(new TargetCardInYourGraveyard(StaticFilters.FILTER_CARD_INSTANT_OR_SORCERY_FROM_YOUR_GRAVEYARD));
        this.addAbility(ability);
    }

    private MagarOfTheMagicStrings(final MagarOfTheMagicStrings card) {
        super(card);
    }

    @Override
    public MagarOfTheMagicStrings copy() {
        return new MagarOfTheMagicStrings(this);
    }
}

class MagarOfTheMagicStringsEffect extends OneShotEffect {

    MagarOfTheMagicStringsEffect() {
        super(Outcome.PutCreatureInPlay);
        staticText = "note the name of target instant or sorcery card in your graveyard and put it onto the battlefield face down. It's a 3/3 creature with \"Whenever this creature deals combat damage to a player, you may create a copy of the card with the noted name. You may cast the copy without paying its mana cost\" and \"If this creature would leave the battlefield, exile it instead of putting it anywhere else.\"";
    }

    private MagarOfTheMagicStringsEffect(final MagarOfTheMagicStringsEffect effect) {
        super(effect);
    }

    @Override
    public MagarOfTheMagicStringsEffect copy() {
        return new MagarOfTheMagicStringsEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player controller = game.getPlayer(source.getControllerId());
        Card card = game.getCard(getTargetPointer().getFirst(game, source));
        if (controller == null || card == null) {
            return false;
        }
        Ability faceDown = source.copy();
        faceDown.setWorksFaceDown(true);
        // What lies face down is the front face of a card with two.
        Card side = BecomesFaceDownCreatureEffect.findDefaultCardSideForFaceDown(game, card);
        MageObjectReference reference = new MageObjectReference(side.getId(), side.getZoneChangeCounter(game) + 1, game);
        game.addEffect(new MagarOfTheMagicStringsFaceDownEffect(reference), faceDown);
        return controller.moveCards(Collections.singleton(card), Zone.BATTLEFIELD, source, game, false, true, false, null);
    }
}

class MagarOfTheMagicStringsFaceDownEffect extends BecomesFaceDownCreatureEffect {

    MagarOfTheMagicStringsFaceDownEffect(MageObjectReference reference) {
        super((Costs<Cost>) null, reference, Duration.Custom, BecomesFaceDownCreatureEffect.FaceDownType.MANUAL);
        Ability copy = new DealsCombatDamageToAPlayerTriggeredAbility(new MagarOfTheMagicStringsCopyEffect(), false);
        copy.setWorksFaceDown(true);
        additionalAbilities.add(copy);
        Ability exile = new SimpleStaticAbility(new LeaveBattlefieldExileSourceReplacementEffect("this creature"));
        exile.setWorksFaceDown(true);
        additionalAbilities.add(exile);
    }

    private MagarOfTheMagicStringsFaceDownEffect(final MagarOfTheMagicStringsFaceDownEffect effect) {
        super(effect);
    }

    @Override
    public MagarOfTheMagicStringsFaceDownEffect copy() {
        return new MagarOfTheMagicStringsFaceDownEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        super.apply(game, source);
        Permanent permanent = objectReference.getPermanent(game);
        if (permanent != null && permanent.isFaceDown(game)) {
            permanent.getPower().setModifiedBaseValue(3);
            permanent.getToughness().setModifiedBaseValue(3);
        }
        return true;
    }
}

class MagarOfTheMagicStringsCopyEffect extends OneShotEffect {

    MagarOfTheMagicStringsCopyEffect() {
        super(Outcome.Copy);
        staticText = "you may create a copy of the card with the noted name. You may cast the copy without paying its mana cost";
    }

    private MagarOfTheMagicStringsCopyEffect(final MagarOfTheMagicStringsCopyEffect effect) {
        super(effect);
    }

    @Override
    public MagarOfTheMagicStringsCopyEffect copy() {
        return new MagarOfTheMagicStringsCopyEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player controller = game.getPlayer(source.getControllerId());
        Card side = game.getCard(source.getSourceId());
        Card card = side == null ? null : side.getMainCard();
        if (controller == null || card == null || !card.isInstantOrSorcery(game)
                || !controller.chooseUse(outcome, "Create a copy of " + card.getName() + "?", source, game)) {
            return true;
        }
        Card copy = game.copyCard(card, source, controller.getId(), Zone.EXILED);
        if (copy != null && controller.chooseUse(outcome, "Cast the copy of " + card.getName() + " without paying its mana cost?", source, game)) {
            CardUtil.castSingle(controller, source, game, copy, true);
        }
        return true;
    }
}
