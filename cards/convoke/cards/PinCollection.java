// UNF 23 UNCOMMON Pin Collection
package convoke.cards;

import convoke.stickers.AbilityStickers;
import convoke.stickers.Sticker;
import convoke.stickers.StickerKind;
import convoke.stickers.Stickers;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.dynamicvalue.common.GetXValue;
import mage.abilities.effects.ContinuousEffectImpl;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.continuous.BoostEquippedEffect;
import mage.abilities.keyword.EquipAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Layer;
import mage.constants.Outcome;
import mage.constants.SubLayer;
import mage.constants.SubType;
import mage.game.Game;
import mage.game.permanent.Permanent;

public final class PinCollection extends CardImpl implements UsesStickers {

    public PinCollection(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "{X}{W}");
        this.subtype.add(SubType.EQUIPMENT);

        // When this Equipment enters, you may put an ability sticker with ticket cost X or less on it without paying that sticker's ticket cost.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new PinCollectionEffect()));

        // Equipped creature gets +1/+1 and has all abilities of ability stickers on this Equipment.
        Ability ability = new SimpleStaticAbility(new BoostEquippedEffect(1, 1));
        ability.addEffect(new PinCollectionAbilitiesEffect());
        this.addAbility(ability);

        // Equip {2}
        this.addAbility(new EquipAbility(2, false));
    }

    private PinCollection(final PinCollection card) {
        super(card);
    }

    @Override
    public PinCollection copy() {
        return new PinCollection(this);
    }
}

class PinCollectionEffect extends OneShotEffect {

    PinCollectionEffect() {
        super(Outcome.Benefit);
        staticText = "you may put an ability sticker with ticket cost X or less on it without paying that sticker's ticket cost";
    }

    private PinCollectionEffect(final PinCollectionEffect effect) {
        super(effect);
    }

    @Override
    public PinCollectionEffect copy() {
        return new PinCollectionEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Stickers.mayPutFree(StickerKind.ABILITY, GetXValue.instance.calculate(game, source, this),
                source.getSourcePermanentIfItStillExists(game), source, game);
        return true;
    }
}

class PinCollectionAbilitiesEffect extends ContinuousEffectImpl {

    PinCollectionAbilitiesEffect() {
        super(Duration.WhileOnBattlefield, Layer.AbilityAddingRemovingEffects_6, SubLayer.NA, Outcome.AddAbility);
        staticText = "and has all abilities of ability stickers on {this}";
    }

    private PinCollectionAbilitiesEffect(final PinCollectionAbilitiesEffect effect) {
        super(effect);
    }

    @Override
    public PinCollectionAbilitiesEffect copy() {
        return new PinCollectionAbilitiesEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Permanent equipment = game.getPermanent(source.getSourceId());
        Permanent creature = equipment == null || equipment.getAttachedTo() == null
                ? null : game.getPermanent(equipment.getAttachedTo());
        if (creature == null) {
            return false;
        }
        for (Sticker sticker : Stickers.on(equipment.getId(), StickerKind.ABILITY, game)) {
            for (Ability ability : AbilityStickers.of(sticker)) {
                creature.addAbility(ability, source.getSourceId(), game);
            }
        }
        return true;
    }
}
