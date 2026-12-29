// ALL 77 UNCOMMON Primitive Justice
package convoke.cards;

import convoke.rules.MayPayAbility;
import convoke.rules.MayPayCount;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.common.DestroyTargetEffect;
import mage.abilities.effects.common.GainLifeEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.game.Game;
import mage.target.common.TargetArtifactPermanent;
import mage.target.targetadjustment.TargetAdjuster;

public final class PrimitiveJustice extends CardImpl {

    public PrimitiveJustice(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.SORCERY}, "{1}{R}");

        // As an additional cost to cast this spell, you may pay {1}{R} and/or {1}{G} any number of times.
        this.addAbility(new MayPayAbility("As an additional cost to cast this spell, you may pay {1}{R} and/or {1}{G} any number of times.", true, "{1}{R}", "{1}{G}"));

        // Destroy target artifact. For each additional {1}{R} you paid, destroy another target artifact. For each additional {1}{G} you paid, destroy another target artifact, and you gain 1 life.
        this.getSpellAbility().addEffect(new DestroyTargetEffect().setText("Destroy target artifact. For each additional {1}{R} you paid, destroy another target artifact"));
        this.getSpellAbility().addEffect(new GainLifeEffect(new MayPayCount("{1}{G}")).setText("For each additional {1}{G} you paid, destroy another target artifact, and you gain 1 life"));
        this.getSpellAbility().addTarget(new TargetArtifactPermanent());
        this.getSpellAbility().setTargetAdjuster(PrimitiveJusticeAdjuster.instance);
    }

    private PrimitiveJustice(final PrimitiveJustice card) {
        super(card);
    }

    @Override
    public PrimitiveJustice copy() {
        return new PrimitiveJustice(this);
    }
}

enum PrimitiveJusticeAdjuster implements TargetAdjuster {
    instance;

    @Override
    public void adjustTargets(Ability ability, Game game) {
        int more = MayPayAbility.times(game, ability, "{1}{R}") + MayPayAbility.times(game, ability, "{1}{G}");
        ability.getTargets().clear();
        ability.addTarget(new TargetArtifactPermanent(1 + more));
    }
}
