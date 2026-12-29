// UNF 89 UNCOMMON Scampire
package convoke.cards;

import convoke.stickers.StickeredPredicate;
import convoke.stickers.Stickers;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.ActivateAsSorceryActivatedAbility;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.common.delayed.AtTheBeginOfNextEndStepDelayedTriggeredAbility;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.effects.Effect;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.ExileTargetEffect;
import mage.abilities.effects.common.continuous.GainAbilityTargetEffect;
import mage.abilities.effects.common.counter.GetTicketCountersControllerEffect;
import mage.abilities.keyword.HasteAbility;
import mage.cards.Card;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.Zone;
import mage.filter.FilterCard;
import mage.filter.StaticFilters;
import mage.filter.common.FilterCreatureCard;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.target.TargetCard;
import mage.target.common.TargetCardInYourGraveyard;
import mage.target.targetpointer.FixedTarget;
import mage.util.CardUtil;

public final class Scampire extends CardImpl implements UsesStickers {

    private static final FilterCard filter = new FilterCreatureCard("creature card with a sticker on it from your graveyard");

    static {
        filter.add(new StickeredPredicate(null));
    }

    public Scampire(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{B}");
        this.subtype.add(SubType.VAMPIRE);
        this.subtype.add(SubType.EMPLOYEE);
        this.power = new MageInt(1);
        this.toughness = new MageInt(3);

        // When Scampire enters, you get {TK}, then you may put a sticker on a creature card in your graveyard.
        Ability ability = new EntersBattlefieldTriggeredAbility(new GetTicketCountersControllerEffect(1));
        ability.addEffect(new ScampireStickerEffect());
        this.addAbility(ability);

        // {3}{B}: Return target creature card with a sticker on it from your graveyard to the battlefield. That creature gains haste. Exile it at the beginning of the next end step. Activate only as a sorcery.
        ability = new ActivateAsSorceryActivatedAbility(new ScampireReturnEffect(), new ManaCostsImpl<>("{3}{B}"));
        ability.addTarget(new TargetCardInYourGraveyard(filter));
        this.addAbility(ability);
    }

    private Scampire(final Scampire card) {
        super(card);
    }

    @Override
    public Scampire copy() {
        return new Scampire(this);
    }
}

class ScampireStickerEffect extends OneShotEffect {

    ScampireStickerEffect() {
        super(Outcome.Benefit);
        staticText = ", then you may put a sticker on a creature card in your graveyard";
    }

    private ScampireStickerEffect(final ScampireStickerEffect effect) {
        super(effect);
    }

    @Override
    public ScampireStickerEffect copy() {
        return new ScampireStickerEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        TargetCard target = new TargetCardInYourGraveyard(0, 1, StaticFilters.FILTER_CARD_CREATURE_YOUR_GRAVEYARD, true);
        if (player != null && target.canChoose(player.getId(), source, game)) {
            player.choose(outcome, target, source, game);
            Stickers.mayPut(null, game.getCard(target.getFirstTarget()), source, game);
        }
        return true;
    }
}

class ScampireReturnEffect extends OneShotEffect {

    ScampireReturnEffect() {
        super(Outcome.PutCreatureInPlay);
        staticText = "return target creature card with a sticker on it from your graveyard to the battlefield. "
                + "That creature gains haste. Exile it at the beginning of the next end step";
    }

    private ScampireReturnEffect(final ScampireReturnEffect effect) {
        super(effect);
    }

    @Override
    public ScampireReturnEffect copy() {
        return new ScampireReturnEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        Card card = game.getCard(getTargetPointer().getFirst(game, source));
        if (player == null || card == null || !player.moveCards(card, Zone.BATTLEFIELD, source, game)) {
            return false;
        }
        Permanent creature = CardUtil.getPermanentFromCardPutToBattlefield(card, game);
        if (creature == null) {
            return true;
        }
        game.addEffect(new GainAbilityTargetEffect(HasteAbility.getInstance(), Duration.Custom)
                .setTargetPointer(new FixedTarget(creature, game)), source);
        Effect exile = new ExileTargetEffect("exile it").setTargetPointer(new FixedTarget(creature, game));
        game.addDelayedTriggeredAbility(new AtTheBeginOfNextEndStepDelayedTriggeredAbility(exile), source);
        return true;
    }
}
