package convoke.rules;

import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.UUID;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.SpellAbility;
import mage.abilities.effects.ContinuousEffectImpl;
import mage.constants.Duration;
import mage.constants.Layer;
import mage.constants.Outcome;
import mage.constants.SubLayer;
import mage.game.Game;
import mage.game.permanent.Permanent;

/** The text boxes of two creatures are exchanged. */
public class ExchangeTextEffect extends ContinuousEffectImpl {

    /** What stands in the text box of each now. It keeps that even when the other is gone. */
    private final List<List<Ability>> boxes = new ArrayList<>();

    public ExchangeTextEffect(Duration duration, MageObjectReference one, MageObjectReference other) {
        super(duration, Layer.TextChangingEffects_3, SubLayer.NA, Outcome.Neutral);
        affectedObjectList.add(one);
        affectedObjectList.add(other);
    }

    private ExchangeTextEffect(final ExchangeTextEffect effect) {
        super(effect);
        for (List<Ability> box : effect.boxes) {
            List<Ability> copy = new ArrayList<>();
            for (Ability ability : box) {
                copy.add(ability.copy());
            }
            this.boxes.add(copy);
        }
    }

    @Override
    public ExchangeTextEffect copy() {
        return new ExchangeTextEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Permanent[] creatures = {affectedObjectList.get(0).getPermanent(game), affectedObjectList.get(1).getPermanent(game)};
        if (boxes.isEmpty() ? creatures[0] == null || creatures[1] == null : creatures[0] == null && creatures[1] == null) {
            // One of them may still be entering.
            for (MageObjectReference creature : affectedObjectList) {
                if (game.getPermanentEntering(creature.getSourceId()) != null) {
                    return false;
                }
            }
            discard();
            return false;
        }
        if (boxes.isEmpty()) {
            // At this moment they have what is printed on them, or on what they are copies of.
            for (int i = 1; i >= 0; i--) {
                List<Ability> box = new ArrayList<>();
                // Some come with another, and are given together with it.
                Set<UUID> parts = new HashSet<>();
                for (Ability ability : creatures[i].getAbilities()) {
                    for (Ability part : ability.getSubAbilities()) {
                        parts.add(part.getOriginalId());
                    }
                }
                for (Ability ability : creatures[i].getAbilities()) {
                    if (!(ability instanceof SpellAbility) && !parts.contains(ability.getOriginalId())) {
                        box.add(ability.copy());
                    }
                }
                boxes.add(box);
            }
        }
        for (int i = 0; i < 2; i++) {
            if (creatures[i] != null) {
                creatures[i].removeAllAbilities(source.getSourceId(), game);
                for (Ability ability : boxes.get(i)) {
                    creatures[i].addAbility(ability, source.getSourceId(), game);
                }
            }
        }
        return true;
    }
}
