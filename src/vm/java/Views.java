package convoke;

import java.util.UUID;
import mage.cards.Card;
import mage.game.Game;
import mage.game.command.Commander;
import mage.game.permanent.Permanent;
import mage.view.CardView;
import mage.view.CommanderView;
import mage.view.PermanentView;

/**
 * Called from XMage's views in place of a few of their own expressions; see ours.rs. The bodies say
 * what each one means. While several people's views are made of one moment, whatever would come out
 * the same for two of them is made once.
 */
public class Views {
    public static CardView card(Card card, Game game, boolean controlled) {
        return new CardView(card, game, controlled);
    }
    public static PermanentView permanent(Permanent permanent, Card card, UUID viewer, Game game) {
        return new PermanentView(permanent, card, viewer, game);
    }
    public static CommanderView commander(Commander commander, Card card, Game game, UUID viewer) {
        return new CommanderView(commander, card, game, viewer);
    }
    public static CardView original(Card card) {
        return new CardView(card, (Game) null);
    }
    public static Card copy(Card card) {
        return card.copy();
    }
    /**
     * The card this one becomes half of. XMage makes it when it is first asked for, which here is
     * anew for each view, so its id comes from that of the card and not from when that was.
     */
    public static Card meld(Card card) {
        return card.getMeldsToCard();
    }
    /** A rule without what stands in italics. */
    public static String plain(String rule) {
        return rule.replaceAll("(?i)<i.*?</i>", "");
    }
    /** Whether a rule has a mana symbol with this letter in it. */
    public static boolean symbol(String rule, String letter) {
        return rule.matches(".*\\x7b.{0,2}" + letter + ".{0,2}\\x7d.*");
    }
}
