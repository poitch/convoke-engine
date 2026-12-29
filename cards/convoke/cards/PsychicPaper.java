// WHO 181 UNCOMMON Psychic Paper
// WHO 786 UNCOMMON Psychic Paper
package convoke.cards;

import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.costs.mana.GenericManaCost;
import mage.abilities.effects.BecomesAttachedToCreatureSourceEffect;
import mage.abilities.effects.ContinuousEffectImpl;
import mage.abilities.effects.common.ChooseACardNameEffect;
import mage.abilities.effects.common.ChooseCreatureTypeEffect;
import mage.abilities.effects.common.combat.CantBeBlockedAttachedEffect;
import mage.abilities.effects.common.continuous.GainAbilityAttachedEffect;
import mage.abilities.keyword.EquipAbility;
import mage.abilities.keyword.WardAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.AttachmentType;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Layer;
import mage.constants.Outcome;
import mage.constants.SubLayer;
import mage.constants.SubType;
import mage.game.Game;
import mage.game.permanent.Permanent;

public final class PsychicPaper extends CardImpl {

    public PsychicPaper(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "{2}");
        this.subtype.add(SubType.EQUIPMENT);

        // As this Equipment becomes attached to a creature, choose a creature card name and a creature type.
        BecomesAttachedToCreatureSourceEffect effect = new BecomesAttachedToCreatureSourceEffect(
                new ChooseACardNameEffect(ChooseACardNameEffect.TypeOfName.CREATURE_NAME),
                "As {this} becomes attached to a creature, choose a creature card name and a creature type"
        );
        effect.addEffect(new ChooseCreatureTypeEffect(Outcome.Neutral));
        this.addAbility(new SimpleStaticAbility(effect));

        // Equipped creature has ward {1}, it can't be blocked, and its name and creature type are the last chosen name and creature type.
        Ability ability = new SimpleStaticAbility(new GainAbilityAttachedEffect(
                new WardAbility(new GenericManaCost(1), false), AttachmentType.EQUIPMENT, Duration.WhileOnBattlefield,
                "Equipped creature has ward {1}"
        ));
        ability.addEffect(new CantBeBlockedAttachedEffect(AttachmentType.EQUIPMENT).setText(", it can't be blocked"));
        ability.addEffect(new PsychicPaperEffect());
        this.addAbility(ability);

        // Equip {2}
        this.addAbility(new EquipAbility(2));
    }

    private PsychicPaper(final PsychicPaper card) {
        super(card);
    }

    @Override
    public PsychicPaper copy() {
        return new PsychicPaper(this);
    }
}

class PsychicPaperEffect extends ContinuousEffectImpl {

    PsychicPaperEffect() {
        super(Duration.WhileOnBattlefield, Outcome.Neutral);
        staticText = ", and its name and creature type are the last chosen name and creature type";
    }

    private PsychicPaperEffect(final PsychicPaperEffect effect) {
        super(effect);
    }

    @Override
    public PsychicPaperEffect copy() {
        return new PsychicPaperEffect(this);
    }

    @Override
    public boolean apply(Layer layer, SubLayer sublayer, Ability source, Game game) {
        Permanent paper = game.getPermanent(source.getSourceId());
        Permanent creature = paper == null ? null : game.getPermanent(paper.getAttachedTo());
        if (creature == null) {
            return false;
        }
        if (layer == Layer.TextChangingEffects_3) {
            Object name = game.getState().getValue(source.getSourceId().toString() + ChooseACardNameEffect.INFO_KEY);
            if (name != null) {
                creature.setName(name.toString());
            }
            return name != null;
        }
        SubType type = ChooseCreatureTypeEffect.getChosenCreatureType(source.getSourceId(), game);
        if (type == null) {
            return false;
        }
        creature.removeAllCreatureTypes(game);
        creature.addSubType(game, type);
        return true;
    }

    @Override
    public boolean apply(Game game, Ability source) {
        return false;
    }

    @Override
    public boolean hasLayer(Layer layer) {
        return layer == Layer.TextChangingEffects_3 || layer == Layer.TypeChangingEffects_4;
    }
}
