package convoke.rules;

import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.game.permanent.PermanentToken;

/** Something that says "as this enters" has to tell what is entering from what it was before. */
public final class Entering {

    private Entering() {
    }

    /** By how much its zone change counter will still rise. That of a token has risen before it enters. */
    public static int moves(Permanent permanent, Game game) {
        return permanent instanceof PermanentToken || game.getPermanentEntering(permanent.getId()) == null ? 0 : 1;
    }
}
