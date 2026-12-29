// TMP 295 RARE Magnetic Web
package convoke.cards;

import convoke.rules.MagnetAbility;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.common.AttacksAllTriggeredAbility;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.costs.mana.GenericManaCost;
import mage.abilities.effects.RequirementEffect;
import mage.abilities.effects.common.counter.AddCountersTargetEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.SetTargetPointer;
import mage.counters.Counter;
import mage.filter.common.FilterCreaturePermanent;
import mage.filter.predicate.Predicate;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.target.common.TargetCreaturePermanent;

public final class MagneticWeb extends CardImpl {

    private static final FilterCreaturePermanent filter = new FilterCreaturePermanent("creature with a magnet counter on it");

    static {
        filter.add(MagneticWebPredicate.instance);
    }

    public MagneticWeb(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "{2}");

        // If a creature with a magnet counter on it attacks, all creatures with magnet counters on them attack if able.
        this.addAbility(new MagnetAbility());

        // Whenever a creature with a magnet counter on it attacks, all creatures with magnet counters on them block that creature this turn if able.
        this.addAbility(new AttacksAllTriggeredAbility(new MagneticWebEffect(), false, filter, SetTargetPointer.PERMANENT, false));

        // {1}, {T}: Put a magnet counter on target creature.
        Ability ability = new SimpleActivatedAbility(new AddCountersTargetEffect(new Counter("magnet")), new GenericManaCost(1));
        ability.addCost(new TapSourceCost());
        ability.addTarget(new TargetCreaturePermanent());
        this.addAbility(ability);
    }

    private MagneticWeb(final MagneticWeb card) {
        super(card);
    }

    @Override
    public MagneticWeb copy() {
        return new MagneticWeb(this);
    }
}

enum MagneticWebPredicate implements Predicate<Permanent> {
    instance;

    @Override
    public boolean apply(Permanent input, Game game) {
        return MagnetAbility.magnetic(input, game);
    }

    @Override
    public String toString() {
        return "With a magnet counter";
    }
}

class MagneticWebEffect extends RequirementEffect {

    MagneticWebEffect() {
        super(Duration.EndOfTurn);
        staticText = "all creatures with magnet counters on them block that creature this turn if able";
    }

    private MagneticWebEffect(final MagneticWebEffect effect) {
        super(effect);
    }

    @Override
    public MagneticWebEffect copy() {
        return new MagneticWebEffect(this);
    }

    @Override
    public boolean applies(Permanent permanent, Ability source, Game game) {
        UUID attackerId = getTargetPointer().getFirst(game, source);
        return attackerId != null && !permanent.getId().equals(attackerId)
                && MagnetAbility.magnetic(permanent, game) && permanent.canBlock(attackerId, game);
    }

    @Override
    public boolean mustAttack(Game game) {
        return false;
    }

    @Override
    public boolean mustBlock(Game game) {
        return true;
    }

    @Override
    public UUID mustBlockAttacker(Ability source, Game game) {
        return getTargetPointer().getFirst(game, source);
    }
}
