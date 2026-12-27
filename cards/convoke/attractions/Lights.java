package convoke.attractions;

import mage.cards.CardSetInfo;

/**
 * Which numbers are lit on a printing. Printings of one Attraction differ in nothing else, and are told
 * apart by the letter that ends their number.
 */
public final class Lights {

    /** The 6 and one of the others. */
    public static final String[] TWO = {"26", "36", "46", "56"};
    /** The 6 and two of the others. */
    public static final String[] THREE = {"236", "246", "256", "346", "356", "456"};

    private Lights() {
    }

    /** @param printings the lit numbers of printing a, b, and so on */
    public static String of(CardSetInfo info, String... printings) {
        String number = info.getCardNumber();
        int letter = number.isEmpty() ? 0 : number.charAt(number.length() - 1) - 'a';
        return printings[letter < 0 || letter >= printings.length ? 0 : letter];
    }
}
