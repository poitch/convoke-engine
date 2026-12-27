package convoke.stickers;

import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import mage.MageIdentifier;
import mage.abilities.Ability;
import mage.abilities.common.AttacksTriggeredAbility;
import mage.abilities.common.BecomesBlockedByCreatureTriggeredAbility;
import mage.abilities.common.BecomesBlockedSourceTriggeredAbility;
import mage.abilities.common.DealsCombatDamageToAPlayerTriggeredAbility;
import mage.abilities.common.DiesCreatureTriggeredAbility;
import mage.abilities.common.DiesSourceTriggeredAbility;
import mage.abilities.common.EntersBattlefieldControlledTriggeredAbility;
import mage.abilities.common.LandfallAbility;
import mage.abilities.common.LeavesBattlefieldTriggeredAbility;
import mage.abilities.common.MagecraftAbility;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.common.SpellCastControllerTriggeredAbility;
import mage.abilities.condition.Condition;
import mage.abilities.condition.common.HellbentCondition;
import mage.abilities.condition.common.MetalcraftCondition;
import mage.abilities.condition.common.MorbidCondition;
import mage.abilities.condition.common.ThresholdCondition;
import mage.abilities.costs.Cost;
import mage.abilities.costs.Costs;
import mage.abilities.costs.CostsImpl;
import mage.abilities.costs.common.ExileSourceCost;
import mage.abilities.costs.common.PayLifeCost;
import mage.abilities.costs.common.SacrificeSourceCost;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.decorator.ConditionalContinuousEffect;
import mage.abilities.dynamicvalue.common.BlockingCreatureCount;
import mage.abilities.dynamicvalue.common.SavedDamageValue;
import mage.abilities.dynamicvalue.common.SourcePermanentPowerValue;
import mage.abilities.effects.AsThoughEffectImpl;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.CreateTokenEffect;
import mage.abilities.effects.common.DamageMultiEffect;
import mage.abilities.effects.common.DamageTargetEffect;
import mage.abilities.effects.common.DestroyTargetEffect;
import mage.abilities.effects.common.DrawCardSourceControllerEffect;
import mage.abilities.effects.common.DrawDiscardControllerEffect;
import mage.abilities.effects.common.ExileTargetEffect;
import mage.abilities.effects.common.ExileThenReturnTargetEffect;
import mage.abilities.effects.common.GainLifeEffect;
import mage.abilities.effects.common.LoseLifeOpponentsEffect;
import mage.abilities.effects.common.MayCastTargetCardEffect;
import mage.abilities.effects.common.ReturnFromGraveyardToHandTargetEffect;
import mage.abilities.effects.common.ReturnToHandTargetEffect;
import mage.abilities.effects.common.TapTargetEffect;
import mage.abilities.effects.common.UntapTargetEffect;
import mage.abilities.effects.common.combat.CantBeBlockedByTargetSourceEffect;
import mage.abilities.effects.common.combat.MustBeBlockedByAtLeastOneSourceEffect;
import mage.abilities.effects.common.continuous.BecomesCreatureSourceEffect;
import mage.abilities.effects.common.continuous.BecomesCreatureTargetEffect;
import mage.abilities.effects.common.continuous.BoostControlledEffect;
import mage.abilities.effects.common.continuous.BoostSourceEffect;
import mage.abilities.effects.common.continuous.BoostTargetEffect;
import mage.abilities.effects.common.continuous.GainAbilitySourceEffect;
import mage.abilities.effects.common.continuous.GainAbilityTargetEffect;
import mage.abilities.effects.common.continuous.GainAllCreatureTypesTargetEffect;
import mage.abilities.effects.common.continuous.SwitchPowerToughnessSourceEffect;
import mage.abilities.effects.common.counter.AddCountersSourceEffect;
import mage.abilities.effects.common.counter.AddCountersTargetEffect;
import mage.abilities.effects.common.counter.GetTicketCountersControllerEffect;
import mage.abilities.effects.common.counter.ProliferateEffect;
import mage.abilities.effects.common.discard.DiscardTargetEffect;
import mage.abilities.effects.keyword.BolsterEffect;
import mage.abilities.effects.keyword.ScryEffect;
import mage.abilities.keyword.AfflictAbility;
import mage.abilities.keyword.BattleCryAbility;
import mage.abilities.keyword.BushidoAbility;
import mage.abilities.keyword.DeathtouchAbility;
import mage.abilities.keyword.DoubleStrikeAbility;
import mage.abilities.keyword.ExaltedAbility;
import mage.abilities.keyword.FirstStrikeAbility;
import mage.abilities.keyword.FlyingAbility;
import mage.abilities.keyword.HasteAbility;
import mage.abilities.keyword.HeroicAbility;
import mage.abilities.keyword.HexproofAbility;
import mage.abilities.keyword.IndestructibleAbility;
import mage.abilities.keyword.InfectAbility;
import mage.abilities.keyword.LifelinkAbility;
import mage.abilities.keyword.MenaceAbility;
import mage.abilities.keyword.MentorAbility;
import mage.abilities.keyword.MonstrosityAbility;
import mage.abilities.keyword.OutlastAbility;
import mage.abilities.keyword.PersistAbility;
import mage.abilities.keyword.ProtectionAbility;
import mage.abilities.keyword.ProvokeAbility;
import mage.abilities.keyword.ProwessAbility;
import mage.abilities.keyword.ReachAbility;
import mage.abilities.keyword.ShadowAbility;
import mage.abilities.keyword.SkulkAbility;
import mage.abilities.keyword.TrampleAbility;
import mage.abilities.keyword.UndyingAbility;
import mage.abilities.keyword.VigilanceAbility;
import mage.abilities.keyword.WardAbility;
import mage.abilities.mana.AnyColorManaAbility;
import mage.abilities.mana.ConditionalColorlessManaAbility;
import mage.abilities.mana.conditional.ConditionalSpellManaBuilder;
import mage.abilities.triggers.BeginningOfCombatTriggeredAbility;
import mage.abilities.triggers.BeginningOfEndStepTriggeredAbility;
import mage.cards.Card;
import mage.constants.AbilityWord;
import mage.constants.AsThoughEffectType;
import mage.constants.CardType;
import mage.constants.ComparisonType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.SubTypeSet;
import mage.constants.TargetController;
import mage.constants.Zone;
import mage.counters.CounterType;
import mage.filter.FilterCard;
import mage.filter.FilterObject;
import mage.filter.FilterPermanent;
import mage.filter.FilterSpell;
import mage.filter.StaticFilters;
import mage.filter.common.FilterArtifactPermanent;
import mage.filter.common.FilterCreaturePermanent;
import mage.filter.common.FilterCreatureSpell;
import mage.filter.common.FilterNonlandCard;
import mage.filter.predicate.Predicate;
import mage.filter.predicate.Predicates;
import mage.filter.predicate.mageobject.ManaValueParityPredicate;
import mage.filter.predicate.mageobject.PowerPredicate;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.game.permanent.token.ClownRobotToken;
import mage.game.permanent.token.FoodToken;
import mage.game.permanent.token.SquirrelToken;
import mage.game.permanent.token.TreasureToken;
import mage.game.permanent.token.custom.CreatureToken;
import mage.game.stack.Spell;
import mage.players.Player;
import mage.target.Target;
import mage.target.TargetPermanent;
import mage.target.TargetPlayer;
import mage.target.common.TargetAnyTarget;
import mage.target.common.TargetCardInGraveyard;
import mage.target.common.TargetCardInYourGraveyard;
import mage.target.common.TargetControlledCreaturePermanent;
import mage.target.common.TargetCreaturePermanent;
import mage.target.common.TargetCreaturePermanentAmount;
import mage.target.common.TargetNonlandPermanent;
import mage.util.SubTypes;

/** What the 96 ability stickers say, in the order of the sheets. */
public final class AbilityStickers {

    // Only copies of these are given away, so one of each does for the whole game.
    private static final Map<String, List<Ability>> MADE = new HashMap<>();

    private AbilityStickers() {
    }

    /** The abilities a sticker gives. One with a list of them gives them all; other stickers have none. */
    public static List<Ability> of(Sticker sticker) {
        if (sticker.getKind() != StickerKind.ABILITY) {
            return Collections.emptyList();
        }
        return MADE.computeIfAbsent(sticker.getKey(), key -> make(sticker));
    }

    private static List<Ability> make(Sticker sticker) {
        Ability ability;
        switch (sticker.getSheet().getNumber() * 10 + sticker.getPlace()) {
            case 11:
                return list(HasteAbility.getInstance());
            case 12:
                return list(new SimpleStaticAbility(Zone.ALL, new CastForLifeEffect()));
            case 21:
                return list(DeathtouchAbility.getInstance());
            case 22:
                return list(new DealsCombatDamageToAPlayerTriggeredAbility(
                        new CreateTokenEffect(new SquirrelToken(), SavedDamageValue.MANY)));
            case 31:
                return list(new MenaceAbility());
            case 32:
                return list(new PersistAbility());
            case 41:
                return list(new ExaltedAbility(), new ExaltedAbility());
            case 42:
                return list(ShadowAbility.getInstance());
            case 51:
                return list(new SpellCastControllerTriggeredAbility(new GenericManaBoostEffect(), false));
            case 52:
                return list(HexproofAbility.getInstance());
            case 61:
                return list(FirstStrikeAbility.getInstance());
            case 62:
                return list(new DealsCombatDamageToAPlayerTriggeredAbility(
                        new DrawCardSourceControllerEffect(SavedDamageValue.MANY)));
            case 71:
                return list(new SimpleActivatedAbility(new DrawCardSourceControllerEffect(2), new SacrificeSourceCost()));
            case 72:
                return list(new AttacksTriggeredAbility(new ProliferateEffect()));
            case 81:
                return list(new ConditionalColorlessManaAbility(2,
                        new ConditionalSpellManaBuilder(StaticFilters.FILTER_SPELLS_NON_CREATURE)));
            case 82:
                return list(InfectAbility.getInstance());
            case 91:
                return list(new BushidoAbility(2));
            case 92:
                return list(DoubleStrikeAbility.getInstance());
            case 101:
                return list(VigilanceAbility.getInstance());
            case 102:
                ability = new SimpleActivatedAbility(new TapTargetEffect(), new ManaCostsImpl<>("{1}"));
                ability.addCost(new TapSourceCost());
                return list(at(ability, new TargetCreaturePermanent()));
            case 111:
                return list(LifelinkAbility.getInstance());
            case 112:
                return list(
                        new SimpleStaticAbility(new MustBeBlockedByAtLeastOneSourceEffect(Duration.WhileOnBattlefield)),
                        new BecomesBlockedSourceTriggeredAbility(new BoostSourceEffect(
                                BlockingCreatureCount.SOURCE, BlockingCreatureCount.SOURCE, Duration.EndOfTurn), false));
            case 121:
                return list(new AttacksTriggeredAbility(new GainLifeEffect(2)));
            case 122:
                return list(VigilanceAbility.getInstance(), ReachAbility.getInstance());
            case 131:
                return list(new AttacksTriggeredAbility(new BolsterEffect(1)));
            case 132:
                return list(IndestructibleAbility.getInstance());
            case 141:
                return list(new AttacksTriggeredAbility(new ScryEffect(1, false)));
            case 142:
                return list(at(new LeavesBattlefieldTriggeredAbility(new DestroyTargetEffect(), true),
                        new TargetPermanent(StaticFilters.FILTER_PERMANENT_ARTIFACT_OR_ENCHANTMENT)));
            case 151:
                return list(at(new SimpleActivatedAbility(
                        new GainAbilityTargetEffect(HasteAbility.getInstance(), Duration.EndOfTurn), new TapSourceCost()
                ), new TargetCreaturePermanent()));
            case 152:
                return list(DeathtouchAbility.getInstance(), LifelinkAbility.getInstance());
            case 161:
                return list(at(new DiesSourceTriggeredAbility(new ReturnToHandTargetEffect(), true),
                        new TargetCreaturePermanent()));
            case 162:
                return list(new AttacksTriggeredAbility(new BoostControlledEffect(1, 1, Duration.EndOfTurn)));
            case 171:
                return list(new MentorAbility());
            case 172:
                return list(at(new LeavesBattlefieldTriggeredAbility(new DestroyTargetEffect(), true),
                        new TargetPermanent(POWER_FOUR)));
            case 181:
                return list(new AttacksTriggeredAbility(new GetTicketCountersControllerEffect(1)));
            case 182:
                return list(new UndyingAbility());
            case 191:
                return list(at(new DealsCombatDamageToAPlayerTriggeredAbility(new ExileThenReturnTargetEffect(false, false)),
                        new TargetControlledCreaturePermanent()));
            case 192:
                return list(at(new SimpleActivatedAbility(new UntapTargetEffect().setText("untap another target permanent"), new TapSourceCost()),
                        new TargetPermanent(StaticFilters.FILTER_ANOTHER_PERMANENT)));
            case 201:
                return list(TrampleAbility.getInstance());
            case 202:
                return list(new MonstrosityAbility("{3}", 3));
            case 211:
                return list(new OutlastAbility(new ManaCostsImpl<>("{1}")));
            case 212:
                return list(new DiesSourceTriggeredAbility(new GetTicketCountersControllerEffect(7)));
            case 221:
                return list(new ProwessAbility(), new ProwessAbility());
            case 222:
                ability = new SimpleActivatedAbility(new DamageTargetEffect(2), new ManaCostsImpl<>("{2}"));
                ability.addCost(new TapSourceCost());
                return list(at(ability, new TargetAnyTarget()));
            case 231:
                return list(new AfflictAbility(2));
            case 232:
                return list(FlyingAbility.getInstance());
            case 241:
                return list(at(new AttacksTriggeredAbility(new UntapTargetEffect()), new TargetPermanent()));
            case 242:
                return list(new EntersBattlefieldControlledTriggeredAbility(
                        new BoostControlledEffect(1, 1, Duration.EndOfTurn), StaticFilters.FILTER_PERMANENT_A_CREATURE));
            case 251:
                return list(new LeavesBattlefieldTriggeredAbility(new CreateTokenEffect(new FoodToken(), 2)));
            case 252:
                return list(at(new DiesSourceTriggeredAbility(new DestroyTargetEffect()), new TargetNonlandPermanent()));
            case 261:
                return list(at(new SimpleActivatedAbility(
                        new GainAllCreatureTypesTargetEffect(Duration.EndOfTurn), new ManaCostsImpl<>("{1}")
                ), new TargetCreaturePermanent()));
            case 262:
                return list(new MagecraftAbility(new DrawCardSourceControllerEffect(1)));
            case 271:
                return list(at(new SimpleActivatedAbility(new Dice.OneMoreEffect(), new TapSourceCost()), new TargetPlayer()));
            case 272:
                return list(new ProtectionAbility(manaValues("odd mana values", ManaValueParityPredicate.ODD)));
            case 281:
                return list(new LeavesBattlefieldTriggeredAbility(new DrawCardSourceControllerEffect(1)));
            case 282:
                return list(new EntersBattlefieldControlledTriggeredAbility(new BecomesCreatureSourceEffect(
                        new CreatureToken(13, 13, "13/13 Eldrazi creature", SubType.ELDRAZI),
                        CardType.CREATURE, Duration.EndOfTurn
                ).withKeepCreatureSubtypes(true), StaticFilters.FILTER_PERMANENT_A_CREATURE));
            case 291:
                return list(new SkulkAbility());
            case 292:
                return list(new BattleCryAbility());
            case 301:
                return list(new SimpleActivatedAbility(new DrawDiscardControllerEffect(1, 1), new TapSourceCost()));
            case 302:
                ability = new AttacksTriggeredAbility(new GainLifeEffect(3));
                ability.addEffect(new DrawCardSourceControllerEffect(1).concatBy("and"));
                return list(ability);
            case 311:
                return list(at(new SimpleActivatedAbility(
                        new CantBeBlockedByTargetSourceEffect(Duration.EndOfTurn), new ManaCostsImpl<>("{1}")
                ), new TargetCreaturePermanent()));
            case 312:
                ability = new BeginningOfEndStepTriggeredAbility(TargetController.ANY,
                        new AddCountersSourceEffect(CounterType.M1M1.createInstance()), false, DiedAndCreatureCondition.instance);
                ability.addEffect(new DrawCardSourceControllerEffect(1).concatBy("and"));
                return list(ability.setAbilityWord(AbilityWord.MORBID));
            case 321:
                return list(new SimpleActivatedAbility(
                        new BoostSourceEffect(2, 0, Duration.EndOfTurn), new ManaCostsImpl<>("{2}")));
            case 322:
                return list(at(new EntersBattlefieldControlledTriggeredAbility(
                        new DamageTargetEffect(2), StaticFilters.FILTER_PERMANENT_A_CREATURE), new TargetPlayer()));
            case 331:
                return list(new SimpleActivatedAbility(
                        new BoostSourceEffect(1, -1, Duration.EndOfTurn), new ManaCostsImpl<>("{1}")));
            case 332:
                return list(at(new DiesSourceTriggeredAbility(new AddCountersTargetEffect(
                        CounterType.P1P1.createInstance(0), SourcePermanentPowerValue.NOT_NEGATIVE), true
                ), new TargetCreaturePermanent()));
            case 341:
                return list(new AttacksTriggeredAbility(new CreateTokenEffect(new TreasureToken())));
            case 342:
                return list(at(new SimpleActivatedAbility(
                        new GainAbilityTargetEffect(FlyingAbility.getInstance(), Duration.EndOfTurn), new ManaCostsImpl<>("{3}")
                ), new TargetCreaturePermanent()));
            case 351:
                return list(at(new LeavesBattlefieldTriggeredAbility(new DiscardTargetEffect(1)), new TargetPlayer()));
            case 352:
                return list(new LeavesBattlefieldTriggeredAbility(new CreateTokenEffect(new ClownRobotToken(), 5)));
            case 361:
                return list(at(new DiesSourceTriggeredAbility(new ReturnFromGraveyardToHandTargetEffect()),
                        new TargetCardInYourGraveyard(NEITHER_CREATURE_NOR_LAND)));
            case 362:
                return list(new DealsCombatDamageToAPlayerTriggeredAbility(new MillsTwiceEffect(), false, true));
            case 371:
                return list(new WardAbility(new ManaCostsImpl<>("{2}")));
            case 372:
                return list(new ProvokeAbility());
            case 381:
                return list(new AnyColorManaAbility());
            case 382:
                return list(new AttacksTriggeredAbility(new BoostByTypesEffect()).withInterveningIf(NoBrushwaggCondition.instance));
            case 391:
                return list(new SimpleActivatedAbility(new GainLifeEffect(1), new TapSourceCost()));
            case 392:
                return list(new AttacksTriggeredAbility(new TapLikeSizesEffect()));
            case 401:
                return list(new AttacksTriggeredAbility(new AddCountersSourceEffect(CounterType.P1P1.createInstance())));
            case 402:
                return list(new SimpleStaticAbility(new ConditionalContinuousEffect(
                        new GainAbilitySourceEffect(new ProtectionAbility(StaticFilters.FILTER_PERMANENT_NON_CREATURE), Duration.WhileOnBattlefield),
                        MetalcraftCondition.instance,
                        "{this} has protection from noncreature permanents as long as you control three or more artifacts"
                )).setAbilityWord(AbilityWord.METALCRAFT));
            case 411:
                return list(new SimpleActivatedAbility(
                        new BoostControlledEffect(1, 1, Duration.EndOfTurn), new ManaCostsImpl<>("{5}")));
            case 412:
                return list(new ProtectionAbility(SEVERAL_TYPES));
            case 421:
                return list(new HeroicAbility(new AddCountersSourceEffect(CounterType.P1P1.createInstance(2))));
            case 422:
                return list(new ProtectionAbility(manaValues("even mana values", ManaValueParityPredicate.EVEN)));
            case 431:
                return list(new SimpleStaticAbility(new ConditionalContinuousEffect(
                        new BoostSourceEffect(3, 3, Duration.WhileOnBattlefield), HellbentCondition.instance,
                        "{this} gets +3/+3 as long as you have no cards in hand"
                )).setAbilityWord(AbilityWord.HELLBENT));
            case 432:
                ability = new SimpleActivatedAbility(new DamageMultiEffect().setText("it deals X damage "
                        + "divided as you choose among any number of target creatures, where X is its power"), new ManaCostsImpl<>("{2}"));
                ability.addCost(new SacrificeSourceCost());
                return list(at(ability, new TargetCreaturePermanentAmount(SourcePermanentPowerValue.NOT_NEGATIVE)));
            case 441:
                return list(at(new SimpleActivatedAbility(new ExileTargetEffect(), new TapSourceCost()),
                        new TargetCardInGraveyard()));
            case 442:
                ability = new SimpleStaticAbility(new ConditionalContinuousEffect(
                        new BoostSourceEffect(4, 0, Duration.WhileOnBattlefield), ThresholdCondition.instance,
                        "as long as seven or more cards are in your graveyard, {this} gets +4/+0"));
                ability.addEffect(new ConditionalContinuousEffect(
                        new GainAbilitySourceEffect(TrampleAbility.getInstance(), Duration.WhileOnBattlefield),
                        ThresholdCondition.instance, "and has trample"));
                return list(ability.setAbilityWord(AbilityWord.THRESHOLD));
            case 451:
                return list(new ConditionalColorlessManaAbility(2,
                        new ConditionalSpellManaBuilder(CREATURE_SPELLS)));
            case 452:
                return list(at(new BeginningOfCombatTriggeredAbility(new BecomesCreatureTargetEffect(
                        new CreatureToken(4, 4, "4/4 artifact creature with flying")
                                .withType(CardType.ARTIFACT).withAbility(FlyingAbility.getInstance()),
                        false, false, Duration.EndOfTurn)), new TargetPermanent(NONCREATURE_ARTIFACT)));
            case 461:
                return list(at(new SimpleActivatedAbility(
                        new MayCastTargetCardEffect(Duration.EndOfTurn, false), new ExileSourceCost()
                ), new TargetCardInYourGraveyard(NONLAND_CARD)));
            case 462:
                ability = new DiesCreatureTriggeredAbility(
                        new LoseLifeOpponentsEffect(1), false, StaticFilters.FILTER_CONTROLLED_A_CREATURE);
                ability.addEffect(new GainLifeEffect(1).concatBy("and"));
                return list(ability);
            case 471:
                return list(new SimpleActivatedAbility(
                        new SwitchPowerToughnessSourceEffect(Duration.EndOfTurn), new ManaCostsImpl<>("{1}")));
            case 472:
                return list(new AttacksTriggeredAbility(new BoostSourceEffect(5, 5, Duration.EndOfTurn)));
            case 481:
                return list(new LandfallAbility(new AddCountersSourceEffect(CounterType.P1P1.createInstance())));
            case 482:
                return list(new BecomesBlockedByCreatureTriggeredAbility(
                        new BoostTargetEffect(-4, -4, Duration.EndOfTurn).setText("that creature gets -4/-4 until end of turn"), false));
            default:
                throw new IllegalArgumentException("No ability for the sticker " + sticker.getKey());
        }
    }

    private static final FilterCreaturePermanent POWER_FOUR = new FilterCreaturePermanent("creature with power 4 or greater");
    private static final FilterCard NEITHER_CREATURE_NOR_LAND = new FilterCard("noncreature, nonland card from your graveyard");
    private static final FilterCard NONLAND_CARD = new FilterNonlandCard("nonland card from your graveyard");
    private static final FilterSpell CREATURE_SPELLS = new FilterCreatureSpell("creature spells");
    private static final FilterPermanent NONCREATURE_ARTIFACT = new FilterArtifactPermanent("noncreature artifact you control");
    private static final FilterCreaturePermanent SEVERAL_TYPES = new FilterCreaturePermanent("creatures with two or more creature types");

    static {
        POWER_FOUR.add(new PowerPredicate(ComparisonType.MORE_THAN, 3));
        NEITHER_CREATURE_NOR_LAND.add(Predicates.not(CardType.CREATURE.getPredicate()));
        NEITHER_CREATURE_NOR_LAND.add(Predicates.not(CardType.LAND.getPredicate()));
        NONCREATURE_ARTIFACT.add(Predicates.not(CardType.CREATURE.getPredicate()));
        NONCREATURE_ARTIFACT.add(TargetController.YOU.getControllerPredicate());
        SEVERAL_TYPES.add(SeveralCreatureTypesPredicate.instance);
    }

    private static List<Ability> list(Ability... abilities) {
        return Arrays.asList(abilities);
    }

    private static Ability at(Ability ability, Target target) {
        ability.addTarget(target);
        return ability;
    }

    private static FilterObject manaValues(String text, ManaValueParityPredicate parity) {
        FilterObject filter = new FilterObject(text);
        filter.add(parity);
        return filter;
    }
}

enum SeveralCreatureTypesPredicate implements Predicate<Permanent> {
    instance;

    @Override
    public boolean apply(Permanent input, Game game) {
        return CreatureTypes.count(input, game) > 1;
    }
}

final class CreatureTypes {

    private CreatureTypes() {
    }

    static int count(Permanent permanent, Game game) {
        SubTypes types = permanent.getSubtype(game);
        if (types.isAllCreatureTypes()) {
            return SubType.getCreatureTypes().size();
        }
        int found = 0;
        for (SubType type : types) {
            if (type.getSubTypeSet() == SubTypeSet.CreatureType) {
                found++;
            }
        }
        return found;
    }
}

enum DiedAndCreatureCondition implements Condition {
    instance;

    @Override
    public boolean apply(Game game, Ability source) {
        Permanent permanent = source.getSourcePermanentIfItStillExists(game);
        return permanent != null && permanent.isCreature(game) && MorbidCondition.instance.apply(game, source);
    }

    @Override
    public String toString() {
        return "a creature died this turn and this permanent is a creature";
    }
}

enum NoBrushwaggCondition implements Condition {
    instance;

    @Override
    public boolean apply(Game game, Ability source) {
        Permanent permanent = source.getSourcePermanentOrLKI(game);
        return permanent != null && !permanent.hasSubtype(SubType.BRUSHWAGG, game);
    }

    @Override
    public String toString() {
        return "it's not a Brushwagg";
    }
}

class CastForLifeEffect extends AsThoughEffectImpl {

    CastForLifeEffect() {
        super(AsThoughEffectType.CAST_FROM_NOT_OWN_HAND_ZONE, Duration.EndOfGame, Outcome.Benefit);
        staticText = "You may cast this card from your graveyard by paying 2 life in addition to paying its other costs";
    }

    private CastForLifeEffect(final CastForLifeEffect effect) {
        super(effect);
    }

    @Override
    public CastForLifeEffect copy() {
        return new CastForLifeEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        return true;
    }

    @Override
    public boolean applies(UUID objectId, Ability source, UUID affectedControllerId, Game game) {
        Card card = game.getCard(objectId);
        Player player = game.getPlayer(affectedControllerId);
        if (card == null || player == null || card.getSpellAbility() == null
                || !source.isControlledBy(affectedControllerId)
                || !card.getMainCard().getId().equals(source.getSourceId())
                || game.getState().getZone(objectId) != Zone.GRAVEYARD) {
            return false;
        }
        Costs<Cost> costs = new CostsImpl<>();
        costs.addAll(card.getSpellAbility().getCosts());
        costs.add(new PayLifeCost(2));
        player.setCastSourceIdWithAlternateCosts(card.getId(), card.getManaCost(), costs, MageIdentifier.Default);
        return true;
    }
}

class GenericManaBoostEffect extends OneShotEffect {

    GenericManaBoostEffect() {
        super(Outcome.BoostCreature);
        staticText = "{this} gets +X/+X until end of turn, where X is the amount of generic mana in that spell's mana cost";
    }

    private GenericManaBoostEffect(final GenericManaBoostEffect effect) {
        super(effect);
    }

    @Override
    public GenericManaBoostEffect copy() {
        return new GenericManaBoostEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Spell spell = (Spell) getValue("spellCast");
        if (spell == null) {
            return false;
        }
        // An {X} in the cost is generic too, for what was chosen.
        int chosen = spell.getManaValue() - spell.getCard().getManaCost().manaValue();
        int x = spell.getCard().getManaCost().getMana().getGeneric() + Math.max(0, chosen);
        game.addEffect(new BoostSourceEffect(x, x, Duration.EndOfTurn), source);
        return true;
    }
}

class MillsTwiceEffect extends OneShotEffect {

    MillsTwiceEffect() {
        super(Outcome.Benefit);
        staticText = "that player mills twice that many cards";
    }

    private MillsTwiceEffect(final MillsTwiceEffect effect) {
        super(effect);
    }

    @Override
    public MillsTwiceEffect copy() {
        return new MillsTwiceEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(getTargetPointer().getFirst(game, source));
        Integer damage = (Integer) getValue("damage");
        if (player == null || damage == null) {
            return false;
        }
        player.millCards(2 * damage, source, game);
        return true;
    }
}

class BoostByTypesEffect extends OneShotEffect {

    BoostByTypesEffect() {
        super(Outcome.BoostCreature);
        staticText = "it gets +X/+0 until end of turn, where X is the number of supertypes, card types, and subtypes it has";
    }

    private BoostByTypesEffect(final BoostByTypesEffect effect) {
        super(effect);
    }

    @Override
    public BoostByTypesEffect copy() {
        return new BoostByTypesEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Permanent permanent = source.getSourcePermanentIfItStillExists(game);
        if (permanent == null) {
            return false;
        }
        int x = permanent.getSuperType(game).size() + permanent.getCardType(game).size() + CreatureTypes.count(permanent, game);
        for (SubType type : permanent.getSubtype(game)) {
            if (type.getSubTypeSet() != SubTypeSet.CreatureType) {
                x++;
            }
        }
        game.addEffect(new BoostSourceEffect(x, 0, Duration.EndOfTurn), source);
        return true;
    }
}

class TapLikeSizesEffect extends OneShotEffect {

    TapLikeSizesEffect() {
        super(Outcome.Tap);
        staticText = "tap each creature an opponent controls with the same power and/or same toughness as this creature";
    }

    private TapLikeSizesEffect(final TapLikeSizesEffect effect) {
        super(effect);
    }

    @Override
    public TapLikeSizesEffect copy() {
        return new TapLikeSizesEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Permanent permanent = source.getSourcePermanentOrLKI(game);
        if (permanent == null) {
            return false;
        }
        for (Permanent creature : game.getBattlefield().getActivePermanents(
                StaticFilters.FILTER_OPPONENTS_PERMANENT_CREATURE, source.getControllerId(), source, game)) {
            if (creature.getPower().getValue() == permanent.getPower().getValue()
                    || creature.getToughness().getValue() == permanent.getToughness().getValue()) {
                creature.tap(source, game);
            }
        }
        return true;
    }
}
