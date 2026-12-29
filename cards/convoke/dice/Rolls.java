package convoke.dice;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import mage.abilities.Ability;
import mage.choices.Choice;
import mage.choices.ChoiceImpl;
import mage.constants.Outcome;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.util.CardUtil;

/** What is done to a roll before anything sees what it came to: PlayerImpl asks here. */
public final class Rolls {

    private Rolls() {
    }

    /** The results of a roll of some dice, when everything of the player's that changes one has had its say. */
    public static List<Integer> after(Player player, List<Integer> rolled, int sides, Game game) {
        List<Integer> results = new ArrayList<>(rolled);
        if (player == null || results.isEmpty()) {
            return results;
        }
        for (Permanent permanent : game.getBattlefield().getAllActivePermanents(player.getId())) {
            for (Ability ability : permanent.getAbilities(game)) {
                if (ability instanceof ExchangeRollAbility && sides == 6) {
                    ExchangeRollAbility.use(player, results, permanent, ability, game);
                }
            }
        }
        for (int i = 0; i < results.size(); i++) {
            for (Permanent permanent : game.getBattlefield().getAllActivePermanents(player.getId())) {
                for (Ability ability : permanent.getAbilities(game)) {
                    if (ability instanceof AfterRollAbility) {
                        results.set(i, ((AfterRollAbility) ability).use(player, results.get(i), sides, permanent, game));
                    }
                }
            }
        }
        return results;
    }

    static String texts(List<Integer> results) {
        List<String> texts = new ArrayList<>();
        for (int result : results) {
            texts.add(String.valueOf(result));
        }
        return CardUtil.concatWithAnd(texts);
    }

    /** One of some dice, as its place among them. */
    static int choose(Player player, List<Integer> results, String message, Game game) {
        if (results.size() == 1) {
            return 0;
        }
        Choice choice = new ChoiceImpl(true);
        choice.setMessage(message);
        Map<String, String> keys = new LinkedHashMap<>();
        for (int i = 0; i < results.size(); i++) {
            keys.put(String.valueOf(i), "Die " + (i + 1) + ": " + results.get(i));
        }
        choice.setKeyChoices(keys);
        return player.choose(Outcome.Benefit, choice, game) && choice.getChoiceKey() != null ? Integer.parseInt(choice.getChoiceKey()) : 0;
    }
}
