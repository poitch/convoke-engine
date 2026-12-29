// LEG 162 RARE Quarum Trench Gnomes
package convoke.cards;

import java.util.UUID;
import mage.MageInt;
import mage.Mana;
import mage.abilities.Ability;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.effects.ReplacementEffectImpl;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.filter.FilterPermanent;
import mage.filter.common.FilterLandPermanent;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.events.ManaEvent;
import mage.target.TargetPermanent;

public final class QuarumTrenchGnomes extends CardImpl {

    private static final FilterPermanent filter = new FilterLandPermanent(SubType.PLAINS, "Plains");

    public QuarumTrenchGnomes(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{R}");
        this.subtype.add(SubType.GNOME);
        this.power = new MageInt(1);
        this.toughness = new MageInt(1);

        // {T}: If target Plains is tapped for mana, it produces colorless mana instead of white mana. (This effect lasts indefinitely.)
        Ability ability = new SimpleActivatedAbility(new QuarumTrenchGnomesEffect(), new TapSourceCost());
        ability.addTarget(new TargetPermanent(filter));
        this.addAbility(ability);
    }

    private QuarumTrenchGnomes(final QuarumTrenchGnomes card) {
        super(card);
    }

    @Override
    public QuarumTrenchGnomes copy() {
        return new QuarumTrenchGnomes(this);
    }
}

class QuarumTrenchGnomesEffect extends ReplacementEffectImpl {

    QuarumTrenchGnomesEffect() {
        super(Duration.EndOfGame, Outcome.Detriment);
        staticText = "If target Plains is tapped for mana, it produces colorless mana instead of white mana. <i>(This effect lasts indefinitely.)</i>";
    }

    private QuarumTrenchGnomesEffect(final QuarumTrenchGnomesEffect effect) {
        super(effect);
    }

    @Override
    public QuarumTrenchGnomesEffect copy() {
        return new QuarumTrenchGnomesEffect(this);
    }

    @Override
    public boolean checksEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.TAPPED_FOR_MANA;
    }

    @Override
    public boolean applies(GameEvent event, Ability source, Game game) {
        return event.getSourceId() != null && event.getSourceId().equals(getTargetPointer().getFirst(game, source))
                && ((ManaEvent) event).getMana().getWhite() > 0;
    }

    @Override
    public boolean replaceEvent(GameEvent event, Ability source, Game game) {
        Mana mana = ((ManaEvent) event).getMana();
        mana.setColorless(mana.getColorless() + mana.getWhite());
        mana.setWhite(0);
        return false;
    }
}
