package convoke.stickers;

import convoke.rules.Computers;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import java.util.TreeSet;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.ReplacementEffectImpl;
import mage.choices.Choice;
import mage.choices.ChoiceImpl;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.events.RollDiceEvent;
import mage.players.Player;

/** For the sticker that has a player roll one more die, of which its controller ignores one. */
public final class Dice {

    private Dice() {
    }

    /**
     * Which of some rolls is ignored. PlayerImpl asks this instead of looking for the lowest itself.
     *
     * @param turn how many have been ignored before this one
     */
    public static int ignored(RollDiceEvent event, List<Object> results, int turn, Game game) {
        Set<Integer> rolls = new TreeSet<>();
        for (Object result : results) {
            rolls.add((Integer) result);
        }
        if (rolls.isEmpty()) {
            return 0;
        }
        int lowest = rolls.iterator().next();
        // Whoever has a say is written on the event.
        String[] choosers = event.getData() == null ? new String[0] : event.getData().split(",");
        if (turn >= choosers.length || rolls.size() == 1) {
            return lowest;
        }
        Player player = game.getPlayer(UUID.fromString(choosers[turn]));
        if (player == null) {
            return lowest;
        }
        if (Computers.decides(player)) {
            int highest = lowest;
            for (int roll : rolls) {
                highest = roll;
            }
            return player.getId().equals(event.getTargetId()) ? lowest : highest;
        }
        Choice choice = new ChoiceImpl(true);
        choice.setMessage("Choose a roll to ignore");
        Set<String> texts = new LinkedHashSet<>();
        for (int roll : rolls) {
            texts.add(String.valueOf(roll));
        }
        choice.setChoices(texts);
        return player.choose(Outcome.Benefit, choice, game) ? Integer.parseInt(choice.getChoice()) : lowest;
    }

    /** Who chooses which roll of the planar die counts: PlayerImpl asks. It is whoever added the last one, if anybody did. */
    public static Player chooser(Player roller, RollDiceEvent event, Game game) {
        String choosers = event.getData();
        Player player = choosers == null ? null : game.getPlayer(UUID.fromString(choosers.substring(choosers.lastIndexOf(',') + 1)));
        return player == null ? roller : player;
    }

    public static class OneMoreEffect extends ReplacementEffectImpl {

        public OneMoreEffect() {
            super(Duration.EndOfTurn, Outcome.Benefit);
            staticText = "The next time target player would roll one or more dice this turn, instead they roll that many "
                    + "dice plus one, then you choose one of those rolls to ignore";
        }

        private OneMoreEffect(final OneMoreEffect effect) {
            super(effect);
        }

        @Override
        public OneMoreEffect copy() {
            return new OneMoreEffect(this);
        }

        @Override
        public boolean checksEventType(GameEvent event, Game game) {
            return event.getType() == GameEvent.EventType.ROLL_DICE;
        }

        @Override
        public boolean applies(GameEvent event, Ability source, Game game) {
            // The planar die is one as well.
            return event.getTargetId().equals(getTargetPointer().getFirst(game, source));
        }

        @Override
        public boolean replaceEvent(GameEvent event, Ability source, Game game) {
            RollDiceEvent roll = (RollDiceEvent) event;
            roll.incAmount(1);
            roll.incIgnoreLowestAmount(1);
            String chooser = source.getControllerId().toString();
            roll.setData(roll.getData() == null ? chooser : roll.getData() + "," + chooser);
            discard();
            return false;
        }
    }
}
