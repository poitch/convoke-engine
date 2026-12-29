// ALL 102a COMMON Undergrowth
// ALL 102b COMMON Undergrowth
package convoke.cards;

import convoke.rules.MayPayAbility;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.effects.PreventionEffectImpl;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.game.Game;
import mage.game.events.DamageEvent;
import mage.game.events.GameEvent;
import mage.game.permanent.Permanent;

public final class Undergrowth extends CardImpl {

    public Undergrowth(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.INSTANT}, "{G}");

        // As an additional cost to cast this spell, you may pay {2}{R}.
        this.addAbility(new MayPayAbility("As an additional cost to cast this spell, you may pay {2}{R}.", false, "{2}{R}"));

        // Prevent all combat damage that would be dealt this turn. If this spell's additional cost was paid, this effect doesn't affect combat damage that would be dealt by red creatures.
        this.getSpellAbility().addEffect(new UndergrowthEffect());
    }

    private Undergrowth(final Undergrowth card) {
        super(card);
    }

    @Override
    public Undergrowth copy() {
        return new Undergrowth(this);
    }
}

class UndergrowthEffect extends PreventionEffectImpl {

    private boolean butRed = false;

    UndergrowthEffect() {
        super(Duration.EndOfTurn, Integer.MAX_VALUE, true);
        staticText = "Prevent all combat damage that would be dealt this turn. If this spell's additional cost was paid, "
                + "this effect doesn't affect combat damage that would be dealt by red creatures";
    }

    private UndergrowthEffect(final UndergrowthEffect effect) {
        super(effect);
        this.butRed = effect.butRed;
    }

    @Override
    public UndergrowthEffect copy() {
        return new UndergrowthEffect(this);
    }

    @Override
    public void init(Ability source, Game game) {
        super.init(source, game);
        butRed = MayPayAbility.times(game, source, "{2}{R}") > 0;
    }

    @Override
    public boolean applies(GameEvent event, Ability source, Game game) {
        if (!super.applies(event, source, game) || !(event instanceof DamageEvent) || !((DamageEvent) event).isCombatDamage()) {
            return false;
        }
        Permanent dealer = game.getPermanentOrLKIBattlefield(event.getSourceId());
        return !butRed || dealer == null || !dealer.isCreature(game) || !dealer.getColor(game).isRed();
    }
}
