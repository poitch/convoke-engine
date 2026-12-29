// WHO 102 RARE The Foretold Soldier
// WHO 395 RARE The Foretold Soldier
// WHO 707 RARE The Foretold Soldier
// WHO 986 RARE The Foretold Soldier
package convoke.cards;

import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.DealsDamageSourceTriggeredAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.combat.CantBeBlockedByMoreThanOneSourceEffect;
import mage.abilities.effects.common.combat.MustBeBlockedByAtLeastOneSourceEffect;
import mage.abilities.keyword.ForetellAbility;
import mage.cards.Card;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;

public final class TheForetoldSoldier extends CardImpl {

    public TheForetoldSoldier(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{G}{G}");
        this.subtype.add(SubType.ALIEN);
        this.subtype.add(SubType.ZOMBIE);
        this.subtype.add(SubType.SOLDIER);
        this.power = new MageInt(6);
        this.toughness = new MageInt(6);

        // This creature must be blocked if able.
        this.addAbility(new SimpleStaticAbility(new MustBeBlockedByAtLeastOneSourceEffect(Duration.WhileOnBattlefield)));

        // This creature can't be blocked by more than one creature.
        this.addAbility(new SimpleStaticAbility(new CantBeBlockedByMoreThanOneSourceEffect()));

        // Whenever this creature deals damage, exile it face down. It becomes foretold.
        this.addAbility(new DealsDamageSourceTriggeredAbility(new TheForetoldSoldierEffect()));

        // Foretell {1}{G}
        this.addAbility(new ForetellAbility(this, "{1}{G}"));
    }

    private TheForetoldSoldier(final TheForetoldSoldier card) {
        super(card);
    }

    @Override
    public TheForetoldSoldier copy() {
        return new TheForetoldSoldier(this);
    }
}

class TheForetoldSoldierEffect extends OneShotEffect {

    TheForetoldSoldierEffect() {
        super(Outcome.Benefit);
        staticText = "exile it face down. It becomes foretold";
    }

    private TheForetoldSoldierEffect(final TheForetoldSoldierEffect effect) {
        super(effect);
    }

    @Override
    public TheForetoldSoldierEffect copy() {
        return new TheForetoldSoldierEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player controller = game.getPlayer(source.getControllerId());
        Permanent permanent = source.getSourcePermanentIfItStillExists(game);
        if (controller == null || permanent == null) {
            return false;
        }
        Card card = game.getCard(permanent.getId());
        if (card == null || !card.getAbilities(game).containsClass(ForetellAbility.class)) {
            // A copy of it. What is on that card has no foretell cost, so it could not be cast.
            controller.moveCards(permanent, Zone.EXILED, source, game);
            if (card != null && game.getState().getZone(card.getId()) == Zone.EXILED) {
                card.setFaceDown(true, game);
            }
            return true;
        }
        ForetellAbility.doExileBecomesForetold(card, game, source, 0);
        // It has a foretell cost of its own, which another card that was a copy of the Soldier need not share.
        for (Ability ability : card.getAbilities(game)) {
            if (ability instanceof ForetellAbility) {
                String rule = ability.getRule();
                String cost = rule.substring("Foretell ".length(), rule.indexOf(" <i>"));
                game.getState().setValue(card.getMainCard().getId().toString() + "Foretell Cost", new ManaCostsImpl<>(cost));
            }
        }
        return true;
    }
}
