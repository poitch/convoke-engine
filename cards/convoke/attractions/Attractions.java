package convoke.attractions;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.mana.GenericManaCost;
import mage.abilities.effects.common.InfoEffect;
import mage.cards.Card;
import mage.constants.Outcome;
import mage.constants.RollDieType;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.events.DieRolledEvent;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.util.CardUtil;
import mage.util.Copyable;
import mage.util.RandomUtil;

/**
 * The Attractions of one moment of a game that are not on the battlefield, and what was visited.
 * Rules 701.51, 701.52, 702.159 and 718. It is one of the game's saved values, and is copied and taken
 * back with it.
 */
public final class Attractions implements Copyable<Attractions> {

    private static final String KEY = "attractions";
    /** The Attraction deck each player brought, when they brought one. The same all game. */
    private static final Map<UUID, List<Card>> BROUGHT = new HashMap<>();

    /** What is left of each Attraction deck, the top first. Who plays without one has none here. */
    private final Map<UUID, List<UUID>> decks = new LinkedHashMap<>();
    /** Everyone's junkyards, the newest last. */
    private final List<UUID> junkyard = new ArrayList<>();
    private final Map<UUID, Set<MageObjectReference>> visited = new HashMap<>();
    private final List<Ride> rides = new ArrayList<>();
    /** The turn that `visited` is of. */
    private int turn = -1;
    private int rolledTurn = -1;
    /** What the dice of the roll that is being made come to. */
    private int total = 0;
    private int ones = 0;

    private Attractions() {
    }

    private Attractions(final Attractions attractions) {
        for (Map.Entry<UUID, List<UUID>> deck : attractions.decks.entrySet()) {
            this.decks.put(deck.getKey(), new ArrayList<>(deck.getValue()));
        }
        this.junkyard.addAll(attractions.junkyard);
        for (Map.Entry<UUID, Set<MageObjectReference>> visits : attractions.visited.entrySet()) {
            this.visited.put(visits.getKey(), new LinkedHashSet<>(visits.getValue()));
        }
        this.rides.addAll(attractions.rides);
        this.turn = attractions.turn;
        this.rolledTurn = attractions.rolledTurn;
        this.total = attractions.total;
        this.ones = attractions.ones;
    }

    @Override
    public Attractions copy() {
        return new Attractions(this);
    }

    private static Attractions of(Game game) {
        return (Attractions) game.getState().getValue(KEY);
    }

    private static Attractions orNew(Game game) {
        Attractions all = of(game);
        if (all == null) {
            all = new Attractions();
            game.getState().setValue(KEY, all);
        }
        return all;
    }

    // Before the game

    /** Gives a player an Attraction deck, before the game starts. */
    public static void bring(UUID playerId, List<Card> cards) {
        BROUGHT.put(playerId, new ArrayList<>(cards));
    }

    /** An Attraction deck is shuffled and lies in the command zone. It is no part of the library. */
    public static void deal(Game game) {
        if (BROUGHT.isEmpty()) {
            return;
        }
        for (Player player : game.getState().getPlayers().values()) {
            List<Card> cards = BROUGHT.get(player.getId());
            if (cards == null || cards.isEmpty()) {
                continue;
            }
            game.loadCards(new LinkedHashSet<>(cards), player.getId());
            List<UUID> from = new ArrayList<>();
            for (Card card : cards) {
                from.add(card.getId());
                game.setZone(card.getId(), Zone.COMMAND);
            }
            List<UUID> deck = new ArrayList<>();
            while (!from.isEmpty()) {
                deck.add(from.remove(from.size() == 1 ? 0 : RandomUtil.nextInt(from.size())));
            }
            orNew(game).decks.put(player.getId(), deck);
            Ability source = nothing(player.getId());
            source.setSourceId(deck.get(0));
            game.addEffect(new JunkyardEffect(), source);
            game.informPlayers(player.getLogName() + " has an Attraction deck of " + deck.size());
        }
    }

    /** For what no card does, but the rules. */
    private static Ability nothing(UUID playerId) {
        // Not a static one: what those do counts only as long as a card has them.
        Ability source = new SimpleActivatedAbility(Zone.ALL, new InfoEffect(""), new GenericManaCost(0));
        source.setControllerId(playerId);
        return source;
    }

    // What there is

    /** How many are left to open, or -1 for who plays without an Attraction deck. */
    public static int left(UUID playerId, Game game) {
        Attractions all = of(game);
        List<UUID> deck = all == null ? null : all.decks.get(playerId);
        return deck == null ? -1 : deck.size();
    }

    /** The cards in everyone's junkyards, the oldest first. */
    public List<UUID> getJunkyard() {
        return new ArrayList<>(junkyard);
    }

    /** How many different Attractions a player has visited this turn. */
    public static int visited(UUID playerId, Game game) {
        Attractions all = of(game);
        if (all == null || all.turn != game.getTurnNum()) {
            return 0;
        }
        Set<MageObjectReference> visits = all.visited.get(playerId);
        return visits == null ? 0 : visits.size();
    }

    /** How often anybody has rolled a 1. */
    static int ones(Game game) {
        Attractions all = of(game);
        return all == null ? 0 : all.ones;
    }

    // Opening them

    /**
     * Rule 701.51: puts the top card of a player's Attraction deck onto the battlefield.
     *
     * @return whether there was one, and it got there
     */
    public static boolean open(UUID playerId, Ability source, Game game) {
        Player player = game.getPlayer(playerId);
        if (player == null || left(playerId, game) < 1) {
            return false;
        }
        Card card = game.getCard(of(game).decks.get(playerId).get(0));
        if (card == null || !player.moveCards(card, Zone.BATTLEFIELD, source, game)) {
            return false;
        }
        Permanent permanent = game.getPermanent(card.getId());
        if (permanent == null) {
            return false;
        }
        AttractionEvent.OPENED.fire(permanent.getId(), 0, source, playerId, game);
        return true;
    }

    /** CardImpl asks this when a card leaves the command zone. False for one that was not here. */
    public static boolean leaves(Card card, Game game) {
        Attractions all = card instanceof Attraction ? of(game) : null;
        if (all == null) {
            return false;
        }
        boolean was = all.junkyard.remove(card.getId());
        for (List<UUID> deck : all.decks.values()) {
            was |= deck.remove(card.getId());
        }
        return was;
    }

    /** ZonesHandler asks this when a card is put into the command zone. False for one that is not for a junkyard. */
    public static boolean junked(Card card, Game game) {
        if (!(card instanceof Attraction)) {
            return false;
        }
        orNew(game).junkyard.add(card.getId());
        return true;
    }

    // Visiting them

    /**
     * As a player's precombat main phase begins they roll to visit, if they control an Attraction.
     * That is no trigger, and does not use the stack. PreCombatMainStep calls it after the Sagas have had their counters.
     */
    public static void mainPhase(UUID playerId, Game game) {
        if (game.getBattlefield().getAllActivePermanents(AttractionFilters.ANY, playerId, game).isEmpty()) {
            return;
        }
        Attractions all = orNew(game);
        if (all.rolledTurn != game.getTurnNum()) {
            all.rolledTurn = game.getTurnNum();
            roll(playerId, nothing(playerId), game);
        }
    }

    /** Rule 701.52: a player rolls a die and visits every Attraction of theirs that has the number lit. */
    public static void roll(UUID playerId, Ability source, Game game) {
        Player player = game.getPlayer(playerId);
        if (player == null) {
            return;
        }
        orNew(game).total = 0;
        player.rollDice(Outcome.Benefit, source, game, 6, 1, 0);
        // Whatever was added to it counts too.
        Attractions all = orNew(game);
        int result = all.total;
        List<Permanent> visits = new ArrayList<>();
        List<String> names = new ArrayList<>();
        for (Permanent permanent : game.getBattlefield().getAllActivePermanents(AttractionFilters.ANY, playerId, game)) {
            if (VisitAbility.isLit(permanent, result, game)) {
                visits.add(permanent);
                names.add(permanent.getLogName());
            }
        }
        game.informPlayers(player.getLogName() + " visits " + (names.isEmpty() ? "no Attraction" : CardUtil.concatWithAnd(names)));
        all.endRides(playerId, result, game);
        AttractionEvent.ROLLED.fire(null, result, source, playerId, game);
        if (all.turn != game.getTurnNum()) {
            all.turn = game.getTurnNum();
            all.visited.clear();
        }
        for (Permanent permanent : visits) {
            Set<MageObjectReference> mine = all.visited.get(playerId);
            if (mine == null) {
                mine = new LinkedHashSet<>();
                all.visited.put(playerId, mine);
            }
            mine.add(new MageObjectReference(permanent, game));
        }
        for (Permanent permanent : visits) {
            AttractionEvent.VISITED.fire(permanent.getId(), result, source, playerId, game);
        }
    }

    /** What an Attraction says after "Prize" is to be done by whoever calls this, right after. */
    public static void claim(Ability source, Game game) {
        Player player = game.getPlayer(source.getControllerId());
        if (player != null) {
            game.informPlayers(player.getLogName() + " claims the prize" + CardUtil.getSourceLogName(game, source));
            AttractionEvent.CLAIMED.fire(source.getSourceId(), 0, source, player.getId(), game);
        }
    }

    /** Every die that counts goes through here. PlayerImpl has it that way. */
    public static void rolled(DieRolledEvent event, Game game) {
        Attractions all = of(game);
        if (all != null && event.getRollDieType() == RollDieType.NUMERICAL) {
            all.total += event.getResult();
            if (event.getResult() == 1) {
                all.ones++;
            }
        }
        game.fireEvent(event);
    }

    // Riding the Ferris Wheel

    /** Whether something was ever phased out by this Attraction. */
    public static boolean hasRidden(MageObjectReference wheel, Permanent permanent, Game game) {
        Attractions all = of(game);
        if (all != null) {
            for (Ride ride : all.rides) {
                if (ride.wheel.equals(wheel) && ride.rider.refersTo(permanent, game)) {
                    return true;
                }
            }
        }
        return false;
    }

    /** Phases something out until a player rolls a 3 or less to visit their Attractions. */
    public static void ride(Permanent permanent, Ability source, Game game) {
        MageObjectReference wheel = new MageObjectReference(source.getSourceId(), source.getStackMomentSourceZCC(), game);
        Ride ride = new Ride(wheel, new MageObjectReference(permanent, game), source.getControllerId(), true);
        if (permanent.phaseOut(game)) {
            orNew(game).rides.add(ride);
            game.addEffect(new StayPhasedOutEffect(ride.rider), source);
        }
    }

    /** Whether it is still to stay phased out. Nobody waits for a player who is gone. */
    static boolean isRiding(MageObjectReference rider, Game game) {
        Attractions all = of(game);
        if (all != null) {
            for (Ride ride : all.rides) {
                if (ride.on && ride.rider.equals(rider)) {
                    Player player = game.getPlayer(ride.playerId);
                    if (player != null && player.isInGame()) {
                        return true;
                    }
                }
            }
        }
        return false;
    }

    private void endRides(UUID playerId, int result, Game game) {
        if (result > 3) {
            return;
        }
        List<Ride> over = new ArrayList<>();
        for (int i = 0; i < rides.size(); i++) {
            Ride ride = rides.get(i);
            if (ride.on && ride.playerId.equals(playerId)) {
                over.add(ride);
                rides.set(i, new Ride(ride.wheel, ride.rider, playerId, false));
            }
        }
        for (Ride ride : over) {
            Permanent permanent = ride.rider.getPermanent(game);
            if (permanent != null && !permanent.isPhasedIn()) {
                permanent.phaseIn(game);
            }
        }
    }

    /** Never changed, so that copies of the game can share it. */
    private static final class Ride {
        private final MageObjectReference wheel;
        private final MageObjectReference rider;
        private final UUID playerId;
        private final boolean on;

        private Ride(MageObjectReference wheel, MageObjectReference rider, UUID playerId, boolean on) {
            this.wheel = wheel;
            this.rider = rider;
            this.playerId = playerId;
            this.on = on;
        }
    }
}
