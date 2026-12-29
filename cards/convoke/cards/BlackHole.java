// UNF 353 RARE Black Hole
// UNF 67 RARE Black Hole
package convoke.cards;

import convoke.attractions.Attractions;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.common.DestroyTargetEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.game.Game;
import mage.target.common.TargetCreaturePermanent;
import mage.target.targetadjustment.TargetAdjuster;

public final class BlackHole extends CardImpl {

    public BlackHole(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.SORCERY}, "{3}{B}");

        // Destroy target creature and up to X other target creatures, where X is the number of Attractions you've visited this turn.
        this.getSpellAbility().addEffect(new DestroyTargetEffect("destroy target creature and up to X other target creatures, "
                + "where X is the number of Attractions you've visited this turn"));
        this.getSpellAbility().addTarget(new TargetCreaturePermanent());
        this.getSpellAbility().setTargetAdjuster(BlackHoleAdjuster.instance);
    }

    private BlackHole(final BlackHole card) {
        super(card);
    }

    @Override
    public BlackHole copy() {
        return new BlackHole(this);
    }
}

enum BlackHoleAdjuster implements TargetAdjuster {
    instance;

    @Override
    public void adjustTargets(Ability ability, Game game) {
        // One and up to X others are from one to one more than X, all different.
        ability.getTargets().clear();
        ability.addTarget(new TargetCreaturePermanent(1, 1 + Attractions.visited(ability.getControllerId(), game)));
    }
}
