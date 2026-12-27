package convoke.rules;

import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.UUID;
import mage.abilities.Mode;
import mage.abilities.SpellAbility;
import mage.abilities.effects.Effect;
import mage.abilities.effects.common.DestroyAllEffect;
import mage.abilities.effects.common.DestroyTargetEffect;
import mage.constants.SubType;
import mage.filter.StaticFilters;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.game.stack.Spell;
import mage.target.Target;

/**
 * Whether a spell would destroy a land of a player. What destroys its targets, or all that a filter lets through, says
 * which those are. Many cards have an effect of their own, though, and of those nothing tells before it happens. So
 * for them this reads what the spell says it destroys, and compares that with its targets and with the lands.
 */
public final class WouldDestroy {

    private WouldDestroy() {
    }

    public static boolean aLand(Spell spell, UUID playerId, Game game) {
        List<Permanent> lands = game.getBattlefield().getAllActivePermanents(StaticFilters.FILTER_LAND, playerId, game);
        for (SpellAbility each : spell.getSpellAbilities()) {
            SpellAbility ability = each.copy();
            for (UUID modeId : each.getModes().getSelectedModes()) {
                // An effect finds the targets of the mode that is active.
                ability.getModes().setActiveMode(modeId);
                Mode mode = ability.getModes().get(modeId);
                Set<UUID> targets = new HashSet<>();
                for (Target target : mode.getTargets()) {
                    targets.addAll(target.getTargets());
                }
                for (Effect effect : mode.getEffects()) {
                    if (effect instanceof DestroyTargetEffect) {
                        List<UUID> destroyed = effect.getTargetPointer().getTargets(game, ability);
                        if (lands.stream().anyMatch(land -> destroyed.contains(land.getId()))) {
                            return true;
                        }
                        continue;
                    }
                    if (effect instanceof DestroyAllEffect) {
                        List<Permanent> destroyed = game.getBattlefield().getActivePermanents(
                                ((DestroyAllEffect) effect).filter, ability.getControllerId(), ability, game
                        );
                        if (lands.stream().anyMatch(land -> destroyed.stream().anyMatch(one -> one.getId().equals(land.getId())))) {
                            return true;
                        }
                        continue;
                    }
                    String text = effect.getText(mode);
                    if (text == null) {
                        continue;
                    }
                    for (String sentence : text.toLowerCase(Locale.ENGLISH).split("\\.")) {
                        int at = sentence.indexOf("destroy ");
                        if (at < 0) {
                            continue;
                        }
                        String what = sentence.substring(at + 8);
                        boolean all = what.startsWith("all ") || what.startsWith("each ") || what.startsWith("every ");
                        for (Permanent land : lands) {
                            if ((all || targets.contains(land.getId())) && fits(land, what, game)) {
                                return true;
                            }
                        }
                    }
                }
            }
        }
        return false;
    }

    private static boolean fits(Permanent land, String what, Game game) {
        // What follows a comma is another thing that is destroyed, or something else that happens.
        boolean named = false;
        for (String word : what.split("[^a-z]+")) {
            String one = word.endsWith("s") && !word.equals("plains") ? word.substring(0, word.length() - 1) : word;
            switch (one) {
                case "permanent":
                    return true;
                case "land":
                    if (!what.contains("nonbasic land") || !land.isBasic(game)) {
                        return true;
                    }
                    named = true;
                    break;
                case "artifact":
                    if (land.isArtifact(game)) {
                        return true;
                    }
                    named = true;
                    break;
                case "creature":
                    if (land.isCreature(game)) {
                        return true;
                    }
                    named = true;
                    break;
                case "enchantment":
                    if (land.isEnchantment(game)) {
                        return true;
                    }
                    named = true;
                    break;
                case "planeswalker":
                case "nonland":
                    if (one.equals("nonland")) {
                        return false;
                    }
                    named = true;
                    break;
                default:
                    for (SubType subType : SubType.getLandTypes()) {
                        if (subType.getDescription().toLowerCase(Locale.ENGLISH).equals(one)) {
                            if (land.hasSubtype(subType, game)) {
                                return true;
                            }
                            named = true;
                        }
                    }
            }
        }
        // "Destroy it", and it is the land that was the target.
        return !named;
    }
}
