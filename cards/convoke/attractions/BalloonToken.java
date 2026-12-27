package convoke.attractions;

import mage.MageInt;
import mage.abilities.keyword.FlyingAbility;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.game.permanent.token.TokenImpl;

public final class BalloonToken extends TokenImpl {

    public BalloonToken() {
        super("Balloon Token", "1/1 red Balloon creature token with flying");
        cardType.add(CardType.CREATURE);
        color.setRed(true);
        subtype.add(SubType.BALLOON);
        power = new MageInt(1);
        toughness = new MageInt(1);
        addAbility(FlyingAbility.getInstance());
    }

    private BalloonToken(final BalloonToken token) {
        super(token);
    }

    @Override
    public BalloonToken copy() {
        return new BalloonToken(this);
    }
}
