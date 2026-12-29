package convoke.rules;

import mage.players.Player;

/**
 * What a computer would choose stands next to the question, as it does in XMage's own cards. This says when to look
 * there: not while a person plays the computer's turn, for then they are asked.
 */
public final class Computers {

    private Computers() {
    }

    public static boolean decides(Player player) {
        return player.isComputer() && player.isGameUnderControl();
    }
}
