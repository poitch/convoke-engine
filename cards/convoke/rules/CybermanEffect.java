package convoke.rules;

import java.util.Set;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.effects.ContinuousEffectImpl;
import mage.abilities.effects.common.continuous.BecomesFaceDownCreatureEffect;
import mage.cards.Card;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Layer;
import mage.constants.Outcome;
import mage.constants.SubLayer;
import mage.constants.SubType;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;

/** A face-down permanent that is a 2/2 Cyberman artifact creature. */
public class CybermanEffect extends ContinuousEffectImpl {

    private CybermanEffect(MageObjectReference creature) {
        super(Duration.Custom, Layer.CopyEffects_1, SubLayer.FaceDownEffects_1b, Outcome.Neutral);
        affectedObjectList.add(creature);
    }

    private CybermanEffect(final CybermanEffect effect) {
        super(effect);
    }

    @Override
    public CybermanEffect copy() {
        return new CybermanEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        MageObjectReference creature = affectedObjectList.get(0);
        Permanent permanent = creature.getPermanent(game);
        if (permanent == null) {
            // It may still be on its way.
            if (game.getState().getZoneChangeCounter(creature.getSourceId()) > creature.getZoneChangeCounter()) {
                discard();
            }
            return false;
        }
        if (!permanent.isFaceDown(game)) {
            discard();
            return false;
        }
        BecomesFaceDownCreatureEffect.makeFaceDownObject(
                game, source.getSourceId(), permanent, BecomesFaceDownCreatureEffect.FaceDownType.MANUAL, null
        );
        permanent.addCardType(game, CardType.ARTIFACT);
        permanent.addSubType(game, SubType.CYBERMAN);
        return true;
    }

    /** Turns a creature face down, unless it cannot be. */
    public static boolean convert(Permanent permanent, Ability source, Game game) {
        if (!permanent.turnFaceDown(source, game, source.getControllerId())) {
            return false;
        }
        game.addEffect(new CybermanEffect(new MageObjectReference(permanent, game)), source);
        return true;
    }

    /** Puts cards onto the battlefield face down, under the control of the one who does it. */
    public static void enter(Player player, Set<Card> cards, boolean tapped, Ability source, Game game) {
        if (cards.isEmpty()) {
            return;
        }
        for (Card card : cards) {
            Card side = BecomesFaceDownCreatureEffect.findDefaultCardSideForFaceDown(game, card);
            game.addEffect(new CybermanEffect(new MageObjectReference(
                    side.getId(), side.getZoneChangeCounter(game) + 1, game
            )), source);
        }
        player.moveCards(cards, Zone.BATTLEFIELD, source, game, tapped, true, false, null);
    }
}
