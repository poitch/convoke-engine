package convoke.rules;

import mage.MageInt;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.game.permanent.token.TokenImpl;

public final class OgreToken extends TokenImpl {

    public OgreToken() {
        super("Ogre Token", "4/4 red Ogre creature token");
        cardType.add(CardType.CREATURE);
        color.setRed(true);
        subtype.add(SubType.OGRE);
        power = new MageInt(4);
        toughness = new MageInt(4);
    }

    private OgreToken(final OgreToken token) {
        super(token);
    }

    @Override
    public OgreToken copy() {
        return new OgreToken(this);
    }
}
