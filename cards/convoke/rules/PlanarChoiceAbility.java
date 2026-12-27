package convoke.rules;

import java.util.Arrays;
import java.util.LinkedHashSet;
import java.util.List;
import mage.abilities.StaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.choices.Choice;
import mage.choices.ChoiceImpl;
import mage.constants.Outcome;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.command.Plane;
import mage.game.permanent.Permanent;
import mage.players.Player;

/** If you would planeswalk, you look at two planes and choose which one it is. */
public class PlanarChoiceAbility extends StaticAbility {

    public PlanarChoiceAbility() {
        super(Zone.BATTLEFIELD, new InfoEffect("If you would planeswalk, instead look at the top two cards of your planar deck, "
                + "put one on the bottom of your planar deck and the other on top, then planeswalk"));
    }

    private PlanarChoiceAbility(final PlanarChoiceAbility ability) {
        super(ability);
    }

    @Override
    public PlanarChoiceAbility copy() {
        return new PlanarChoiceAbility(this);
    }

    /**
     * The plane that a player goes to: PlaneswalkEffect asks here, and again if it has been there. Its planar deck
     * has no order, so the top two are any two that were not seen yet.
     */
    public static Plane next(Player player, List<String> seen, Game game) {
        boolean chooses = false;
        for (Permanent permanent : game.getBattlefield().getAllActivePermanents(player.getId())) {
            chooses |= permanent.getAbilities(game).containsClass(PlanarChoiceAbility.class);
        }
        Plane first = Plane.createRandomPlane();
        if (!chooses || first == null || seen.contains(first.getName())) {
            return first;
        }
        // Without a second one after so many tries, there is none left.
        for (int i = 0; i < 500; i++) {
            Plane second = Plane.createRandomPlane();
            if (second == null || seen.contains(second.getName()) || second.getName().equals(first.getName())) {
                continue;
            }
            Choice choice = new ChoiceImpl(true);
            choice.setMessage("Choose the plane to go to. The other goes to the bottom of your planar deck");
            choice.setChoices(new LinkedHashSet<>(Arrays.asList(first.getName(), second.getName())));
            player.choose(Outcome.Benefit, choice, game);
            return second.getName().equals(choice.getChoice()) ? second : first;
        }
        return first;
    }
}
