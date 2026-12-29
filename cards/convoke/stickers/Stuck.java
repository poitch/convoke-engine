package convoke.stickers;

import java.util.UUID;

/** A sticker that is on something. It never changes: one that moves with its card becomes another. */
public final class Stuck {

    private final UUID id;
    private final Sticker sticker;
    private final UUID on;
    private final UUID owner;
    private final int before;

    Stuck(UUID id, Sticker sticker, UUID on, UUID owner, int before) {
        this.id = id;
        this.sticker = sticker;
        this.on = on;
        this.owner = owner;
        this.before = before;
    }

    public UUID getId() {
        return id;
    }

    public Sticker getSticker() {
        return sticker;
    }

    /** The card it is on, whichever of its faces is up, or the token. */
    public UUID getOn() {
        return on;
    }

    public UUID getOwner() {
        return owner;
    }

    /** Rule 123.6c: how many words of the name come before its own. */
    public int getBefore() {
        return before;
    }
}
