// CLB 635 MYTHIC Durnan of the Yawning Portal
// CLB 657 MYTHIC Durnan of the Yawning Portal
package convoke.cards;

import java.util.UUID;
import mage.MageInt;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.common.AttacksTriggeredAbility;
import mage.abilities.common.ChooseABackgroundAbility;
import mage.abilities.effects.ContinuousEffectImpl;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.keyword.UndauntedAbility;
import mage.cards.Card;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.cards.Cards;
import mage.cards.CardsImpl;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Layer;
import mage.constants.Outcome;
import mage.constants.SubLayer;
import mage.constants.SubType;
import mage.constants.SuperType;
import mage.constants.Zone;
import mage.filter.StaticFilters;
import mage.game.Game;
import mage.players.Player;
import mage.target.TargetCard;
import mage.target.common.TargetCardInLibrary;
import mage.util.CardUtil;

public final class DurnanOfTheYawningPortal extends CardImpl {

    public DurnanOfTheYawningPortal(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{G}");
        this.supertype.add(SuperType.LEGENDARY);
        this.subtype.add(SubType.HUMAN);
        this.subtype.add(SubType.WARRIOR);
        this.power = new MageInt(3);
        this.toughness = new MageInt(3);

        // Whenever Durnan attacks, look at the top four cards of your library. You may exile a creature card from among them. Put the rest on the bottom of your library in any order. For as long as that card remains exiled, you may cast it. That spell has undaunted.
        this.addAbility(new AttacksTriggeredAbility(new DurnanOfTheYawningPortalEffect()));

        // Choose a Background
        this.addAbility(ChooseABackgroundAbility.getInstance());
    }

    private DurnanOfTheYawningPortal(final DurnanOfTheYawningPortal card) {
        super(card);
    }

    @Override
    public DurnanOfTheYawningPortal copy() {
        return new DurnanOfTheYawningPortal(this);
    }
}

class DurnanOfTheYawningPortalEffect extends OneShotEffect {

    DurnanOfTheYawningPortalEffect() {
        super(Outcome.PlayForFree);
        staticText = "look at the top four cards of your library. You may exile a creature card from among them. Put the rest on the bottom of your library in any order. For as long as that card remains exiled, you may cast it. That spell has undaunted. <i>(It costs {1} less to cast for each opponent.)</i>";
    }

    private DurnanOfTheYawningPortalEffect(final DurnanOfTheYawningPortalEffect effect) {
        super(effect);
    }

    @Override
    public DurnanOfTheYawningPortalEffect copy() {
        return new DurnanOfTheYawningPortalEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player controller = game.getPlayer(source.getControllerId());
        if (controller == null) {
            return false;
        }
        Cards cards = new CardsImpl(controller.getLibrary().getTopCards(game, 4));
        controller.lookAtCards(source, null, cards, game);
        TargetCard target = new TargetCardInLibrary(0, 1, StaticFilters.FILTER_CARD_CREATURE);
        target.withNotTarget(true);
        controller.choose(outcome, cards, target, source, game);
        Card card = game.getCard(target.getFirstTarget());
        if (card != null) {
            controller.moveCards(card, Zone.EXILED, source, game);
            if (game.getState().getZone(card.getId()) == Zone.EXILED) {
                CardUtil.makeCardPlayable(game, source, card, true, Duration.Custom, false);
                game.addEffect(new DurnanOfTheYawningPortalUndauntedEffect(new MageObjectReference(card.getMainCard(), game)), source);
            }
        }
        cards.retainZone(Zone.LIBRARY, game);
        controller.putCardsOnBottomOfLibrary(cards, game, source, true);
        return true;
    }
}

class DurnanOfTheYawningPortalUndauntedEffect extends ContinuousEffectImpl {

    private final MageObjectReference exiled;

    DurnanOfTheYawningPortalUndauntedEffect(MageObjectReference exiled) {
        super(Duration.Custom, Layer.AbilityAddingRemovingEffects_6, SubLayer.NA, Outcome.AddAbility);
        this.exiled = exiled;
    }

    private DurnanOfTheYawningPortalUndauntedEffect(final DurnanOfTheYawningPortalUndauntedEffect effect) {
        super(effect);
        this.exiled = effect.exiled;
    }

    @Override
    public DurnanOfTheYawningPortalUndauntedEffect copy() {
        return new DurnanOfTheYawningPortalUndauntedEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Card card = game.getCard(exiled.getSourceId());
        int moves = card == null ? 2 : card.getZoneChangeCounter(game) - exiled.getZoneChangeCounter();
        if (moves > 1 || moves == 1 && game.getState().getZone(card.getId()) != Zone.STACK) {
            discard();
            return false;
        }
        for (UUID partId : CardUtil.getObjectParts(card)) {
            Card part = game.getCard(partId);
            if (part != null) {
                game.getState().addOtherAbility(part, new UndauntedAbility());
            }
        }
        return true;
    }
}
