package convoke.attractions;

import convoke.rules.Computers;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import mage.abilities.Ability;
import mage.abilities.StaticAbility;
import mage.abilities.costs.Cost;
import mage.abilities.costs.mana.GenericManaCost;
import mage.abilities.effects.common.InfoEffect;
import mage.choices.Choice;
import mage.choices.ChoiceImpl;
import mage.constants.Outcome;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.util.CardUtil;

/** Once each turn, you may pay {1} to reroll one or more dice you rolled. */
public class RerollAbility extends StaticAbility {

    public RerollAbility() {
        super(Zone.BATTLEFIELD, new InfoEffect("Once each turn, you may pay {1} to reroll one or more dice you rolled."));
    }

    private RerollAbility(final RerollAbility ability) {
        super(ability);
    }

    @Override
    public RerollAbility copy() {
        return new RerollAbility(this);
    }

    /**
     * Which of the dice a player has just rolled are rolled again. PlayerImpl asks it before anything has
     * seen the results, and once more after each time.
     *
     * @param dice how many dice there are, which is not the number of results if some of them were added up
     */
    public static List<Integer> again(Player player, List<Object> results, int dice, Game game) {
        List<Integer> again = new ArrayList<>();
        if (results.isEmpty() || results.size() != dice) {
            return again;
        }
        for (Permanent permanent : game.getBattlefield().getAllActivePermanents(player.getId())) {
            for (Ability ability : permanent.getAbilities(game)) {
                if (!(ability instanceof RerollAbility)) {
                    continue;
                }
                String key = "reroll " + permanent.getId() + permanent.getZoneChangeCounter(game);
                Object used = game.getState().getValue(key);
                // A computer player gives a 1 another try, and nothing else.
                if (used != null && (Integer) used == game.getTurnNum() || Computers.decides(player) && !results.contains(1)) {
                    continue;
                }
                Cost cost = new GenericManaCost(1);
                String all = CardUtil.concatWithAnd(texts(results));
                if (!cost.canPay(ability, ability, player.getId(), game)
                        || !player.chooseUse(Outcome.Benefit, "You rolled " + all + ". Pay {1} to reroll?", ability, game)
                        || !cost.pay(ability, game, ability, player.getId(), false, null)) {
                    continue;
                }
                game.getState().setValue(key, game.getTurnNum());
                choose(player, results, again, game);
                List<Object> old = new ArrayList<>();
                for (int i : again) {
                    old.add(results.get(i));
                }
                game.informPlayers(player.getLogName() + " rerolls " + CardUtil.concatWithAnd(texts(old))
                        + CardUtil.getSourceLogName(game, ability));
                return again;
            }
        }
        return again;
    }

    private static void choose(Player player, List<Object> results, List<Integer> again, Game game) {
        if (results.size() == 1) {
            again.add(0);
            return;
        }
        if (Computers.decides(player)) {
            for (int i = 0; i < results.size(); i++) {
                if (results.get(i).equals(1)) {
                    again.add(i);
                }
            }
            return;
        }
        while (again.size() < results.size()) {
            Choice choice = new ChoiceImpl(again.isEmpty());
            choice.setMessage(again.isEmpty() ? "Choose a die to reroll" : "Choose another die to reroll");
            Map<String, String> keys = new LinkedHashMap<>();
            for (int i = 0; i < results.size(); i++) {
                if (!again.contains(i)) {
                    keys.put(String.valueOf(i), "Die " + (i + 1) + ": " + results.get(i));
                }
            }
            choice.setKeyChoices(keys);
            if (!player.choose(Outcome.Benefit, choice, game) || choice.getChoiceKey() == null) {
                break;
            }
            again.add(Integer.parseInt(choice.getChoiceKey()));
        }
        if (again.isEmpty()) {
            again.add(0);
        }
    }

    private static List<String> texts(List<Object> results) {
        List<String> texts = new ArrayList<>();
        for (Object result : results) {
            texts.add(result.toString());
        }
        return texts;
    }
}
