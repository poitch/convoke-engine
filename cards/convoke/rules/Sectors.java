package convoke.rules;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.UUID;
import mage.choices.Choice;
import mage.choices.ChoiceImpl;
import mage.constants.Outcome;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.util.CardUtil;
import mage.util.RandomUtil;

/** The sectors that space sculptor divides the battlefield into, and which creature is in which. */
public final class Sectors {

    private static final String[] NAMES = {"alpha", "beta", "gamma"};

    private Sectors() {
    }

    private static String key(Permanent permanent, Game game) {
        return "sector " + permanent.getId() + permanent.getZoneChangeCounter(game);
    }

    /** The sector a creature is in, or null. */
    public static String of(Permanent permanent, Game game) {
        return permanent == null || !permanent.isCreature(game) ? null : (String) game.getState().getValue(key(permanent, game));
    }

    public static List<Permanent> creatures(String sector, Game game) {
        List<Permanent> creatures = new ArrayList<>();
        for (Permanent permanent : game.getBattlefield().getAllActivePermanents()) {
            if (sector.equals(of(permanent, game))) {
                creatures.add(permanent);
            }
        }
        return creatures;
    }

    public static String choose(Player player, String message, Game game) {
        if (player.isComputer()) {
            return NAMES[RandomUtil.nextInt(NAMES.length)];
        }
        Choice choice = new ChoiceImpl(true);
        choice.setMessage(message);
        choice.setChoices(new LinkedHashSet<>(Arrays.asList(NAMES)));
        return player.choose(Outcome.Neutral, choice, game) && choice.getChoice() != null ? choice.getChoice() : NAMES[0];
    }

    /** A state-based action: who controls a creature that is in no sector assigns it to one. GameImpl asks each time. */
    public static boolean assign(Game game) {
        if (game.getState().getWatcher(SpaceSculptorWatcher.class) == null) {
            return false;
        }
        Permanent sculptor = null;
        for (Permanent permanent : game.getBattlefield().getAllActivePermanents()) {
            if (permanent.getAbilities(game).containsClass(SpaceSculptorAbility.class)) {
                sculptor = permanent;
                break;
            }
        }
        boolean assigned = false;
        List<UUID> players = new ArrayList<>();
        if (sculptor != null) {
            for (UUID playerId : game.getState().getPlayersInRange(sculptor.getControllerId(), game)) {
                if (!playerId.equals(sculptor.getControllerId())) {
                    players.add(playerId);
                }
            }
            players.add(sculptor.getControllerId());
        }
        for (UUID playerId : players) {
            Player player = game.getPlayer(playerId);
            for (Permanent permanent : game.getBattlefield().getAllActivePermanents(playerId)) {
                if (player == null || !permanent.isCreature(game) || of(permanent, game) != null) {
                    continue;
                }
                String sector = choose(player, "Choose a sector for " + permanent.getLogName(), game);
                game.getState().setValue(key(permanent, game), sector);
                permanent.addInfo("sector", CardUtil.addToolTipMarkTags("In the " + sector + " sector"), game);
                game.informPlayers(player.getLogName() + " assigns " + permanent.getLogName() + " to the " + sector + " sector");
                assigned = true;
            }
        }
        if (sculptor == null) {
            // With nothing left that divides the battlefield there are no sectors.
            for (Permanent permanent : game.getBattlefield().getAllActivePermanents()) {
                if (game.getState().getValue(key(permanent, game)) != null) {
                    game.getState().setValue(key(permanent, game), null);
                    permanent.addInfo("sector", null, game);
                }
            }
        }
        return assigned;
    }
}
