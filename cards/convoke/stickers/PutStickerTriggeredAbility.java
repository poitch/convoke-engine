package convoke.stickers;

import mage.abilities.TriggeredAbilityImpl;
import mage.abilities.effects.Effect;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.permanent.Permanent;
import mage.target.targetpointer.FixedTarget;

/** Whenever you put a sticker on something. Its effects are told the kind and the thing. */
public class PutStickerTriggeredAbility extends TriggeredAbilityImpl {

    public enum On {
        ANYTHING, CREATURE, SOURCE
    }

    private final StickerKind kind;
    private final On on;

    /** @param kind null for any sticker */
    public PutStickerTriggeredAbility(Zone zone, Effect effect, boolean optional, StickerKind kind, On on) {
        super(zone, effect, optional);
        this.kind = kind;
        this.on = on;
        String what = kind == null ? "a sticker" : kind.withArticle();
        switch (on) {
            case CREATURE:
                setTriggerPhrase("Whenever you put " + what + " on a creature, ");
                break;
            case SOURCE:
                setTriggerPhrase("Whenever you put " + what + " on {this}, ");
                break;
            default:
                setTriggerPhrase("Whenever you place " + what + ", ");
        }
    }

    private PutStickerTriggeredAbility(final PutStickerTriggeredAbility ability) {
        super(ability);
        this.kind = ability.kind;
        this.on = ability.on;
    }

    @Override
    public PutStickerTriggeredAbility copy() {
        return new PutStickerTriggeredAbility(this);
    }

    @Override
    public boolean checkEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.CUSTOM_EVENT;
    }

    @Override
    public boolean checkTrigger(GameEvent event, Game game) {
        String data = event.getData();
        if (data == null || !data.startsWith(Stickers.EVENT) || !isControlledBy(event.getPlayerId())) {
            return false;
        }
        StickerKind put = StickerKind.valueOf(data.substring(Stickers.EVENT.length()));
        if (kind != null && kind != put) {
            return false;
        }
        if (on == On.SOURCE && !event.getTargetId().equals(getSourceId())) {
            return false;
        }
        if (on == On.CREATURE) {
            Permanent permanent = game.getPermanent(event.getTargetId());
            if (permanent == null || !permanent.isCreature(game)) {
                return false;
            }
            getEffects().setTargetPointer(new FixedTarget(permanent, game));
        }
        getEffects().setValue("sticker", put);
        return true;
    }
}
