// CNS 33 RARE Grenzo's Rebuttal
package convoke.cards;

import convoke.rules.OgreToken;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.CreateTokenEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.filter.FilterPermanent;
import mage.filter.predicate.permanent.ControllerIdPredicate;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.target.TargetPermanent;

public final class GrenzosRebuttal extends CardImpl {

    public GrenzosRebuttal(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.SORCERY}, "{4}{R}{R}");

        // Create a 4/4 red Ogre creature token. Starting with you, each player chooses an artifact, a creature, and a land from among the permanents controlled by the player to their left. Destroy each permanent chosen this way.
        this.getSpellAbility().addEffect(new CreateTokenEffect(new OgreToken()));
        this.getSpellAbility().addEffect(new GrenzosRebuttalEffect());
    }

    private GrenzosRebuttal(final GrenzosRebuttal card) {
        super(card);
    }

    @Override
    public GrenzosRebuttal copy() {
        return new GrenzosRebuttal(this);
    }
}

class GrenzosRebuttalEffect extends OneShotEffect {

    GrenzosRebuttalEffect() {
        super(Outcome.DestroyPermanent);
        staticText = "Starting with you, each player chooses an artifact, a creature, and a land from among the permanents controlled by the player to their left. Destroy each permanent chosen this way";
    }

    private GrenzosRebuttalEffect(final GrenzosRebuttalEffect effect) {
        super(effect);
    }

    @Override
    public GrenzosRebuttalEffect copy() {
        return new GrenzosRebuttalEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Set<UUID> chosen = new LinkedHashSet<>();
        List<UUID> players = new ArrayList<>(game.getState().getPlayersInRange(source.getControllerId(), game, true));
        for (int i = 0; i < players.size(); i++) {
            Player player = game.getPlayer(players.get(i));
            Player left = game.getPlayer(players.get((i + 1) % players.size()));
            if (player == null || left == null) {
                continue;
            }
            for (CardType type : new CardType[]{CardType.ARTIFACT, CardType.CREATURE, CardType.LAND}) {
                FilterPermanent filter = new FilterPermanent((type == CardType.ARTIFACT ? "an " : "a ") + type.toString().toLowerCase(Locale.ENGLISH) + " that " + left.getName() + " controls");
                filter.add(type.getPredicate());
                filter.add(new ControllerIdPredicate(left.getId()));
                TargetPermanent target = new TargetPermanent(filter);
                target.withNotTarget(true);
                if (target.canChoose(player.getId(), source, game) && player.choose(outcome, target, source, game) && target.getFirstTarget() != null) {
                    chosen.add(target.getFirstTarget());
                }
            }
        }
        for (UUID permanentId : chosen) {
            Permanent permanent = game.getPermanent(permanentId);
            if (permanent != null) {
                permanent.destroy(source, game, false);
            }
        }
        return true;
    }
}
