// SLD 1753 MYTHIC Deadpool, Trading Card
// SLD 7127 MYTHIC Deadpool, Trading Card
// SLD 7129 MYTHIC Deadpool, Trading Card
package convoke.cards;

import convoke.rules.Entering;
import convoke.rules.ExchangeTextEffect;
import java.util.UUID;
import mage.MageInt;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.common.AsEntersBattlefieldAbility;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.common.SacrificeSourceCost;
import mage.abilities.costs.mana.GenericManaCost;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.LoseLifeSourceControllerEffect;
import mage.abilities.triggers.BeginningOfUpkeepTriggeredAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.SuperType;
import mage.filter.FilterPermanent;
import mage.filter.common.FilterCreaturePermanent;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.target.TargetPermanent;

public final class DeadpoolTradingCard extends CardImpl {

    public DeadpoolTradingCard(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{B}{R}");
        this.supertype.add(SuperType.LEGENDARY);
        this.subtype.add(SubType.MUTANT);
        this.subtype.add(SubType.MERCENARY);
        this.subtype.add(SubType.HERO);
        this.power = new MageInt(5);
        this.toughness = new MageInt(3);

        // As Deadpool enters, you may exchange his text box and another creature's.
        this.addAbility(new AsEntersBattlefieldAbility(new DeadpoolTradingCardEffect()));

        // At the beginning of your upkeep, you lose 3 life.
        this.addAbility(new BeginningOfUpkeepTriggeredAbility(new LoseLifeSourceControllerEffect(3)));

        // {3}, Sacrifice this creature: Each other player draws a card.
        Ability ability = new SimpleActivatedAbility(new DeadpoolTradingCardDrawEffect(), new GenericManaCost(3));
        ability.addCost(new SacrificeSourceCost());
        this.addAbility(ability);
    }

    private DeadpoolTradingCard(final DeadpoolTradingCard card) {
        super(card);
    }

    @Override
    public DeadpoolTradingCard copy() {
        return new DeadpoolTradingCard(this);
    }
}

class DeadpoolTradingCardEffect extends OneShotEffect {

    private static final FilterPermanent filter = new FilterCreaturePermanent("creature to exchange text boxes with");

    DeadpoolTradingCardEffect() {
        super(Outcome.Benefit);
        staticText = "you may exchange his text box and another creature's";
    }

    private DeadpoolTradingCardEffect(final DeadpoolTradingCardEffect effect) {
        super(effect);
    }

    @Override
    public DeadpoolTradingCardEffect copy() {
        return new DeadpoolTradingCardEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Permanent deadpool = game.getPermanentEntering(source.getSourceId());
        Player controller = game.getPlayer(source.getControllerId());
        if (deadpool == null || controller == null) {
            return false;
        }
        TargetPermanent target = new TargetPermanent(0, 1, filter, true);
        controller.choose(outcome, target, source, game);
        Permanent other = game.getPermanent(target.getFirstTarget());
        if (other == null) {
            return false;
        }
        game.addEffect(new ExchangeTextEffect(
                Duration.Custom, new MageObjectReference(deadpool, game, Entering.moves(deadpool, game)), new MageObjectReference(other, game)
        ), source);
        return true;
    }
}

class DeadpoolTradingCardDrawEffect extends OneShotEffect {

    DeadpoolTradingCardDrawEffect() {
        super(Outcome.Detriment);
        staticText = "each other player draws a card";
    }

    private DeadpoolTradingCardDrawEffect(final DeadpoolTradingCardDrawEffect effect) {
        super(effect);
    }

    @Override
    public DeadpoolTradingCardDrawEffect copy() {
        return new DeadpoolTradingCardDrawEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        for (UUID playerId : game.getState().getPlayersInRange(source.getControllerId(), game, true)) {
            Player player = game.getPlayer(playerId);
            if (player != null && !playerId.equals(source.getControllerId())) {
                player.drawCards(1, source, game);
            }
        }
        return true;
    }
}
