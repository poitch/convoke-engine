// UNF 78 UNCOMMON Last Voyage of the _____
package convoke.cards;

import convoke.stickers.NameStickersCount;
import convoke.stickers.StickerKind;
import convoke.stickers.Stickers;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.common.LeavesBattlefieldTriggeredAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.dynamicvalue.MultipliedValue;
import mage.abilities.dynamicvalue.common.StaticValue;
import mage.abilities.effects.ContinuousEffectImpl;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.continuous.BoostEnchantedEffect;
import mage.abilities.keyword.EnchantAbility;
import mage.cards.Card;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.DependencyType;
import mage.constants.Duration;
import mage.constants.Layer;
import mage.constants.Outcome;
import mage.constants.SubLayer;
import mage.constants.SubType;
import mage.constants.Zone;
import mage.filter.StaticFilters;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.target.TargetCard;
import mage.target.common.TargetCardInYourGraveyard;
import mage.target.common.TargetCreaturePermanent;
import mage.util.CardUtil;

public final class LastVoyageOfTheBlank extends CardImpl implements UsesStickers {

    public LastVoyageOfTheBlank(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ENCHANTMENT}, "{3}{B}");

        // When this enchantment enters, you may put a name sticker on it, then it becomes an Aura with enchant creature. Return a creature card from your graveyard to the battlefield and attach this Aura to it.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new LastVoyageOfTheBlankEffect()));

        // Enchanted creature gets +2/+0 for each name sticker on this Aura with seven or fewer letters.
        this.addAbility(new SimpleStaticAbility(new BoostEnchantedEffect(
                new MultipliedValue(NameStickersCount.SEVEN_LETTERS_OR_FEWER, 2), StaticValue.get(0)
        ).setText("enchanted creature gets +2/+0 for each name sticker on this Aura with seven or fewer letters")));

        // When this Aura leaves the battlefield, sacrifice enchanted creature.
        this.addAbility(new LeavesBattlefieldTriggeredAbility(new LastVoyageOfTheBlankSacrificeEffect()));
    }

    private LastVoyageOfTheBlank(final LastVoyageOfTheBlank card) {
        super(card);
    }

    @Override
    public LastVoyageOfTheBlank copy() {
        return new LastVoyageOfTheBlank(this);
    }
}

class LastVoyageOfTheBlankEffect extends OneShotEffect {

    LastVoyageOfTheBlankEffect() {
        super(Outcome.PutCreatureInPlay);
        staticText = "you may put a name sticker on it, then it becomes an Aura with enchant creature. "
                + "Return a creature card from your graveyard to the battlefield and attach this Aura to it";
    }

    private LastVoyageOfTheBlankEffect(final LastVoyageOfTheBlankEffect effect) {
        super(effect);
    }

    @Override
    public LastVoyageOfTheBlankEffect copy() {
        return new LastVoyageOfTheBlankEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        if (player == null) {
            return false;
        }
        Permanent aura = source.getSourcePermanentIfItStillExists(game);
        if (aura != null) {
            Stickers.mayPut(StickerKind.NAME, aura, source, game);
            game.addEffect(new LastVoyageOfTheBlankAuraEffect(), source);
            game.processAction();
        }
        TargetCard target = new TargetCardInYourGraveyard(1, 1, StaticFilters.FILTER_CARD_CREATURE_YOUR_GRAVEYARD, true);
        if (!target.canChoose(player.getId(), source, game) || !player.choose(outcome, target, source, game)) {
            return true;
        }
        Card card = game.getCard(target.getFirstTarget());
        if (card == null || !player.moveCards(card, Zone.BATTLEFIELD, source, game)) {
            return true;
        }
        game.processAction();
        Permanent creature = CardUtil.getPermanentFromCardPutToBattlefield(card, game);
        aura = source.getSourcePermanentIfItStillExists(game);
        if (creature != null && aura != null) {
            creature.addAttachment(aura.getId(), source, game);
        }
        return true;
    }
}

class LastVoyageOfTheBlankAuraEffect extends ContinuousEffectImpl {

    private final Ability enchant;

    LastVoyageOfTheBlankAuraEffect() {
        super(Duration.Custom, Outcome.Neutral);
        enchant = new EnchantAbility(new TargetCreaturePermanent());
        staticText = "it becomes an Aura with enchant creature";
        dependencyTypes.add(DependencyType.AuraAddingRemoving);
    }

    private LastVoyageOfTheBlankAuraEffect(final LastVoyageOfTheBlankAuraEffect effect) {
        super(effect);
        this.enchant = effect.enchant;
    }

    @Override
    public LastVoyageOfTheBlankAuraEffect copy() {
        return new LastVoyageOfTheBlankAuraEffect(this);
    }

    @Override
    public void init(Ability source, Game game) {
        super.init(source, game);
        affectedObjectList.add(new MageObjectReference(source.getSourceId(), game));
    }

    @Override
    public boolean apply(Layer layer, SubLayer sublayer, Ability source, Game game) {
        Permanent permanent = affectedObjectList.get(0).getPermanent(game);
        if (permanent == null) {
            discard();
            return false;
        }
        if (layer == Layer.TypeChangingEffects_4) {
            permanent.addSubType(game, SubType.AURA);
        } else if (layer == Layer.AbilityAddingRemovingEffects_6) {
            permanent.addAbility(enchant, source.getSourceId(), game);
            permanent.getSpellAbility().getTargets().clear();
            permanent.getSpellAbility().getTargets().add(new TargetCreaturePermanent());
        }
        return true;
    }

    @Override
    public boolean apply(Game game, Ability source) {
        return false;
    }

    @Override
    public boolean hasLayer(Layer layer) {
        return layer == Layer.TypeChangingEffects_4 || layer == Layer.AbilityAddingRemovingEffects_6;
    }
}

class LastVoyageOfTheBlankSacrificeEffect extends OneShotEffect {

    LastVoyageOfTheBlankSacrificeEffect() {
        super(Outcome.Sacrifice);
        staticText = "sacrifice enchanted creature";
    }

    private LastVoyageOfTheBlankSacrificeEffect(final LastVoyageOfTheBlankSacrificeEffect effect) {
        super(effect);
    }

    @Override
    public LastVoyageOfTheBlankSacrificeEffect copy() {
        return new LastVoyageOfTheBlankSacrificeEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Permanent aura = (Permanent) getValue("permanentLeftBattlefield");
        Permanent creature = aura == null || aura.getAttachedTo() == null ? null : game.getPermanent(aura.getAttachedTo());
        // Nobody can sacrifice what somebody else controls.
        return creature != null && creature.isControlledBy(source.getControllerId()) && creature.sacrifice(source, game);
    }
}
