package convoke.stickers;

import java.util.List;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.ContinuousEffectImpl;
import mage.cards.Card;
import mage.constants.Duration;
import mage.constants.Layer;
import mage.constants.Outcome;
import mage.constants.SubLayer;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.permanent.Permanent;

/** What one sticker does to what it is on, for as long as it is there. */
class StickerEffect extends ContinuousEffectImpl {

    private final Stuck stuck;

    StickerEffect(Stuck stuck) {
        super(Duration.Custom, Outcome.Benefit);
        this.stuck = stuck;
    }

    private StickerEffect(final StickerEffect effect) {
        super(effect);
        this.stuck = effect.stuck;
    }

    @Override
    public StickerEffect copy() {
        return new StickerEffect(this);
    }

    @Override
    public boolean isInactive(Ability source, Game game) {
        return !Stickers.isStuck(stuck.getId(), game);
    }

    @Override
    public boolean apply(Layer layer, SubLayer sublayer, Ability source, Game game) {
        Permanent permanent = Stickers.permanent(stuck.getOn(), game);
        Sticker sticker = stuck.getSticker();
        switch (layer) {
            case TextChangingEffects_3:
                if (permanent != null) {
                    permanent.setName(Stickers.named(permanent.getName(), sticker.getText(), stuck.getBefore()));
                }
                return true;
            case AbilityAddingRemovingEffects_6:
                List<Ability> abilities = AbilityStickers.of(sticker);
                if (permanent != null) {
                    for (Ability ability : abilities) {
                        permanent.addAbility(ability, source.getSourceId(), game);
                    }
                    return true;
                }
                // Rule 123.7: it has the ability wherever everyone can see it.
                Card card = game.getCard(stuck.getOn());
                Zone zone = card == null ? null : game.getState().getZone(card.getId());
                if (zone == Zone.GRAVEYARD || zone == Zone.EXILED || zone == Zone.STACK || zone == Zone.COMMAND) {
                    for (Ability ability : abilities) {
                        game.getState().addOtherAbility(card, ability);
                    }
                }
                return true;
            case PTChangingEffects_7:
                // Rule 123.8: nothing on what is no creature, until it is one.
                if (sublayer == SubLayer.SetPT_7b && permanent != null && permanent.isCreature(game)) {
                    permanent.getPower().setModifiedBaseValue(sticker.getPower());
                    permanent.getToughness().setModifiedBaseValue(sticker.getToughness());
                }
                return true;
            default:
                return false;
        }
    }

    @Override
    public boolean apply(Game game, Ability source) {
        return false;
    }

    @Override
    public boolean hasLayer(Layer layer) {
        switch (stuck.getSticker().getKind()) {
            case NAME:
                return layer == Layer.TextChangingEffects_3;
            case ABILITY:
                return layer == Layer.AbilityAddingRemovingEffects_6;
            case SIZE:
                return layer == Layer.PTChangingEffects_7;
            default:
                return false;
        }
    }
}
