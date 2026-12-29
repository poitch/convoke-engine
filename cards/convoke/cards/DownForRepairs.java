// UNF 359 COMMON Down for Repairs
// UNF 73 COMMON Down for Repairs
package convoke.cards;

import convoke.attractions.AttractionFilters;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.common.DestroyTargetEffect;
import mage.abilities.effects.common.discard.DiscardCardYouChooseTargetEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.filter.StaticFilters;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.target.TargetPermanent;
import mage.target.common.TargetOpponent;
import mage.target.targetpointer.SecondTargetPointer;

public final class DownForRepairs extends CardImpl {

    public DownForRepairs(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.SORCERY}, "{2}{B}");

        // Target opponent reveals their hand. You choose a nonland card from it. That player discards that card.
        this.getSpellAbility().addEffect(new DiscardCardYouChooseTargetEffect(StaticFilters.FILTER_CARD_NON_LAND));
        this.getSpellAbility().addTarget(new TargetOpponent());

        // Destroy up to one target Attraction that player controls.
        this.getSpellAbility().addEffect(new DestroyTargetEffect("destroy up to one target Attraction that player controls. <i>(It's put into their junkyard.)</i>")
                .setTargetPointer(new SecondTargetPointer()));
        this.getSpellAbility().addTarget(new DownForRepairsTarget());
    }

    private DownForRepairs(final DownForRepairs card) {
        super(card);
    }

    @Override
    public DownForRepairs copy() {
        return new DownForRepairs(this);
    }
}

/** An Attraction of the player who is the first target. */
class DownForRepairsTarget extends TargetPermanent {

    /** Who that is. It is still that player's Attraction when the player is no legal target any more. */
    private UUID opponentId = null;

    DownForRepairsTarget() {
        super(0, 1, AttractionFilters.ANY, false);
        withTargetName("up to one target Attraction that player controls");
    }

    private DownForRepairsTarget(final DownForRepairsTarget target) {
        super(target);
        this.opponentId = target.opponentId;
    }

    @Override
    public DownForRepairsTarget copy() {
        return new DownForRepairsTarget(this);
    }

    @Override
    public boolean canTarget(UUID playerId, UUID id, Ability source, Game game) {
        if (source != null && source.getFirstTarget() != null) {
            opponentId = source.getFirstTarget();
        }
        Permanent permanent = game.getPermanent(id);
        return permanent != null && permanent.isControlledBy(opponentId) && super.canTarget(playerId, id, source, game);
    }
}
