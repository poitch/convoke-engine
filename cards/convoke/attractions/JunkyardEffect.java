package convoke.attractions;

import mage.abilities.Ability;
import mage.abilities.effects.ReplacementEffectImpl;
import mage.cards.Card;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.events.ZoneChangeEvent;

/**
 * Rule 718: an Attraction card that would be put anywhere but onto the battlefield, into exile or into the
 * command zone is put into its owner's junkyard instead, which is a pile in the command zone.
 */
class JunkyardEffect extends ReplacementEffectImpl {

    JunkyardEffect() {
        super(Duration.EndOfGame, Outcome.Neutral);
        staticText = "put it into its owner's junkyard";
    }

    private JunkyardEffect(final JunkyardEffect effect) {
        super(effect);
    }

    @Override
    public JunkyardEffect copy() {
        return new JunkyardEffect(this);
    }

    @Override
    public boolean checksEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.ZONE_CHANGE;
    }

    @Override
    public boolean applies(GameEvent event, Ability source, Game game) {
        Zone to = ((ZoneChangeEvent) event).getToZone();
        if (to != Zone.GRAVEYARD && to != Zone.HAND && to != Zone.LIBRARY) {
            return false;
        }
        // By the card, so that a copy of an Attraction dies like anything else.
        Card card = game.getCard(event.getTargetId());
        return card instanceof Attraction && card.isOwnedBy(source.getControllerId());
    }

    @Override
    public boolean replaceEvent(GameEvent event, Ability source, Game game) {
        ((ZoneChangeEvent) event).setToZone(Zone.COMMAND);
        return false;
    }
}
