package convoke.rules;

import java.util.ArrayList;
import java.util.List;
import mage.Mana;

/** Whether some mana, or a part of it, could pay a mana cost. An X counts as 0, and life does not count at all. */
public final class Payment {

    private static final String COLORS = "WUBRGC";

    private Payment() {
    }

    /** The symbols are those of a mana cost, like {2}, {W}, {U/R} or {2/G}. */
    public static boolean covers(List<String> symbols, Mana mana) {
        int[] left = {mana.getWhite(), mana.getBlue(), mana.getBlack(), mana.getRed(), mana.getGreen(), mana.getColorless()};
        int generic = 0;
        List<String> others = new ArrayList<>();
        for (String symbol : symbols) {
            String inside = symbol.replace("{", "").replace("}", "");
            if (inside.isEmpty() || inside.equals("X")) {
                continue;
            }
            if (inside.matches("[0-9]+")) {
                generic += Integer.parseInt(inside);
            } else if (inside.equals("S")) {
                generic++;
            } else {
                others.add(inside);
            }
        }
        return covers(others, 0, left, generic);
    }

    private static boolean covers(List<String> symbols, int at, int[] left, int generic) {
        if (at == symbols.size()) {
            int rest = 0;
            for (int amount : left) {
                rest += amount;
            }
            return rest >= generic;
        }
        for (String way : symbols.get(at).split("/")) {
            if (way.matches("[0-9]+")) {
                if (covers(symbols, at + 1, left, generic + Integer.parseInt(way))) {
                    return true;
                }
                continue;
            }
            int color = COLORS.indexOf(way);
            if (way.length() == 1 && color >= 0 && left[color] > 0) {
                left[color]--;
                boolean covered = covers(symbols, at + 1, left, generic);
                left[color]++;
                if (covered) {
                    return true;
                }
            }
        }
        return false;
    }
}
