// UNF 164 RARE Captain Rex Nebula
// UNF 257 RARE Captain Rex Nebula
// UNF 450 RARE Captain Rex Nebula
// UNF 508 RARE Captain Rex Nebula
package convoke.cards;

import java.util.UUID;
import mage.MageInt;
import mage.MageObjectReference;
import mage.abilities.Ability;
import mage.abilities.common.DealsDamageSourceTriggeredAbility;
import mage.abilities.effects.ContinuousEffectImpl;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.keyword.CrewAbility;
import mage.abilities.triggers.BeginningOfCombatTriggeredAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Layer;
import mage.constants.Outcome;
import mage.constants.SubLayer;
import mage.constants.SubType;
import mage.constants.SuperType;
import mage.filter.StaticFilters;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;
import mage.target.TargetPermanent;
import mage.target.common.TargetAnyTarget;

public final class CaptainRexNebula extends CardImpl {

    public CaptainRexNebula(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{1}{R}{W}");
        this.supertype.add(SuperType.LEGENDARY);
        this.subtype.add(SubType.HUMAN);
        this.subtype.add(SubType.PILOT);
        this.subtype.add(SubType.EMPLOYEE);
        this.power = new MageInt(2);
        this.toughness = new MageInt(2);

        // At the beginning of combat on your turn, choose target nonland permanent you control. Until end of turn, it becomes a Vehicle artifact with base power and toughness each equal to its mana value, and it gains crew 2 and "Crash Land — Whenever this Vehicle deals damage, roll a six-sided die. If the result is equal to this Vehicle's mana value, sacrifice this Vehicle, then it deals that much damage to any target."
        Ability ability = new BeginningOfCombatTriggeredAbility(new CaptainRexNebulaEffect(), false);
        ability.addTarget(new TargetPermanent(StaticFilters.FILTER_CONTROLLED_PERMANENT_NON_LAND));
        this.addAbility(ability);
    }

    private CaptainRexNebula(final CaptainRexNebula card) {
        super(card);
    }

    @Override
    public CaptainRexNebula copy() {
        return new CaptainRexNebula(this);
    }
}

class CaptainRexNebulaEffect extends ContinuousEffectImpl {

    private final Ability crew;
    private final Ability crash;
    private int manaValue = 0;

    CaptainRexNebulaEffect() {
        super(Duration.EndOfTurn, Outcome.BecomeCreature);
        staticText = "choose target nonland permanent you control. Until end of turn, it becomes a Vehicle artifact with base power and "
                + "toughness each equal to its mana value, and it gains crew 2 and \"<i>Crash Land</i> &mdash; Whenever this Vehicle deals damage, "
                + "roll a six-sided die. If the result is equal to this Vehicle's mana value, sacrifice this Vehicle, then it deals that much damage to any target.\"";
        crew = new CrewAbility(2);
        crash = new DealsDamageSourceTriggeredAbility(new CaptainRexNebulaCrashEffect()).withFlavorWord("Crash Land");
        crash.addTarget(new TargetAnyTarget());
    }

    private CaptainRexNebulaEffect(final CaptainRexNebulaEffect effect) {
        super(effect);
        this.crew = effect.crew.copy();
        this.crash = effect.crash.copy();
        this.manaValue = effect.manaValue;
    }

    @Override
    public CaptainRexNebulaEffect copy() {
        return new CaptainRexNebulaEffect(this);
    }

    @Override
    public void init(Ability source, Game game) {
        super.init(source, game);
        Permanent permanent = game.getPermanent(getTargetPointer().getFirst(game, source));
        if (permanent == null) {
            discard();
            return;
        }
        manaValue = permanent.getManaValue();
        crew.newId();
        crash.newId();
        affectedObjectList.add(new MageObjectReference(permanent, game));
    }

    @Override
    public boolean hasLayer(Layer layer) {
        return layer == Layer.TypeChangingEffects_4 || layer == Layer.AbilityAddingRemovingEffects_6 || layer == Layer.PTChangingEffects_7;
    }

    @Override
    public boolean apply(Game game, Ability source) {
        return false;
    }

    @Override
    public boolean apply(Layer layer, SubLayer sublayer, Ability source, Game game) {
        Permanent permanent = affectedObjectList.isEmpty() ? null : affectedObjectList.get(0).getPermanent(game);
        if (permanent == null) {
            discard();
            return false;
        }
        switch (layer) {
            case TypeChangingEffects_4:
                permanent.removeAllCardTypes(game);
                permanent.addCardType(game, CardType.ARTIFACT);
                permanent.removeAllSubTypes(game);
                permanent.addSubType(game, SubType.VEHICLE);
                break;
            case AbilityAddingRemovingEffects_6:
                permanent.addAbility(crew, source.getSourceId(), game);
                permanent.addAbility(crash, source.getSourceId(), game);
                break;
            case PTChangingEffects_7:
                if (sublayer == SubLayer.SetPT_7b) {
                    permanent.getPower().setModifiedBaseValue(manaValue);
                    permanent.getToughness().setModifiedBaseValue(manaValue);
                }
                break;
        }
        return true;
    }
}

class CaptainRexNebulaCrashEffect extends OneShotEffect {

    CaptainRexNebulaCrashEffect() {
        super(Outcome.Benefit);
        staticText = "roll a six-sided die. If the result is equal to {this}'s mana value, sacrifice {this}, then it deals that much damage to any target";
    }

    private CaptainRexNebulaCrashEffect(final CaptainRexNebulaCrashEffect effect) {
        super(effect);
    }

    @Override
    public CaptainRexNebulaCrashEffect copy() {
        return new CaptainRexNebulaCrashEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        if (player == null) {
            return false;
        }
        int result = player.rollDice(outcome, source, game, 6);
        Permanent vehicle = source.getSourcePermanentOrLKI(game);
        if (vehicle == null || vehicle.getManaValue() != result) {
            return true;
        }
        Permanent there = source.getSourcePermanentIfItStillExists(game);
        if (there != null) {
            there.sacrifice(source, game);
        }
        game.damagePlayerOrPermanent(getTargetPointer().getFirst(game, source), result, source.getSourceId(), source, game, false, true);
        return true;
    }
}
