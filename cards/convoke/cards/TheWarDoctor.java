// WHO 1043 RARE The War Doctor
// WHO 1139 RARE The War Doctor
// WHO 167 RARE The War Doctor
// WHO 452 RARE The War Doctor
// WHO 548 RARE The War Doctor
// WHO 772 RARE The War Doctor
package convoke.cards;

import java.util.UUID;
import mage.MageInt;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.TriggeredAbility;
import mage.abilities.TriggeredAbilityImpl;
import mage.abilities.common.AttacksTriggeredAbility;
import mage.abilities.dynamicvalue.common.CountersSourceCount;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.replacement.DiesReplacementEffect;
import mage.abilities.effects.common.counter.AddCountersSourceEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.SuperType;
import mage.constants.Zone;
import mage.counters.CounterType;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.game.events.ZoneChangeBatchEvent;
import mage.game.events.ZoneChangeEvent;
import mage.game.permanent.Permanent;
import mage.target.common.TargetAnyTarget;

public final class TheWarDoctor extends CardImpl {

    public TheWarDoctor(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{R}{W}");
        this.supertype.add(SuperType.LEGENDARY);
        this.subtype.add(SubType.TIME_LORD);
        this.subtype.add(SubType.DOCTOR);
        this.power = new MageInt(3);
        this.toughness = new MageInt(5);

        // Whenever one or more other permanents phase out and whenever one or more other cards are put into exile from anywhere, put a time counter on The War Doctor.
        this.addAbility(new TheWarDoctorTriggeredAbility());

        // Whenever The War Doctor attacks, it deals damage equal to the number of time counters on it to any target. If a creature dealt damage this way would die this turn, exile it instead.
        Ability ability = new AttacksTriggeredAbility(new TheWarDoctorDamageEffect());
        ability.addTarget(new TargetAnyTarget());
        this.addAbility(ability);
    }

    private TheWarDoctor(final TheWarDoctor card) {
        super(card);
    }

    @Override
    public TheWarDoctor copy() {
        return new TheWarDoctor(this);
    }
}

class TheWarDoctorDamageEffect extends OneShotEffect {

    TheWarDoctorDamageEffect() {
        super(Outcome.Damage);
        staticText = "it deals damage equal to the number of time counters on it to any target. "
                + "If a creature dealt damage this way would die this turn, exile it instead";
    }

    private TheWarDoctorDamageEffect(final TheWarDoctorDamageEffect effect) {
        super(effect);
    }

    @Override
    public TheWarDoctorDamageEffect copy() {
        return new TheWarDoctorDamageEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        UUID targetId = getTargetPointer().getFirst(game, source);
        int amount = new CountersSourceCount(CounterType.TIME).calculate(game, source, this);
        int dealt = game.damagePlayerOrPermanent(targetId, amount, source.getSourceId(), source, game, false, true);
        Permanent permanent = game.getPermanent(targetId);
        if (dealt > 0 && permanent != null && permanent.isCreature(game)) {
            game.addEffect(new DiesReplacementEffect(new MageObjectReference(permanent, game), Duration.EndOfTurn), source);
        }
        return dealt > 0;
    }
}

class TheWarDoctorTriggeredAbility extends TriggeredAbilityImpl {

    /** Permanents phase out one after another, and what phases out together is still one time. */
    private boolean phased = false;

    TheWarDoctorTriggeredAbility() {
        super(Zone.BATTLEFIELD, new AddCountersSourceEffect(CounterType.TIME.createInstance()));
    }

    private TheWarDoctorTriggeredAbility(final TheWarDoctorTriggeredAbility ability) {
        super(ability);
        this.phased = ability.phased;
    }

    @Override
    public TheWarDoctorTriggeredAbility copy() {
        return new TheWarDoctorTriggeredAbility(this);
    }

    @Override
    public boolean checkEventType(GameEvent event, Game game) {
        return event.getType() == GameEvent.EventType.PHASED_OUT || event.getType() == GameEvent.EventType.ZONE_CHANGE_BATCH;
    }

    @Override
    public boolean checkTrigger(GameEvent event, Game game) {
        phased = event.getType() == GameEvent.EventType.PHASED_OUT;
        if (phased) {
            if (event.getTargetId().equals(getSourceId())) {
                return false;
            }
            for (TriggeredAbility waiting : game.getState().getTriggered(getControllerId())) {
                if (waiting instanceof TheWarDoctorTriggeredAbility && waiting.getSourceId().equals(getSourceId())
                        && ((TheWarDoctorTriggeredAbility) waiting).phased) {
                    return false;
                }
            }
            return true;
        }
        for (ZoneChangeEvent moved : ((ZoneChangeBatchEvent) event).getEvents()) {
            // A token is no card.
            if (moved.getToZone() == Zone.EXILED && !moved.getTargetId().equals(getSourceId()) && game.getCard(moved.getTargetId()) != null) {
                return true;
            }
        }
        return false;
    }

    @Override
    public String getRule() {
        return "Whenever one or more other permanents phase out and whenever one or more other cards are put into exile from anywhere, put a time counter on {this}.";
    }
}
