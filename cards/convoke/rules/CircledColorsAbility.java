package convoke.rules;

import java.util.Arrays;
import java.util.LinkedHashSet;
import java.util.Set;
import java.util.UUID;
import mage.abilities.StaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.cards.Card;
import mage.choices.Choice;
import mage.choices.ChoiceImpl;
import mage.constants.CommanderCardType;
import mage.constants.Outcome;
import mage.constants.Zone;
import mage.filter.FilterMana;
import mage.game.Game;
import mage.players.Player;

/**
 * As you create your deck, circle two colors. A list of cards does not say which, so each player circles them just
 * before the game, when they have seen no card yet.
 */
public class CircledColorsAbility extends StaticAbility {

    private static final String KEY = "circled colors ";
    private static final String[] NAMES = {"White", "Blue", "Black", "Red", "Green"};
    private static final String LETTERS = "WUBRG";

    public CircledColorsAbility() {
        super(Zone.ALL, new InfoEffect("As you create your deck, circle two of the colors below."));
    }

    private CircledColorsAbility(final CircledColorsAbility ability) {
        super(ability);
    }

    @Override
    public CircledColorsAbility copy() {
        return new CircledColorsAbility(this);
    }

    /** Before the game: every card that has colors to circle gets them. */
    public static void circle(Game game) {
        for (Card card : game.getCards()) {
            Player player = game.getPlayer(card.getOwnerId());
            if (player == null || !card.getAbilities().containsClass(CircledColorsAbility.class)) {
                continue;
            }
            // In Commander what is circled has to fit the commander, if that has as many colors.
            String allowed = "";
            for (UUID commanderId : game.getCommandersIds(player, CommanderCardType.ANY, false)) {
                Card commander = game.getCard(commanderId);
                if (commander != null) {
                    FilterMana identity = commander.getColorIdentity();
                    boolean[] has = {identity.isWhite(), identity.isBlue(), identity.isBlack(), identity.isRed(), identity.isGreen()};
                    for (int i = 0; i < has.length; i++) {
                        if (has[i] && allowed.indexOf(LETTERS.charAt(i)) < 0) {
                            allowed += LETTERS.charAt(i);
                        }
                    }
                }
            }
            if (allowed.length() < 2) {
                allowed = LETTERS;
            }
            String circled = "";
            while (circled.length() < 2) {
                Choice choice = new ChoiceImpl(true).setManaColorChoice(true);
                choice.setMessage("Circle " + (circled.isEmpty() ? "a color" : "another color") + " on " + card.getName());
                Set<String> names = new LinkedHashSet<>();
                String letters = "";
                for (int i = 0; i < NAMES.length; i++) {
                    if (allowed.indexOf(LETTERS.charAt(i)) >= 0 && circled.indexOf(LETTERS.charAt(i)) < 0) {
                        names.add(NAMES[i]);
                        letters += LETTERS.charAt(i);
                    }
                }
                choice.setChoices(names);
                boolean chosen = allowed.length() > 2 && player.choose(Outcome.Benefit, choice, game) && choice.getChoice() != null;
                circled += chosen ? LETTERS.charAt(Arrays.asList(NAMES).indexOf(choice.getChoice())) : letters.charAt(0);
            }
            game.getState().setValue(KEY + card.getId(), circled);
            // Whatever copies such a card has the same circles, and is not that card.
            game.getState().setValue(KEY, circled);
            game.informPlayers(player.getLogName() + " has circled {" + circled.charAt(0) + "} and {" + circled.charAt(1) + "} on " + card.getLogName());
        }
    }

    /** The colors on a card, as letters. */
    static String circled(UUID objectId, Game game) {
        Object circled = game.getState().getValue(KEY + objectId);
        if (circled == null) {
            circled = game.getState().getValue(KEY);
        }
        return circled == null ? "" : (String) circled;
    }
}
