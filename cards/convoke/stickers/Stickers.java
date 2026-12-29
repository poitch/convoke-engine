package convoke.stickers;

import convoke.rules.Computers;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.cards.Card;
import mage.choices.Choice;
import mage.choices.ChoiceImpl;
import mage.constants.Outcome;
import mage.constants.Zone;
import mage.counters.CounterType;
import mage.filter.FilterPermanent;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.permanent.Permanent;
import mage.game.stack.Spell;
import mage.players.Player;
import mage.target.TargetPermanent;
import mage.util.CardUtil;
import mage.util.Copyable;
import mage.util.RandomUtil;

/**
 * The stickers of one moment of a game: whose sheets are out, and what is stuck on what. Rule 123.
 * It is one of the game's saved values, and is copied and taken back with it.
 */
public final class Stickers implements Copyable<Stickers> {

    private static final String KEY = "stickers";
    static final String EVENT = "sticker ";
    /** The names of the sheets each player brought, when they brought any. The same all game. */
    private static final Map<UUID, List<String>> BROUGHT = new HashMap<>();

    private final Map<UUID, List<StickerSheet>> dealt = new LinkedHashMap<>();
    private final List<Stuck> stuck = new ArrayList<>();
    private final List<Lost> lost = new ArrayList<>();

    /** What something had on it when it went where stickers do not stay, and which object it was. */
    private static final class Lost {

        private final UUID on;
        private final int zcc;
        private final List<Stuck> stuck;

        private Lost(UUID on, int zcc, List<Stuck> stuck) {
            this.on = on;
            this.zcc = zcc;
            this.stuck = stuck;
        }
    }

    private Stickers() {
    }

    private Stickers(final Stickers stickers) {
        this.dealt.putAll(stickers.dealt);
        this.stuck.addAll(stickers.stuck);
        this.lost.addAll(stickers.lost);
    }

    @Override
    public Stickers copy() {
        return new Stickers(this);
    }

    private static Stickers of(Game game) {
        return (Stickers) game.getState().getValue(KEY);
    }

    // Before the game

    /** Says which sheets a player has with them, before the game starts. */
    public static void bring(UUID playerId, List<String> names) {
        BROUGHT.put(playerId, new ArrayList<>(names));
    }

    /**
     * Rule 123.2a: three sheets for each player, at random from those they brought. Who brought none
     * has all of them to draw from, as anybody would who had thought of it. Nothing happens in a game
     * that has no use for them.
     */
    public static void deal(Game game) {
        boolean wanted = !BROUGHT.isEmpty();
        if (!wanted) {
            for (Card card : game.getCards()) {
                if (card instanceof UsesStickers) {
                    wanted = true;
                    break;
                }
            }
        }
        if (wanted) {
            dealAll(game);
        }
    }

    private static Stickers dealAll(Game game) {
        Stickers all = new Stickers();
        for (Player player : game.getState().getPlayers().values()) {
            List<StickerSheet> from = new ArrayList<>();
            List<String> names = BROUGHT.get(player.getId());
            if (names != null) {
                for (String name : names) {
                    StickerSheet sheet = StickerSheet.named(name);
                    if (sheet != null && !from.contains(sheet)) {
                        from.add(sheet);
                    }
                }
            }
            if (from.isEmpty()) {
                from.addAll(StickerSheet.all());
            }
            List<StickerSheet> three = new ArrayList<>();
            List<String> said = new ArrayList<>();
            while (three.size() < 3 && !from.isEmpty()) {
                StickerSheet sheet = from.remove(from.size() == 1 ? 0 : RandomUtil.nextInt(from.size()));
                three.add(sheet);
                said.add(sheet.getName());
            }
            all.dealt.put(player.getId(), three);
            game.informPlayers(player.getLogName() + " has the sticker sheets " + CardUtil.concatWithAnd(said));
        }
        game.getState().setValue(KEY, all);
        return all;
    }

    // What there is

    /** Everything that is stuck on something, the oldest first. */
    public List<Stuck> getStuck() {
        return new ArrayList<>(stuck);
    }

    /** The sheets a player drew stickers from. */
    public static List<StickerSheet> sheets(UUID playerId, Game game) {
        Stickers all = of(game);
        List<StickerSheet> sheets = all == null ? null : all.dealt.get(playerId);
        return sheets == null ? new ArrayList<>() : sheets;
    }

    /** What is stuck on a card, a permanent or a spell, the oldest first. */
    public static List<Stuck> on(UUID id, Game game) {
        List<Stuck> found = new ArrayList<>();
        Stickers all = of(game);
        if (all != null && !all.stuck.isEmpty()) {
            UUID on = main(id, game);
            for (Stuck s : all.stuck) {
                if (s.getOn().equals(on)) {
                    found.add(s);
                }
            }
        }
        return found;
    }

    /** The stickers of one kind on something. */
    public static List<Sticker> on(UUID id, StickerKind kind, Game game) {
        return only(kind, on(id, game));
    }

    /** The stickers of one kind on what an ability is of, or that were on it when it lost them. */
    public static List<Sticker> onSource(Ability source, StickerKind kind, Game game) {
        Stickers all = of(game);
        int zcc = source.getStackMomentSourceZCC();
        if (all != null && zcc > 0) {
            UUID on = main(source.getSourceId(), game);
            for (Lost l : all.lost) {
                if (l.on.equals(on) && l.zcc >= zcc) {
                    return only(kind, l.stuck);
                }
            }
        }
        return on(source.getSourceId(), kind, game);
    }

    private static List<Sticker> only(StickerKind kind, List<Stuck> all) {
        List<Sticker> found = new ArrayList<>();
        for (Stuck s : all) {
            if (s.getSticker().getKind() == kind) {
                found.add(s.getSticker());
            }
        }
        return found;
    }

    /** Every sticker of a kind that is on something. */
    public static List<Stuck> all(StickerKind kind, Game game) {
        List<Stuck> found = new ArrayList<>();
        Stickers all = of(game);
        if (all != null) {
            for (Stuck s : all.stuck) {
                if (s.getSticker().getKind() == kind && isStuck(s.getId(), game)) {
                    found.add(s);
                }
            }
        }
        return found;
    }

    static boolean isStuck(UUID stuckId, Game game) {
        Stickers all = of(game);
        if (all != null) {
            for (Stuck s : all.stuck) {
                if (s.getId().equals(stuckId)) {
                    // One on a token goes when the token does.
                    return game.getCard(s.getOn()) != null || game.getPermanent(s.getOn()) != null;
                }
            }
        }
        return false;
    }

    /** A card by its whole and not by a face of it, a spell by its card. Anything else goes by its own id. */
    private static UUID main(UUID id, Game game) {
        Card card = game.getCard(id);
        if (card == null) {
            Spell spell = game.getSpell(id);
            card = spell == null ? null : spell.getCard();
        }
        return card == null ? id : card.getMainCard().getId();
    }

    /** What is on the battlefield of a card, or a token, unless it is phased out. */
    public static Permanent permanent(UUID on, Game game) {
        Permanent permanent = game.getPermanent(on);
        if (permanent == null) {
            Card card = game.getCard(on);
            permanent = card == null ? null : CardUtil.getPermanentFromCardPutToBattlefield(card, game);
        }
        return permanent == null || !permanent.isPhasedIn() ? null : permanent;
    }

    // Names

    /**
     * Rule 123.6: the name with a sticker's words in it, after so many of its own. A blank to fill is
     * no word, and what fills it takes its place.
     */
    static String named(String name, String words, int before) {
        int blank = name.indexOf("_____");
        if (blank >= 0) {
            return name.substring(0, blank) + words + name.substring(blank + 5);
        }
        List<String> all = words(name);
        all.add(Math.min(before, all.size()), words);
        return String.join(" ", all);
    }

    private static List<String> words(String name) {
        List<String> all = new ArrayList<>();
        for (String word : name.split(" ")) {
            if (!word.isEmpty()) {
                all.add(word);
            }
        }
        return all;
    }

    // Putting them on

    /**
     * Asks whoever controls an ability whether they put a sticker on something, and which.
     *
     * @param kind only stickers of this kind, or null for any
     * @return the sticker that was put there, or null
     */
    public static Sticker mayPut(StickerKind kind, Card to, Ability source, Game game) {
        return mayPut(kind, -1, to, source, game);
    }

    /** The same without paying tickets, for stickers that cost up to so many. */
    public static Sticker mayPutFree(StickerKind kind, int most, Card to, Ability source, Game game) {
        return mayPut(kind, most, to, source, game);
    }

    private static Sticker mayPut(StickerKind kind, int free, Card to, Ability source, Game game) {
        Player player = game.getPlayer(source.getControllerId());
        // Rule 123.3b: never on what somebody else owns.
        if (player == null || to == null || !to.isOwnedBy(player.getId())) {
            return null;
        }
        List<Sticker> choices = choices(player, kind, free, game);
        if (choices.isEmpty()) {
            return null;
        }
        Sticker sticker;
        if (Computers.decides(player)) {
            sticker = best(choices, to, game);
        } else {
            Choice choice = new ChoiceImpl(false);
            choice.setMessage("Choose a sticker to put on " + to.getIdName());
            Map<String, String> keys = new LinkedHashMap<>();
            for (Sticker s : choices) {
                keys.put(s.getKey(), s.describe());
            }
            choice.setKeyChoices(keys);
            if (!player.choose(Outcome.Benefit, choice, game) || choice.getChoiceKey() == null) {
                return null;
            }
            sticker = null;
            for (Sticker s : choices) {
                if (s.getKey().equals(choice.getChoiceKey())) {
                    sticker = s;
                }
            }
        }
        if (sticker == null) {
            return null;
        }
        if (free < 0 && sticker.getCost() > 0) {
            player.loseCounters(CounterType.TICKET.getName(), sticker.getCost(), source, game);
        }
        put(player, sticker, to, source, game);
        return sticker;
    }

    /** The same, for one permanent of the player's choice. */
    public static Sticker mayPutOnOne(StickerKind kind, FilterPermanent filter, Ability source, Game game) {
        Player player = game.getPlayer(source.getControllerId());
        if (player == null) {
            return null;
        }
        List<Sticker> choices = choices(player, kind, -1, game);
        List<Permanent> permanents = game.getBattlefield().getActivePermanents(filter, player.getId(), source, game);
        if (choices.isEmpty() || permanents.isEmpty()) {
            return null;
        }
        Permanent to = null;
        if (Computers.decides(player)) {
            int most = Integer.MIN_VALUE;
            for (Permanent permanent : permanents) {
                int worth = worth(best(choices, permanent, game), permanent, game);
                if (worth > most && permanent.isOwnedBy(player.getId())) {
                    most = worth;
                    to = permanent;
                }
            }
        } else {
            TargetPermanent target = new TargetPermanent(0, 1, filter, true);
            player.choose(Outcome.Benefit, target, source, game);
            to = game.getPermanent(target.getFirstTarget());
        }
        return mayPut(kind, -1, to, source, game);
    }

    /** Rule 123.3: those on the player's sheets that are on nothing they own, and that they can pay for. */
    private static List<Sticker> choices(Player player, StickerKind kind, int free, Game game) {
        Stickers all = of(game);
        if (all == null) {
            all = dealAll(game);
        }
        List<Sticker> used = new ArrayList<>();
        for (Stuck s : all.stuck) {
            if (s.getOwner().equals(player.getId()) && isStuck(s.getId(), game)) {
                used.add(s.getSticker());
            }
        }
        int tickets = free < 0 ? player.getCountersCount(CounterType.TICKET) : free;
        List<Sticker> choices = new ArrayList<>();
        for (StickerSheet sheet : sheets(player.getId(), game)) {
            boolean art = false;
            for (Sticker sticker : sheet.getStickers()) {
                if (kind != null && sticker.getKind() != kind || used.contains(sticker) || sticker.getCost() > tickets) {
                    continue;
                }
                // The pictures make no difference, so one of a sheet stands for them all.
                if (sticker.getKind() == StickerKind.ART) {
                    if (art) {
                        continue;
                    }
                    art = true;
                }
                choices.add(sticker);
            }
        }
        // Names with the most vowels first, as that is what is mostly asked of them.
        choices.sort((a, b) -> a.getKind() != b.getKind()
                ? a.getKind().compareTo(b.getKind())
                : Integer.compare(b.uniqueVowels(), a.uniqueVowels()));
        return choices;
    }

    private static int worth(Sticker sticker, Card to, Game game) {
        switch (sticker.getKind()) {
            case SIZE:
                return to.isCreature(game)
                        ? 2 * (sticker.getPower() + sticker.getToughness() - to.getPower().getValue() - to.getToughness().getValue())
                        : -1;
            case ABILITY:
                return 3 * sticker.getCost();
            case NAME:
                return sticker.uniqueVowels();
            default:
                return 0;
        }
    }

    /** What a computer player takes. */
    private static Sticker best(List<Sticker> choices, Card to, Game game) {
        Sticker best = null;
        for (Sticker sticker : choices) {
            if (best == null || worth(sticker, to, game) > worth(best, to, game)) {
                best = sticker;
            }
        }
        return best;
    }

    private static void put(Player player, Sticker sticker, Card to, Ability source, Game game) {
        int before = 0;
        if (sticker.getKind() == StickerKind.NAME) {
            before = before(player, sticker, to, game);
        }
        Stickers all = of(game);
        all.stick(new Stuck(UUID.randomUUID(), sticker, main(to.getId(), game), player.getId(), before), game);
        game.informPlayers(player.getLogName() + " puts "
                + (sticker.getKind() == StickerKind.ART ? "an art sticker" : "the " + sticker.getKind() + " sticker " + sticker.getText())
                + " on " + to.getLogName());
        game.fireEvent(GameEvent.getEvent(GameEvent.EventType.CUSTOM_EVENT, to.getId(), source, player.getId(),
                EVENT + sticker.getKind().name(), 0));
    }

    /** Rule 123.6b: whoever controls the thing says where in its name the sticker goes. */
    private static int before(Player owner, Sticker sticker, Card to, Game game) {
        String name = to.getName();
        int blank = name.indexOf("_____");
        if (blank >= 0) {
            // It could go elsewhere by the rules, but this is where anyone would put it.
            return words(name.substring(0, blank)).size();
        }
        int words = words(name).size();
        Player player = to instanceof Permanent ? game.getPlayer(((Permanent) to).getControllerId()) : owner;
        if (words == 0 || player == null || Computers.decides(player)) {
            return 0;
        }
        Choice choice = new ChoiceImpl(true);
        choice.setMessage("Choose where " + sticker.getText() + " goes in the name");
        Map<String, String> keys = new LinkedHashMap<>();
        for (int i = 0; i <= words; i++) {
            keys.put(String.valueOf(i), named(name, sticker.getText(), i));
        }
        choice.setKeyChoices(keys);
        if (!player.choose(Outcome.Benefit, choice, game) || choice.getChoiceKey() == null) {
            return 0;
        }
        return Integer.parseInt(choice.getChoiceKey());
    }

    private void stick(Stuck s, Game game) {
        stuck.add(s);
        if (s.getSticker().getKind() != StickerKind.ART) {
            Ability source = new SimpleStaticAbility(Zone.ALL, new InfoEffect(""));
            source.setSourceId(s.getOn());
            source.setControllerId(s.getOwner());
            game.addEffect(new StickerEffect(s), source);
        }
    }

    /**
     * Rule 123.5: a card that goes to a hand or a library loses its stickers, and they can be used again.
     * Everywhere else they stay on it, and are younger than whatever it met there (613.7k). Called for
     * each card that is put into a zone.
     */
    public static void moved(UUID id, Zone to, Game game) {
        List<Stuck> mine = on(id, game);
        if (mine.isEmpty()) {
            return;
        }
        Stickers all = of(game);
        all.stuck.removeAll(mine);
        if (to == Zone.HAND || to == Zone.LIBRARY || game.getCard(id) == null) {
            UUID on = mine.get(0).getOn();
            // A card counts as another object already. A token does not.
            all.lost.add(new Lost(on, game.getState().getZoneChangeCounter(on) - (game.getCard(id) == null ? 0 : 1), mine));
            return;
        }
        for (Stuck s : mine) {
            all.stick(new Stuck(UUID.randomUUID(), s.getSticker(), s.getOn(), s.getOwner(), s.getBefore()), game);
        }
    }
}
