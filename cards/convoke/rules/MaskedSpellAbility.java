package convoke.rules;

import java.util.UUID;
import mage.ApprovingObject;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.SpellAbility;
import mage.abilities.costs.Cost;
import mage.abilities.costs.Costs;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.effects.ReplacementEffectImpl;
import mage.abilities.effects.common.continuous.BecomesFaceDownCreatureEffect;
import mage.abilities.keyword.MorphAbility;
import mage.cards.Card;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SpellAbilityCastMode;
import mage.constants.SpellAbilityType;
import mage.constants.TimingRule;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.players.Player;

/** Casts a creature card face down, for nothing. */
public class MaskedSpellAbility extends SpellAbility {

    private MaskedSpellAbility(Card card, UUID controllerId) {
        super(new ManaCostsImpl<>(""), card.getName());
        this.timing = TimingRule.SORCERY;
        this.setSpellAbilityCastMode(SpellAbilityCastMode.MORPH);
        this.setSpellAbilityType(SpellAbilityType.BASE_ALTERNATE);
        this.setSourceId(card.getId());
        this.setControllerId(controllerId);
    }

    private MaskedSpellAbility(final MaskedSpellAbility ability) {
        super(ability);
    }

    @Override
    public MaskedSpellAbility copy() {
        return new MaskedSpellAbility(this);
    }

    public static boolean cast(Card whole, Player player, Ability source, Game game) {
        // What lies face down, and what it is once it is turned up, is the front face of a card with two.
        Card card = BecomesFaceDownCreatureEffect.findDefaultCardSideForFaceDown(game, whole);
        String key = "PlayFromNotOwnHandZone" + card.getId();
        game.getState().setValue(key, Boolean.TRUE);
        boolean cast = player.cast(new MaskedSpellAbility(card, player.getId()), game, true, new ApprovingObject(source, game));
        game.getState().setValue(key, null);
        if (!cast) {
            return false;
        }
        // It may have morph as well, and then it can be turned face up the usual way.
        Costs<Cost> costs = null;
        for (Ability ability : card.getAbilities(game)) {
            if (ability instanceof MorphAbility) {
                costs = ((MorphAbility) ability).getFaceUpCosts();
            }
        }
        int zcc = game.getState().getZoneChangeCounter(card.getId()) + 1;
        MageObjectReference creature = new MageObjectReference(card.getId(), zcc, game);
        Masks.put(card.getId(), zcc, game);
        game.addEffect(new BecomesFaceDownCreatureEffect(costs, creature, Duration.Custom, BecomesFaceDownCreatureEffect.FaceDownType.MANUAL), source);
        game.addEffect(new UnmaskEffect(creature), source);
        return true;
    }
}

class UnmaskEffect extends ReplacementEffectImpl {

    private final MageObjectReference creature;

    UnmaskEffect(MageObjectReference creature) {
        super(Duration.Custom, Outcome.Neutral);
        this.creature = creature;
        staticText = "If the creature that spell becomes as it resolves has not been turned face up and would assign or deal damage, be dealt damage, "
                + "or become tapped, instead it's turned face up and assigns or deals damage, is dealt damage, or becomes tapped";
    }

    private UnmaskEffect(final UnmaskEffect effect) {
        super(effect);
        this.creature = effect.creature;
    }

    @Override
    public UnmaskEffect copy() {
        return new UnmaskEffect(this);
    }

    @Override
    public boolean checksEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.DAMAGE_PERMANENT
                || event.getType() == GameEvent.EventType.DAMAGE_PLAYER
                || event.getType() == GameEvent.EventType.TAP;
    }

    @Override
    public boolean applies(GameEvent event, Ability source, Game game) {
        boolean does = event.getType() != GameEvent.EventType.TAP && creature.getSourceId().equals(event.getSourceId());
        return (does || creature.getSourceId().equals(event.getTargetId())) && Masks.masked(creature.getPermanent(game), game);
    }

    @Override
    public boolean replaceEvent(GameEvent event, Ability source, Game game) {
        Masks.lift(creature.getPermanent(game), game);
        return false;
    }
}
