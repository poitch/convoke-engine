package convoke.rules;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import mage.Mana;
import mage.ObjectColor;
import mage.abilities.Ability;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.effects.Effect;
import mage.abilities.effects.mana.ManaEffect;
import mage.abilities.mana.ActivatedManaAbilityImpl;
import mage.choices.Choice;
import mage.choices.ChoiceImpl;
import mage.constants.ColoredManaSymbol;
import mage.constants.Outcome;
import mage.constants.Zone;
import mage.game.Game;
import mage.players.Player;

/** {T}: Add one mana of either of the circled colors. */
public class CircledColorsManaAbility extends ActivatedManaAbilityImpl {

    public CircledColorsManaAbility() {
        super(Zone.BATTLEFIELD, new CircledColorsManaEffect(), new TapSourceCost());
    }

    private CircledColorsManaAbility(final CircledColorsManaAbility ability) {
        super(ability);
    }

    @Override
    public CircledColorsManaAbility copy() {
        return new CircledColorsManaAbility(this);
    }

    /** Before the game: the colors on the card, as letters. */
    void circle(String colors) {
        for (Effect effect : getEffects()) {
            ((CircledColorsManaEffect) effect).colors = colors;
        }
    }

    private static class CircledColorsManaEffect extends ManaEffect {

        private String colors = "";

        private CircledColorsManaEffect() {
            super();
            this.staticText = "Add one mana of either of the circled colors";
        }

        private CircledColorsManaEffect(final CircledColorsManaEffect effect) {
            super(effect);
            this.colors = effect.colors;
        }

        @Override
        public CircledColorsManaEffect copy() {
            return new CircledColorsManaEffect(this);
        }

        @Override
        public List<Mana> getNetMana(Game game, Ability source) {
            List<Mana> mana = new ArrayList<>();
            for (char color : colors.toCharArray()) {
                mana.add(new Mana(ColoredManaSymbol.lookup(color)));
            }
            return mana;
        }

        @Override
        public Mana produceMana(Game game, Ability source) {
            Player player = game == null ? null : game.getPlayer(source.getControllerId());
            if (player == null || colors.isEmpty()) {
                return new Mana();
            }
            Choice choice = new ChoiceImpl(false).setManaColorChoice(true);
            choice.setMessage("Pick a mana color");
            Map<String, Character> names = new LinkedHashMap<>();
            for (char color : colors.toCharArray()) {
                names.put(new ObjectColor(String.valueOf(color)).getDescription().substring(0, 1).toUpperCase() + new ObjectColor(String.valueOf(color)).getDescription().substring(1), color);
            }
            choice.setChoices(names.keySet());
            if (!player.choose(Outcome.PutManaInPool, choice, game) || choice.getChoice() == null) {
                return new Mana();
            }
            return new Mana(ColoredManaSymbol.lookup(names.get(choice.getChoice())));
        }
    }
}
