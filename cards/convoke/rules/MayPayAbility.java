package convoke.rules;

import java.util.Arrays;
import java.util.List;
import mage.abilities.Ability;
import mage.abilities.SpellAbility;
import mage.abilities.StaticAbility;
import mage.abilities.costs.OptionalAdditionalSourceCosts;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.constants.Outcome;
import mage.constants.Zone;
import mage.game.Game;
import mage.players.Player;
import mage.util.CardUtil;

/** "As an additional cost to cast this spell, you may pay ..." in the days before kicker, which this is not. */
public class MayPayAbility extends StaticAbility implements OptionalAdditionalSourceCosts {

    private final String rule;
    private final boolean anyNumber;
    private final List<String> prices;

    /** Each price can be paid once, or any number of times. */
    public MayPayAbility(String rule, boolean anyNumber, String... prices) {
        super(Zone.STACK, null);
        this.rule = rule;
        this.anyNumber = anyNumber;
        this.prices = Arrays.asList(prices);
        this.setRuleAtTheTop(true);
    }

    private MayPayAbility(final MayPayAbility ability) {
        super(ability);
        this.rule = ability.rule;
        this.anyNumber = ability.anyNumber;
        this.prices = ability.prices;
    }

    @Override
    public MayPayAbility copy() {
        return new MayPayAbility(this);
    }

    /** How often a price was paid for the spell that a source is, or was. */
    public static int times(Game game, Ability source, String price) {
        return CardUtil.getSourceCostsTag(game, source, "may pay " + price, 0);
    }

    @Override
    public void addOptionalAdditionalCosts(Ability ability, Game game) {
        Player player = game.getPlayer(ability.getControllerId());
        if (!(ability instanceof SpellAbility) || player == null) {
            return;
        }
        for (String price : prices) {
            int times = 0;
            while ((times == 0 || anyNumber) && player.canRespond()
                    && player.chooseUse(Outcome.AIDontUseIt, "Pay an additional " + price + (times == 0 ? "?" : " again? (" + times + " so far)"), ability, game)) {
                ability.addManaCostsToPay(new ManaCostsImpl<>(price));
                times++;
            }
            ability.setCostsTag("may pay " + price, times);
        }
    }

    @Override
    public String getCastMessageSuffix() {
        return "";
    }

    @Override
    public String getRule() {
        return rule;
    }
}
