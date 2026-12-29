// UNF 178 MYTHIC Space Beleren
// UNF 276 MYTHIC Space Beleren
// UNF 464 MYTHIC Space Beleren
// UNF 527 MYTHIC Space Beleren
package convoke.cards;

import convoke.rules.Sectors;
import convoke.rules.SpaceSculptorAbility;
import convoke.rules.SpaceSculptorWatcher;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.LoyaltyAbility;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.RestrictionEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.SuperType;
import mage.counters.CounterType;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;

public final class SpaceBeleren extends CardImpl {

    public SpaceBeleren(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.PLANESWALKER}, "{2}{W}{U}");
        this.supertype.add(SuperType.LEGENDARY);
        this.subtype.add(SubType.JACE);
        this.setStartingLoyalty(3);

        // Space sculptor
        this.addAbility(new SpaceSculptorAbility(), new SpaceSculptorWatcher());

        // +1: Creatures in each sector can be blocked this turn only by creatures in the same sector.
        this.addAbility(new LoyaltyAbility(new SpaceBelerenBlockEffect(), 1));

        // −1: Put a +1/+1 counter on each creature in the sector of your choice.
        this.addAbility(new LoyaltyAbility(new SpaceBelerenCountersEffect(), -1));

        // −5: Destroy all creatures in the sector of your choice.
        this.addAbility(new LoyaltyAbility(new SpaceBelerenDestroyEffect(), -5));
    }

    private SpaceBeleren(final SpaceBeleren card) {
        super(card);
    }

    @Override
    public SpaceBeleren copy() {
        return new SpaceBeleren(this);
    }
}

class SpaceBelerenBlockEffect extends RestrictionEffect {

    SpaceBelerenBlockEffect() {
        super(Duration.EndOfTurn);
        staticText = "creatures in each sector can be blocked this turn only by creatures in the same sector";
    }

    private SpaceBelerenBlockEffect(final SpaceBelerenBlockEffect effect) {
        super(effect);
    }

    @Override
    public SpaceBelerenBlockEffect copy() {
        return new SpaceBelerenBlockEffect(this);
    }

    @Override
    public boolean applies(Permanent permanent, Ability source, Game game) {
        return Sectors.of(permanent, game) != null;
    }

    @Override
    public boolean canBeBlocked(Permanent attacker, Permanent blocker, Ability source, Game game, boolean canUseChooseDialogs) {
        return Sectors.of(attacker, game).equals(Sectors.of(blocker, game));
    }
}

class SpaceBelerenCountersEffect extends OneShotEffect {

    SpaceBelerenCountersEffect() {
        super(Outcome.BoostCreature);
        staticText = "put a +1/+1 counter on each creature in the sector of your choice";
    }

    private SpaceBelerenCountersEffect(final SpaceBelerenCountersEffect effect) {
        super(effect);
    }

    @Override
    public SpaceBelerenCountersEffect copy() {
        return new SpaceBelerenCountersEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player controller = game.getPlayer(source.getControllerId());
        if (controller == null) {
            return false;
        }
        String sector = Sectors.choose(controller, "Choose a sector to put +1/+1 counters on its creatures", game);
        for (Permanent permanent : Sectors.creatures(sector, game)) {
            permanent.addCounters(CounterType.P1P1.createInstance(), controller.getId(), source, game);
        }
        return true;
    }
}

class SpaceBelerenDestroyEffect extends OneShotEffect {

    SpaceBelerenDestroyEffect() {
        super(Outcome.DestroyPermanent);
        staticText = "destroy all creatures in the sector of your choice";
    }

    private SpaceBelerenDestroyEffect(final SpaceBelerenDestroyEffect effect) {
        super(effect);
    }

    @Override
    public SpaceBelerenDestroyEffect copy() {
        return new SpaceBelerenDestroyEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player controller = game.getPlayer(source.getControllerId());
        if (controller == null) {
            return false;
        }
        String sector = Sectors.choose(controller, "Choose a sector to destroy its creatures", game);
        for (Permanent permanent : Sectors.creatures(sector, game)) {
            permanent.destroy(source, game, false);
        }
        return true;
    }
}
