// UNF 138 UNCOMMON Fight the _____ Fight
package convoke.cards;

import convoke.stickers.NameItEffect;
import convoke.stickers.NameStickersCount;
import convoke.stickers.Sticker;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.common.delayed.ReflexiveTriggeredAbility;
import mage.abilities.dynamicvalue.MultipliedValue;
import mage.abilities.dynamicvalue.common.StaticValue;
import mage.abilities.effects.common.AttachEffect;
import mage.abilities.effects.common.FightEnchantedTargetEffect;
import mage.abilities.effects.common.continuous.BoostEnchantedEffect;
import mage.abilities.keyword.EnchantAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.filter.StaticFilters;
import mage.game.Game;
import mage.target.TargetPermanent;
import mage.target.common.TargetControlledCreaturePermanent;

public final class FightTheBlankFight extends CardImpl implements UsesStickers {

    public FightTheBlankFight(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ENCHANTMENT}, "{1}{G}");
        this.subtype.add(SubType.AURA);

        // Enchant creature you control
        TargetPermanent auraTarget = new TargetControlledCreaturePermanent();
        this.getSpellAbility().addTarget(auraTarget);
        this.getSpellAbility().addEffect(new AttachEffect(Outcome.BoostCreature));
        this.addAbility(new EnchantAbility(auraTarget));

        this.addAbility(new EntersBattlefieldTriggeredAbility(new FightTheBlankFightEffect()));

        // Enchanted creature gets +0/+2 for each name sticker on this Aura with eight or more letters.
        this.addAbility(new SimpleStaticAbility(new BoostEnchantedEffect(
                StaticValue.get(0), new MultipliedValue(NameStickersCount.EIGHT_LETTERS_OR_MORE, 2)
        ).setText("enchanted creature gets +0/+2 for each name sticker on this Aura with eight or more letters")));
    }

    private FightTheBlankFight(final FightTheBlankFight card) {
        super(card);
    }

    @Override
    public FightTheBlankFight copy() {
        return new FightTheBlankFight(this);
    }
}

class FightTheBlankFightEffect extends NameItEffect {

    FightTheBlankFightEffect() {
        super(Outcome.Benefit, ". When you do, enchanted creature fights up to one target creature you don't control");
    }

    private FightTheBlankFightEffect(final FightTheBlankFightEffect effect) {
        super(effect);
    }

    @Override
    public FightTheBlankFightEffect copy() {
        return new FightTheBlankFightEffect(this);
    }

    @Override
    protected void named(Sticker sticker, Game game, Ability source) {
        ReflexiveTriggeredAbility ability = new ReflexiveTriggeredAbility(new FightEnchantedTargetEffect(), false);
        ability.addTarget(new TargetPermanent(0, 1, StaticFilters.FILTER_CREATURE_YOU_DONT_CONTROL));
        game.fireReflexiveTriggeredAbility(ability, source);
    }
}
