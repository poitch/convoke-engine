// DRK 45 RARE Frankenstein's Monster
package convoke.cards;

import convoke.rules.Computers;
import java.util.Arrays;
import java.util.LinkedHashSet;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.ReplacementEffectImpl;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.cards.Cards;
import mage.cards.CardsImpl;
import mage.choices.Choice;
import mage.choices.ChoiceImpl;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.Zone;
import mage.counters.BoostCounter;
import mage.filter.StaticFilters;
import mage.game.Game;
import mage.game.events.EntersTheBattlefieldEvent;
import mage.game.events.GameEvent;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.target.common.TargetCardInYourGraveyard;
import mage.util.CardUtil;

public final class FrankensteinsMonster extends CardImpl {

    public FrankensteinsMonster(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{X}{B}{B}");
        this.subtype.add(SubType.ZOMBIE);
        this.power = new MageInt(0);
        this.toughness = new MageInt(1);

        // As this creature enters, exile X creature cards from your graveyard. If you can't, put this creature into its owner's graveyard instead of onto the battlefield. For each creature card exiled this way, this creature enters with a +2/+0, +1/+1, or +0/+2 counter on it.
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new FrankensteinsMonsterEffect()));
    }

    private FrankensteinsMonster(final FrankensteinsMonster card) {
        super(card);
    }

    @Override
    public FrankensteinsMonster copy() {
        return new FrankensteinsMonster(this);
    }
}

class FrankensteinsMonsterEffect extends ReplacementEffectImpl {

    FrankensteinsMonsterEffect() {
        super(Duration.EndOfGame, Outcome.BoostCreature);
        staticText = "As {this} enters, exile X creature cards from your graveyard. If you can't, put {this} into its owner's graveyard instead of onto the battlefield. "
                + "For each creature card exiled this way, {this} enters with a +2/+0, +1/+1, or +0/+2 counter on it";
    }

    private FrankensteinsMonsterEffect(final FrankensteinsMonsterEffect effect) {
        super(effect);
    }

    @Override
    public FrankensteinsMonsterEffect copy() {
        return new FrankensteinsMonsterEffect(this);
    }

    @Override
    public boolean checksEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.ENTERS_THE_BATTLEFIELD;
    }

    @Override
    public boolean applies(GameEvent event, Ability source, Game game) {
        return source.getSourceId().equals(event.getTargetId());
    }

    @Override
    public boolean replaceEvent(GameEvent event, Ability source, Game game) {
        Permanent permanent = ((EntersTheBattlefieldEvent) event).getTarget();
        Player player = game.getPlayer(event.getPlayerId());
        int x = CardUtil.getSourceCostsTag(game, source, "X", 0);
        if (permanent == null || player == null || x < 1) {
            return false;
        }
        if (player.getGraveyard().count(StaticFilters.FILTER_CARD_CREATURE, game) < x) {
            player.moveCards(permanent, Zone.GRAVEYARD, source, game);
            return true;
        }
        TargetCardInYourGraveyard target = new TargetCardInYourGraveyard(x, x, StaticFilters.FILTER_CARD_CREATURES);
        target.withNotTarget(true);
        player.choose(Outcome.Exile, target, source, game);
        Cards cards = new CardsImpl(target.getTargets());
        player.moveCards(cards, Zone.EXILED, source, game);
        cards.retainZone(Zone.EXILED, game);
        for (int i = 0; i < cards.size(); i++) {
            int power = 1;
            if (!Computers.decides(player)) {
                Choice choice = new ChoiceImpl(true);
                choice.setMessage("Choose a counter for " + permanent.getName() + (cards.size() > 1 ? " (" + (i + 1) + " of " + cards.size() + ")" : ""));
                choice.setChoices(new LinkedHashSet<>(Arrays.asList("+2/+0", "+1/+1", "+0/+2")));
                if (player.choose(outcome, choice, game) && choice.getChoice() != null) {
                    power = choice.getChoice().charAt(1) - '0';
                }
            }
            permanent.addCounters(new BoostCounter(power, 2 - power), player.getId(), source, game, event.getAppliedEffects());
        }
        return false;
    }
}
