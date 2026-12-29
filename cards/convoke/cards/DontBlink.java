// WHO 40 UNCOMMON Don't Blink
// WHO 645 UNCOMMON Don't Blink
package convoke.cards;

import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.effects.ReplacementEffectImpl;
import mage.abilities.keyword.CyclingAbility;
import mage.cards.Card;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.events.ZoneChangeEvent;
import mage.game.stack.Spell;
import mage.players.Player;

public final class DontBlink extends CardImpl {

    public DontBlink(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.INSTANT}, "{1}{U}");

        // Until end of turn, if one or more creatures would enter from exile or after being cast from exile, their owners shuffle them into their libraries instead.
        this.getSpellAbility().addEffect(new DontBlinkEffect());

        // Cycling {2}
        this.addAbility(new CyclingAbility(new ManaCostsImpl<>("{2}")));
    }

    private DontBlink(final DontBlink card) {
        super(card);
    }

    @Override
    public DontBlink copy() {
        return new DontBlink(this);
    }
}

class DontBlinkEffect extends ReplacementEffectImpl {

    DontBlinkEffect() {
        super(Duration.EndOfTurn, Outcome.Detriment);
        staticText = "until end of turn, if one or more creatures would enter from exile or after being cast from exile, their owners shuffle them into their libraries instead";
    }

    private DontBlinkEffect(final DontBlinkEffect effect) {
        super(effect);
    }

    @Override
    public DontBlinkEffect copy() {
        return new DontBlinkEffect(this);
    }

    @Override
    public boolean checksEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.ZONE_CHANGE;
    }

    @Override
    public boolean applies(GameEvent event, Ability source, Game game) {
        ZoneChangeEvent move = (ZoneChangeEvent) event;
        Card card = game.getCard(event.getTargetId());
        if (card == null || move.getToZone() != Zone.BATTLEFIELD) {
            return false;
        }
        if (move.getFromZone() == Zone.EXILED) {
            return card.isFaceDown(game) || card.isCreature(game);
        }
        Spell spell = move.getFromZone() == Zone.STACK ? game.getSpellOrLKIStack(event.getTargetId()) : null;
        return spell != null && spell.getFromZone() == Zone.EXILED && spell.isCreature(game);
    }

    @Override
    public boolean replaceEvent(GameEvent event, Ability source, Game game) {
        Card card = game.getCard(event.getTargetId());
        Player owner = card == null ? null : game.getPlayer(card.getOwnerId());
        return owner != null && owner.shuffleCardsToLibrary(card.getMainCard(), game, source);
    }
}
