package convoke.rules;

import mage.abilities.Ability;
import mage.abilities.dynamicvalue.DynamicValue;
import mage.abilities.effects.Effect;
import mage.game.Game;

/** How often an additional price was paid. */
public class MayPayCount implements DynamicValue {

    private final String price;

    public MayPayCount(String price) {
        this.price = price;
    }

    @Override
    public int calculate(Game game, Ability sourceAbility, Effect effect) {
        return MayPayAbility.times(game, sourceAbility, price);
    }

    @Override
    public MayPayCount copy() {
        return this;
    }

    @Override
    public String getMessage() {
        return "additional " + price + " you paid";
    }

    @Override
    public String toString() {
        return "1";
    }
}
