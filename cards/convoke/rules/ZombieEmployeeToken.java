package convoke.rules;

import mage.MageInt;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.game.permanent.token.TokenImpl;

public final class ZombieEmployeeToken extends TokenImpl {

    public ZombieEmployeeToken() {
        super("Zombie Employee Token", "2/2 black Zombie Employee creature token");
        cardType.add(CardType.CREATURE);
        color.setBlack(true);
        subtype.add(SubType.ZOMBIE);
        subtype.add(SubType.EMPLOYEE);
        power = new MageInt(2);
        toughness = new MageInt(2);
    }

    private ZombieEmployeeToken(final ZombieEmployeeToken token) {
        super(token);
    }

    @Override
    public ZombieEmployeeToken copy() {
        return new ZombieEmployeeToken(this);
    }
}
