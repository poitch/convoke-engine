// UNF 132 RARE Centaur of Attention
// UNF 418 RARE Centaur of Attention
package convoke.cards;

import convoke.rules.Computers;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.dynamicvalue.DynamicValue;
import mage.abilities.effects.Effect;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.continuous.BoostSourceEffect;
import mage.abilities.triggers.BeginningOfCombatTriggeredAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.choices.Choice;
import mage.choices.ChoiceImpl;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.util.CardUtil;

public final class CentaurOfAttention extends CardImpl {

    public CentaurOfAttention(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{G}{G}");
        this.subtype.add(SubType.CENTAUR);
        this.subtype.add(SubType.PERFORMER);
        this.power = new MageInt(3);
        this.toughness = new MageInt(3);

        // When this creature enters, roll five six-sided dice and store those results on it.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new CentaurOfAttentionRollEffect()));

        // At the beginning of combat on your turn, you may reroll any number of this creature's stored results.
        this.addAbility(new BeginningOfCombatTriggeredAbility(new CentaurOfAttentionRerollEffect(), false));

        // This creature gets +X/+X, where X is the greatest number of stored results on it of the same value.
        this.addAbility(new SimpleStaticAbility(new BoostSourceEffect(CentaurOfAttentionValue.instance, CentaurOfAttentionValue.instance, Duration.WhileOnBattlefield)
                .setText("{this} gets +X/+X, where X is the greatest number of stored results on it of the same value")));
    }

    private CentaurOfAttention(final CentaurOfAttention card) {
        super(card);
    }

    @Override
    public CentaurOfAttention copy() {
        return new CentaurOfAttention(this);
    }
}

/** The results are written down in the game as "6,3,3,1,5", for this object and no later one. */
enum CentaurOfAttentionValue implements DynamicValue {
    instance;

    private static String key(Permanent permanent, Game game) {
        return "stored results " + permanent.getId() + permanent.getZoneChangeCounter(game);
    }

    static List<Integer> stored(Permanent permanent, Game game) {
        List<Integer> results = new ArrayList<>();
        Object stored = game.getState().getValue(key(permanent, game));
        if (stored != null) {
            for (String result : ((String) stored).split(",")) {
                results.add(Integer.parseInt(result));
            }
        }
        return results;
    }

    static void store(Permanent permanent, List<Integer> results, Game game) {
        List<String> texts = new ArrayList<>();
        for (int result : results) {
            texts.add(String.valueOf(result));
        }
        game.getState().setValue(key(permanent, game), String.join(",", texts));
        permanent.addInfo("stored results", CardUtil.addToolTipMarkTags("Stored results: " + String.join(", ", texts)), game);
    }

    @Override
    public int calculate(Game game, Ability sourceAbility, Effect effect) {
        Permanent permanent = game.getPermanent(sourceAbility.getSourceId());
        if (permanent == null) {
            return 0;
        }
        List<Integer> results = stored(permanent, game);
        int most = 0;
        for (int result : results) {
            most = Math.max(most, Collections.frequency(results, result));
        }
        return most;
    }

    @Override
    public CentaurOfAttentionValue copy() {
        return instance;
    }

    @Override
    public String getMessage() {
        return "";
    }

    @Override
    public String toString() {
        return "X";
    }
}

class CentaurOfAttentionRollEffect extends OneShotEffect {

    CentaurOfAttentionRollEffect() {
        super(Outcome.Benefit);
        staticText = "roll five six-sided dice and store those results on it";
    }

    private CentaurOfAttentionRollEffect(final CentaurOfAttentionRollEffect effect) {
        super(effect);
    }

    @Override
    public CentaurOfAttentionRollEffect copy() {
        return new CentaurOfAttentionRollEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        if (player == null) {
            return false;
        }
        List<Integer> results = player.rollDice(outcome, source, game, 6, 5, 0);
        Permanent permanent = source.getSourcePermanentIfItStillExists(game);
        if (permanent != null) {
            // It may have some already, if this has resolved before.
            List<Integer> stored = CentaurOfAttentionValue.stored(permanent, game);
            stored.addAll(results);
            CentaurOfAttentionValue.store(permanent, stored, game);
        }
        return true;
    }
}

class CentaurOfAttentionRerollEffect extends OneShotEffect {

    CentaurOfAttentionRerollEffect() {
        super(Outcome.Benefit);
        staticText = "you may reroll any number of {this}'s stored results";
    }

    private CentaurOfAttentionRerollEffect(final CentaurOfAttentionRerollEffect effect) {
        super(effect);
    }

    @Override
    public CentaurOfAttentionRerollEffect copy() {
        return new CentaurOfAttentionRerollEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        Permanent permanent = source.getSourcePermanentIfItStillExists(game);
        if (player == null || permanent == null) {
            return false;
        }
        List<Integer> results = CentaurOfAttentionValue.stored(permanent, game);
        List<Integer> kept = new ArrayList<>(results);
        if (Computers.decides(player)) {
            // It keeps what it has most of.
            int best = 0;
            for (int result : results) {
                best = best == 0 || Collections.frequency(results, result) > Collections.frequency(results, best) ? result : best;
            }
            kept.retainAll(Collections.singleton(best));
        } else {
            while (!kept.isEmpty()) {
                Choice choice = new ChoiceImpl(false);
                choice.setMessage("Choose a stored result to reroll" + (kept.size() < results.size() ? " as well" : ""));
                Map<String, String> keys = new LinkedHashMap<>();
                for (int i = 0; i < kept.size(); i++) {
                    keys.put(String.valueOf(i), "Stored result " + (i + 1) + ": " + kept.get(i));
                }
                choice.setKeyChoices(keys);
                if (!player.choose(outcome, choice, game) || choice.getChoiceKey() == null) {
                    break;
                }
                kept.remove(Integer.parseInt(choice.getChoiceKey()));
            }
        }
        if (kept.size() < results.size()) {
            kept.addAll(player.rollDice(outcome, source, game, 6, results.size() - kept.size(), 0));
            CentaurOfAttentionValue.store(permanent, kept, game);
        }
        return true;
    }
}
