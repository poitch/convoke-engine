// UNF 136 UNCOMMON Done for the Day
package convoke.cards;

import convoke.rules.Computers;
import convoke.stickers.StickerFilters;
import convoke.stickers.Stickers;
import convoke.stickers.UsesStickers;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.condition.Condition;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.triggers.BeginningOfEndStepTriggeredAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.choices.Choice;
import mage.choices.ChoiceImpl;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.TargetController;
import mage.counters.CounterType;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.game.permanent.token.TreasureToken;
import mage.players.Player;

public final class DoneForTheDay extends CardImpl implements UsesStickers {

    public DoneForTheDay(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ENCHANTMENT}, "{2}{G}");

        // At the beginning of your end step, if you control an Employee, a Performer, or a Robot, you may get {TK} or create a Treasure token. If you control all three, you may put a sticker on a nonland permanent you own.
        this.addAbility(new BeginningOfEndStepTriggeredAbility(
                TargetController.YOU, new DoneForTheDayEffect(), false, DoneForTheDayCondition.ANY));
    }

    private DoneForTheDay(final DoneForTheDay card) {
        super(card);
    }

    @Override
    public DoneForTheDay copy() {
        return new DoneForTheDay(this);
    }
}

enum DoneForTheDayCondition implements Condition {
    ANY, ALL;

    @Override
    public boolean apply(Game game, Ability source) {
        int found = 0;
        for (SubType type : new SubType[]{SubType.EMPLOYEE, SubType.PERFORMER, SubType.ROBOT}) {
            for (Permanent permanent : game.getBattlefield().getAllActivePermanents(source.getControllerId())) {
                if (permanent.hasSubtype(type, game)) {
                    found++;
                    break;
                }
            }
        }
        return found >= (this == ANY ? 1 : 3);
    }

    @Override
    public String toString() {
        return "you control an Employee, a Performer, or a Robot";
    }
}

class DoneForTheDayEffect extends OneShotEffect {

    DoneForTheDayEffect() {
        super(Outcome.Benefit);
        staticText = "you may get {TK} or create a Treasure token. If you control all three, you may put a sticker on a nonland permanent you own";
    }

    private DoneForTheDayEffect(final DoneForTheDayEffect effect) {
        super(effect);
    }

    @Override
    public DoneForTheDayEffect copy() {
        return new DoneForTheDayEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        if (player == null) {
            return false;
        }
        String take = "treasure";
        if (!Computers.decides(player)) {
            Choice choice = new ChoiceImpl(false);
            choice.setMessage("Get {TK} or create a Treasure token");
            Map<String, String> keys = new LinkedHashMap<>();
            keys.put("ticket", "Get {TK}");
            keys.put("treasure", "Create a Treasure token");
            choice.setKeyChoices(keys);
            take = player.choose(Outcome.Benefit, choice, game) ? choice.getChoiceKey() : null;
        }
        if ("ticket".equals(take)) {
            player.addCounters(CounterType.TICKET.createInstance(), player.getId(), source, game);
        } else if ("treasure".equals(take)) {
            new TreasureToken().putOntoBattlefield(1, game, source);
        }
        if (DoneForTheDayCondition.ALL.apply(game, source)) {
            Stickers.mayPutOnOne(null, StickerFilters.NONLAND, source, game);
        }
        return true;
    }
}
