// VIS 89 RARE Ogre Enforcer
package convoke.cards;

import convoke.rules.MarkedDamageWatcher;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.ReplacementEffectImpl;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.permanent.Permanent;

public final class OgreEnforcer extends CardImpl {

    public OgreEnforcer(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{R}{R}");
        this.subtype.add(SubType.OGRE);
        this.power = new MageInt(4);
        this.toughness = new MageInt(4);

        // This creature can't be destroyed by lethal damage unless lethal damage dealt by a single source is marked on it.
        this.addAbility(new SimpleStaticAbility(new OgreEnforcerEffect()), new MarkedDamageWatcher());
    }

    private OgreEnforcer(final OgreEnforcer card) {
        super(card);
    }

    @Override
    public OgreEnforcer copy() {
        return new OgreEnforcer(this);
    }
}

class OgreEnforcerEffect extends ReplacementEffectImpl {

    OgreEnforcerEffect() {
        super(Duration.WhileOnBattlefield, Outcome.Benefit);
        staticText = "{this} can't be destroyed by lethal damage unless lethal damage dealt by a single source is marked on it";
    }

    private OgreEnforcerEffect(final OgreEnforcerEffect effect) {
        super(effect);
    }

    @Override
    public OgreEnforcerEffect copy() {
        return new OgreEnforcerEffect(this);
    }

    @Override
    public boolean checksEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.DESTROY_PERMANENT;
    }

    @Override
    public boolean applies(GameEvent event, Ability source, Game game) {
        // Nothing destroys it but the rules, and that not for deathtouch.
        if (event.getSourceId() != null || !event.getTargetId().equals(source.getSourceId())) {
            return false;
        }
        Permanent permanent = game.getPermanent(event.getTargetId());
        MarkedDamageWatcher watcher = game.getState().getWatcher(MarkedDamageWatcher.class);
        return permanent != null && !permanent.isDeathtouched() && watcher != null
                && watcher.most(permanent, game) < permanent.getToughness().getValue();
    }

    @Override
    public boolean replaceEvent(GameEvent event, Ability source, Game game) {
        return true;
    }
}
