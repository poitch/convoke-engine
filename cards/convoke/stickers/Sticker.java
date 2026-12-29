package convoke.stickers;

/** One sticker as it is printed on its sheet. It never changes, so all copies of a game share it. */
public final class Sticker {

    private final StickerSheet sheet;
    private final StickerKind kind;
    private final int place;
    private final int cost;
    private final String text;
    private final int power;
    private final int toughness;

    Sticker(StickerSheet sheet, StickerKind kind, int place, int cost, String text, int power, int toughness) {
        this.sheet = sheet;
        this.kind = kind;
        this.place = place;
        this.cost = cost;
        this.text = text;
        this.power = power;
        this.toughness = toughness;
    }

    public StickerSheet getSheet() {
        return sheet;
    }

    public StickerKind getKind() {
        return kind;
    }

    /** Which of its kind it is on its sheet, from 1. */
    public int getPlace() {
        return place;
    }

    /** How many tickets it takes. */
    public int getCost() {
        return cost;
    }

    /** The words of a name sticker, or the rules text of an ability one. */
    public String getText() {
        return text;
    }

    public int getPower() {
        return power;
    }

    public int getToughness() {
        return toughness;
    }

    /** What it goes by where one of many is chosen. */
    public String getKey() {
        return sheet.getNumber() + "-" + kind.name() + "-" + place;
    }

    /** Rule 123.6e: a, e, i, o, u and y, each counted once. */
    public int uniqueVowels() {
        int found = 0;
        for (char vowel : "aeiouy".toCharArray()) {
            if (count(vowel) > 0) {
                found++;
            }
        }
        return found;
    }

    /** How often a letter is in its words, capital or not. */
    public int count(char letter) {
        int found = 0;
        for (char c : text.toLowerCase().toCharArray()) {
            if (c == letter) {
                found++;
            }
        }
        return found;
    }

    public int letters() {
        int found = 0;
        for (char c : text.toCharArray()) {
            if (Character.isLetter(c)) {
                found++;
            }
        }
        return found;
    }

    /** As it is shown to someone choosing one. */
    public String describe() {
        StringBuilder tickets = new StringBuilder();
        for (int i = 0; i < cost; i++) {
            tickets.append("{TK}");
        }
        switch (kind) {
            case NAME:
                return text;
            case ART:
                return "Art from " + sheet.getName();
            default:
                return tickets + ": " + text;
        }
    }

    @Override
    public boolean equals(Object other) {
        return other instanceof Sticker && ((Sticker) other).getKey().equals(getKey());
    }

    @Override
    public int hashCode() {
        return getKey().hashCode();
    }

    @Override
    public String toString() {
        return describe();
    }
}
