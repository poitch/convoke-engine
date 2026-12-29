// UNF 146 UNCOMMON Lineprancers
package convoke.cards;

import convoke.stickers.StickerFilters;
import convoke.stickers.StickerKind;
import convoke.stickers.StickeredPredicate;
import convoke.stickers.TicketsAndStickerAbility;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.effects.RequirementEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.SubType;
import mage.filter.FilterPermanent;
import mage.filter.StaticFilters;
import mage.filter.common.FilterControlledCreaturePermanent;
import mage.filter.predicate.mageobject.AnotherPredicate;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.target.TargetPermanent;
import mage.watchers.common.BlockedAttackerWatcher;

public final class Lineprancers extends CardImpl implements UsesStickers {

    private static final FilterPermanent filter = new FilterControlledCreaturePermanent(
            "creature you control with a power and toughness sticker on it other than {this}");

    static {
        filter.add(AnotherPredicate.instance);
        filter.add(new StickeredPredicate(StickerKind.SIZE));
    }

    public Lineprancers(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{1}{G}");
        this.subtype.add(SubType.CENTAUR);
        this.subtype.add(SubType.PERFORMER);
        this.power = new MageInt(2);
        this.toughness = new MageInt(2);

        this.addAbility(new TicketsAndStickerAbility(2, StickerKind.SIZE, StickerFilters.CREATURE));

        // {3}{G}: Target creature you don't control blocks target creature you control with a power and toughness sticker on it other than Lineprancers this turn if able.
        Ability ability = new SimpleActivatedAbility(new LineprancersEffect(), new ManaCostsImpl<>("{3}{G}"));
        ability.addTarget(new TargetPermanent(StaticFilters.FILTER_CREATURE_YOU_DONT_CONTROL));
        ability.addTarget(new TargetPermanent(filter));
        this.addAbility(ability);
    }

    private Lineprancers(final Lineprancers card) {
        super(card);
    }

    @Override
    public Lineprancers copy() {
        return new Lineprancers(this);
    }
}

class LineprancersEffect extends RequirementEffect {

    LineprancersEffect() {
        super(Duration.EndOfTurn);
        staticText = "target creature you don't control blocks target creature you control "
                + "with a power and toughness sticker on it other than {this} this turn if able";
    }

    private LineprancersEffect(final LineprancersEffect effect) {
        super(effect);
    }

    @Override
    public LineprancersEffect copy() {
        return new LineprancersEffect(this);
    }

    @Override
    public boolean applies(Permanent permanent, Ability source, Game game) {
        if (!permanent.getId().equals(source.getTargets().get(0).getFirstTarget())) {
            return false;
        }
        Permanent attacker = game.getPermanent(source.getTargets().get(1).getFirstTarget());
        if (attacker == null || !permanent.canBlock(attacker.getId(), game)) {
            return false;
        }
        BlockedAttackerWatcher watcher = game.getState().getWatcher(BlockedAttackerWatcher.class);
        return watcher == null || !watcher.creatureHasBlockedAttacker(attacker, permanent, game);
    }

    @Override
    public boolean mustAttack(Game game) {
        return false;
    }

    @Override
    public boolean mustBlock(Game game) {
        return true;
    }

    @Override
    public UUID mustBlockAttacker(Ability source, Game game) {
        return source.getTargets().get(1).getFirstTarget();
    }
}
