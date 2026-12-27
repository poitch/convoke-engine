package convoke.stickers;

/** What a sticker changes on what it is put on. */
public enum StickerKind {
    NAME("name"), ART("art"), ABILITY("ability"), SIZE("power and toughness");

    private final String text;

    StickerKind(String text) {
        this.text = text;
    }

    /** As a card says it. */
    public String withArticle() {
        return (this == ART || this == ABILITY ? "an " : "a ") + text + " sticker";
    }

    @Override
    public String toString() {
        return text;
    }
}
