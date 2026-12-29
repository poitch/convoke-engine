// UNF 175 MYTHIC Myra the Magnificent
// UNF 267 MYTHIC Myra the Magnificent
// UNF 461 MYTHIC Myra the Magnificent
// UNF 518 MYTHIC Myra the Magnificent
package convoke.cards;

import convoke.attractions.AttractionEvent;
import convoke.attractions.OpenAttractionEffect;
import java.util.UUID;
import mage.ApprovingObject;
import mage.MageInt;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.DelayedTriggeredAbility;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.common.SpellCastControllerTriggeredAbility;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.effects.OneShotEffect;
import mage.cards.Card;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.SuperType;
import mage.constants.Zone;
import mage.counters.Counter;
import mage.filter.FilterPermanent;
import mage.filter.StaticFilters;
import mage.filter.common.FilterControlledPermanent;
import mage.filter.common.FilterInstantOrSorceryCard;
import mage.filter.predicate.Predicate;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.target.TargetPermanent;
import mage.target.common.TargetCardInYourGraveyard;
import mage.target.targetadjustment.XManaValueTargetAdjuster;
import mage.util.CardUtil;

public final class MyraTheMagnificent extends CardImpl {

    public MyraTheMagnificent(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{U}{R}");
        this.supertype.add(SuperType.LEGENDARY);
        this.subtype.add(SubType.HUMAN);
        this.subtype.add(SubType.PERFORMER);
        this.power = new MageInt(2);
        this.toughness = new MageInt(4);

        // Whenever you cast an instant or sorcery spell from your hand, open an Attraction.
        this.addAbility(SpellCastControllerTriggeredAbility.createWithFromZone(
                new OpenAttractionEffect(), StaticFilters.FILTER_SPELL_AN_INSTANT_OR_SORCERY, false, Zone.HAND));

        // {X}, {T}: Exile target instant or sorcery card with mana value X from your graveyard and choose an Attraction you control that doesn't have a midway counter on it. Put a midway counter on it. For as long as that Attraction is on the battlefield, whenever you visit it, copy the exiled card. You may cast the copy without paying its mana cost.
        Ability ability = new SimpleActivatedAbility(new MyraTheMagnificentEffect(), new ManaCostsImpl<>("{X}"));
        ability.addCost(new TapSourceCost());
        ability.addTarget(new TargetCardInYourGraveyard(new FilterInstantOrSorceryCard("instant or sorcery card with mana value X from your graveyard")));
        ability.setTargetAdjuster(new XManaValueTargetAdjuster());
        this.addAbility(ability);
    }

    private MyraTheMagnificent(final MyraTheMagnificent card) {
        super(card);
    }

    @Override
    public MyraTheMagnificent copy() {
        return new MyraTheMagnificent(this);
    }
}

class MyraTheMagnificentEffect extends OneShotEffect {

    private static final FilterPermanent filter = new FilterControlledPermanent(SubType.ATTRACTION, "Attraction you control without a midway counter on it");

    static {
        filter.add(MyraTheMagnificentPredicate.instance);
    }

    MyraTheMagnificentEffect() {
        super(Outcome.Copy);
        staticText = "exile target instant or sorcery card with mana value X from your graveyard and choose an Attraction you control "
                + "that doesn't have a midway counter on it. Put a midway counter on it. For as long as that Attraction is on the battlefield, "
                + "whenever you visit it, copy the exiled card. You may cast the copy without paying its mana cost";
    }

    private MyraTheMagnificentEffect(final MyraTheMagnificentEffect effect) {
        super(effect);
    }

    @Override
    public MyraTheMagnificentEffect copy() {
        return new MyraTheMagnificentEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        Card card = game.getCard(getTargetPointer().getFirst(game, source));
        if (player == null || card == null) {
            return false;
        }
        player.moveCards(card, Zone.EXILED, source, game);
        TargetPermanent target = new TargetPermanent(1, 1, filter, true);
        if (!target.canChoose(player.getId(), source, game) || !player.choose(outcome, target, source, game)) {
            return true;
        }
        Permanent attraction = game.getPermanent(target.getFirstTarget());
        if (attraction == null) {
            return true;
        }
        attraction.addCounters(new Counter("midway"), player.getId(), source, game);
        if (game.getState().getZone(card.getId()) == Zone.EXILED) {
            attraction.addInfo("myra" + card.getId(), CardUtil.addToolTipMarkTags("Whenever " + player.getName() + " visits it: " + card.getLogName()), game);
            game.addDelayedTriggeredAbility(new MyraTheMagnificentTriggeredAbility(new MageObjectReference(attraction, game), new MageObjectReference(card, game)), source);
        }
        return true;
    }
}

enum MyraTheMagnificentPredicate implements Predicate<Permanent> {
    instance;

    @Override
    public boolean apply(Permanent input, Game game) {
        return input.getCounters(game).getCount("midway") == 0;
    }

    @Override
    public String toString() {
        return "No midway counter";
    }
}

/** Belongs to the Attraction and the exiled card, not to Myra, so it goes on without her. */
class MyraTheMagnificentTriggeredAbility extends DelayedTriggeredAbility {

    private final MageObjectReference attraction;

    MyraTheMagnificentTriggeredAbility(MageObjectReference attraction, MageObjectReference card) {
        super(new MyraTheMagnificentCopyEffect(card), Duration.Custom, false, false);
        this.attraction = attraction;
        setTriggerPhrase("Whenever you visit that Attraction, ");
    }

    private MyraTheMagnificentTriggeredAbility(final MyraTheMagnificentTriggeredAbility ability) {
        super(ability);
        this.attraction = ability.attraction;
    }

    @Override
    public MyraTheMagnificentTriggeredAbility copy() {
        return new MyraTheMagnificentTriggeredAbility(this);
    }

    @Override
    public boolean checkEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.CUSTOM_EVENT;
    }

    @Override
    public boolean checkTrigger(GameEvent event, Game game) {
        return AttractionEvent.VISITED.is(event) && isControlledBy(event.getPlayerId()) && attraction.refersTo(event.getTargetId(), game);
    }

    @Override
    public boolean isInactive(Game game) {
        return attraction.getPermanent(game) == null;
    }
}

class MyraTheMagnificentCopyEffect extends OneShotEffect {

    private final MageObjectReference card;

    MyraTheMagnificentCopyEffect(MageObjectReference card) {
        super(Outcome.PlayForFree);
        this.card = card;
        staticText = "copy the exiled card. You may cast the copy without paying its mana cost";
    }

    private MyraTheMagnificentCopyEffect(final MyraTheMagnificentCopyEffect effect) {
        super(effect);
        this.card = effect.card;
    }

    @Override
    public MyraTheMagnificentCopyEffect copy() {
        return new MyraTheMagnificentCopyEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        Card exiled = card.getCard(game);
        if (player == null || exiled == null || game.getState().getZone(exiled.getId()) != Zone.EXILED) {
            return false;
        }
        Card copied = game.copyCard(exiled, source, player.getId());
        if (copied != null && player.chooseUse(outcome, "Cast the copy of " + exiled.getIdName() + " without paying its mana cost?", source, game)) {
            game.getState().setValue("PlayFromNotOwnHandZone" + copied.getId(), Boolean.TRUE);
            player.cast(player.chooseAbilityForCast(copied, game, true), game, true, new ApprovingObject(source, game));
            game.getState().setValue("PlayFromNotOwnHandZone" + copied.getId(), null);
        }
        return true;
    }
}
