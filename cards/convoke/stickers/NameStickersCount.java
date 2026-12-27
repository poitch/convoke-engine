package convoke.stickers;

import mage.abilities.Ability;
import mage.abilities.dynamicvalue.DynamicValue;
import mage.abilities.effects.Effect;
import mage.game.Game;

/** Counts the name stickers on what an ability is of, or a letter in them. */
public enum NameStickersCount implements DynamicValue {
    ALL("name sticker on it"),
    SEVEN_LETTERS_OR_FEWER("name sticker on {this} with seven or fewer letters"),
    EIGHT_LETTERS_OR_MORE("name sticker on {this} with eight or more letters"),
    LETTER_O("the number of o's in name stickers on {this}"),
    LETTER_U("the number of u's in name stickers on {this}");

    private final String message;

    NameStickersCount(String message) {
        this.message = message;
    }

    @Override
    public int calculate(Game game, Ability source, Effect effect) {
        int count = 0;
        for (Sticker sticker : Stickers.on(source.getSourceId(), StickerKind.NAME, game)) {
            switch (this) {
                case ALL:
                    count++;
                    break;
                case SEVEN_LETTERS_OR_FEWER:
                    count += sticker.letters() <= 7 ? 1 : 0;
                    break;
                case EIGHT_LETTERS_OR_MORE:
                    count += sticker.letters() >= 8 ? 1 : 0;
                    break;
                case LETTER_O:
                    count += sticker.count('o');
                    break;
                case LETTER_U:
                    count += sticker.count('u');
                    break;
            }
        }
        return count;
    }

    @Override
    public NameStickersCount copy() {
        return this;
    }

    @Override
    public String toString() {
        return this == LETTER_O || this == LETTER_U ? "X" : "1";
    }

    @Override
    public String getMessage() {
        return message;
    }
}
