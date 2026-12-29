// JUD 98 RARE Shaman's Trance
package convoke.cards;

import convoke.rules.Lent;
import java.util.HashSet;
import java.util.Set;
import java.util.UUID;
import mage.ApprovingObject;
import mage.abilities.Ability;
import mage.abilities.effects.AsThoughEffectImpl;
import mage.abilities.effects.ContinuousRuleModifyingEffectImpl;
import mage.cards.Card;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.AsThoughEffectType;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.players.Player;

public final class ShamansTrance extends CardImpl {

    public ShamansTrance(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.INSTANT}, "{2}{R}");

        // Other players can't play lands or cast spells from their graveyards this turn. You may play lands and cast spells from other players' graveyards this turn as though those cards were in your graveyard.
        this.getSpellAbility().addEffect(new ShamansTranceRestrictionEffect());
        this.getSpellAbility().addEffect(new ShamansTranceEffect());
    }

    private ShamansTrance(final ShamansTrance card) {
        super(card);
    }

    @Override
    public ShamansTrance copy() {
        return new ShamansTrance(this);
    }
}

class ShamansTranceRestrictionEffect extends ContinuousRuleModifyingEffectImpl {

    ShamansTranceRestrictionEffect() {
        super(Duration.EndOfTurn, Outcome.Detriment);
        staticText = "Other players can't play lands or cast spells from their graveyards this turn";
    }

    private ShamansTranceRestrictionEffect(final ShamansTranceRestrictionEffect effect) {
        super(effect);
    }

    @Override
    public ShamansTranceRestrictionEffect copy() {
        return new ShamansTranceRestrictionEffect(this);
    }

    @Override
    public boolean checksEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.PLAY_LAND || event.getType() == GameEvent.EventType.CAST_SPELL;
    }

    @Override
    public boolean applies(GameEvent event, Ability source, Game game) {
        boolean land = event.getType() == GameEvent.EventType.PLAY_LAND;
        Card card = game.getCard(land ? event.getTargetId() : event.getSourceId());
        if (card == null || source.isControlledBy(event.getPlayerId()) || !card.isOwnedBy(event.getPlayerId())) {
            return false;
        }
        Zone zone = land || event.getZone() == null ? game.getState().getZone(card.getMainCard().getId()) : event.getZone();
        return zone == Zone.GRAVEYARD;
    }
}

/**
 * It lets nobody cast anything by itself. What a card or a permanent allows for one's own graveyard, it allows for the
 * others, so this asks about the card as though it were its controller's.
 */
class ShamansTranceEffect extends AsThoughEffectImpl implements Lent.PassesOn {

    private final Set<ApprovingObject> approving = new HashSet<>();

    ShamansTranceEffect() {
        super(AsThoughEffectType.PLAY_FROM_NOT_OWN_HAND_ZONE, Duration.EndOfTurn, Outcome.Benefit);
        staticText = "You may play lands and cast spells from other players' graveyards this turn as though those cards were in your graveyard";
    }

    private ShamansTranceEffect(final ShamansTranceEffect effect) {
        super(effect);
    }

    @Override
    public ShamansTranceEffect copy() {
        return new ShamansTranceEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        return true;
    }

    @Override
    public boolean applies(UUID objectId, Ability source, UUID affectedControllerId, Game game) {
        return false;
    }

    @Override
    public boolean applies(UUID objectId, Ability affectedAbility, Ability source, Game game, UUID playerId) {
        Card card = game.getCard(objectId);
        Player player = game.getPlayer(playerId);
        if (card == null || player == null || !source.isControlledBy(playerId) || card.isOwnedBy(playerId)
                || game.getState().getZone(card.getMainCard().getId()) != Zone.GRAVEYARD) {
            return false;
        }
        approving.clear();
        // Flashback and the like
        Card main = card.getMainCard();
        if (affectedAbility.getZone() == Zone.GRAVEYARD || Lent.is(main.getId(), game)) {
            return true;
        }
        UUID ownerId = main.getOwnerId();
        // "You may cast this card from your graveyard"
        for (AsThoughEffectType type : new AsThoughEffectType[]{AsThoughEffectType.PLAY_FROM_NOT_OWN_HAND_ZONE, AsThoughEffectType.CAST_FROM_NOT_OWN_HAND_ZONE}) {
            for (ApprovingObject own : game.getContinuousEffects().asThough(objectId, type, affectedAbility, ownerId, game)) {
                UUID approvingId = own.getApprovingAbility().getSourceId();
                if (approvingId.equals(objectId) || approvingId.equals(main.getId())) {
                    approving.add(own);
                }
            }
        }
        // "You may play lands from your graveyard"
        main.setOwnerId(playerId);
        player.getGraveyard().add(main.getId());
        try {
            for (AsThoughEffectType type : new AsThoughEffectType[]{AsThoughEffectType.PLAY_FROM_NOT_OWN_HAND_ZONE, AsThoughEffectType.CAST_FROM_NOT_OWN_HAND_ZONE}) {
                approving.addAll(game.getContinuousEffects().asThough(objectId, type, affectedAbility, playerId, game));
            }
        } finally {
            player.getGraveyard().remove(main.getId());
            main.setOwnerId(ownerId);
        }
        return !approving.isEmpty();
    }

    @Override
    public Set<ApprovingObject> approving() {
        return approving;
    }
}
