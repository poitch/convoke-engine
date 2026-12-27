package convoke.attractions;

import java.util.UUID;
import mage.abilities.Ability;
import mage.game.Game;
import mage.game.events.GameEvent;

/** What happens around Attractions that something can wait for. */
public enum AttractionEvent {
    OPENED("Whenever you open an Attraction, "),
    ROLLED("Whenever you roll to visit your Attractions, "),
    VISITED("Whenever you visit an Attraction, "),
    CLAIMED("Whenever you claim the prize of an Attraction, ");

    private final String phrase;

    AttractionEvent(String phrase) {
        this.phrase = phrase;
    }

    String getPhrase() {
        return phrase;
    }

    public boolean is(GameEvent event) {
        return event.getType() == GameEvent.EventType.CUSTOM_EVENT && ("attraction " + name()).equals(event.getData());
    }

    void fire(UUID attractionId, int amount, Ability source, UUID playerId, Game game) {
        game.fireEvent(GameEvent.getEvent(GameEvent.EventType.CUSTOM_EVENT, attractionId, source, playerId,
                "attraction " + name(), amount));
    }
}
