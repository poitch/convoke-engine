package convoke.stickers;

import mage.abilities.Ability;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.condition.common.PermanentsOnTheBattlefieldCondition;
import mage.abilities.decorator.ConditionalContinuousEffect;
import mage.abilities.effects.common.continuous.GainAbilitySourceEffect;
import mage.constants.Duration;
import mage.constants.TargetController;
import mage.filter.FilterPermanent;
import mage.filter.common.FilterControlledPermanent;
import mage.filter.common.FilterCreaturePermanent;
import mage.filter.common.FilterNonlandPermanent;
import mage.filter.predicate.mageobject.AnotherPredicate;

/** Which permanents stickers are put on, or looked for on. */
public final class StickerFilters {

    public static final FilterPermanent NONLAND = new FilterNonlandPermanent("nonland permanent you own");
    public static final FilterPermanent CREATURE = new FilterCreaturePermanent("creature you own");
    private static final FilterPermanent STICKERED = new FilterControlledPermanent("a stickered permanent");

    static {
        NONLAND.add(TargetController.YOU.getOwnerPredicate());
        CREATURE.add(TargetController.YOU.getOwnerPredicate());
        STICKERED.add(new StickeredPredicate(null));
    }

    private StickerFilters() {
    }

    /** Another creature with a sticker of a kind on it. */
    public static FilterPermanent anotherCreature(StickerKind kind) {
        FilterPermanent filter = new FilterCreaturePermanent("another target creature with " + kind.withArticle() + " on it");
        filter.add(AnotherPredicate.instance);
        filter.add(new StickeredPredicate(kind));
        return filter;
    }

    /** This creature has a keyword as long as you control a stickered permanent. */
    public static Ability whileStickered(Ability keyword) {
        return new SimpleStaticAbility(new ConditionalContinuousEffect(
                new GainAbilitySourceEffect(keyword, Duration.WhileOnBattlefield),
                new PermanentsOnTheBattlefieldCondition(STICKERED),
                "{this} has " + keyword.getRule() + " as long as you control a stickered permanent"));
    }
}
