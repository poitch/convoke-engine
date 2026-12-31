//! Small changes to XMage's Java, made as it is read, and what they call. Each names the exact text
//! it stands for, so that a change of XMage's there is noticed instead of being papered over.
use super::program::Native;
use super::run::{Vm, R};
use super::value::*;
use crate::java::sym::{intern, s};
use rustc_hash::FxHashMap;

/// Java of this engine's own, by class.
const JAVA: &[(&str, &str)] = &[("convoke.Views", include_str!("java/Views.java")), ("convoke.Look", include_str!("java/Look.java")), ("convoke.Fixes", include_str!("java/Fixes.java")), ("convoke.Stops", include_str!("java/Stops.java")), ("org.jsoup.Jsoup", include_str!("java/Jsoup.java"))];
mod cards {
    include!(concat!(env!("OUT_DIR"), "/cards.rs"));
}

pub fn classes() -> impl Iterator<Item = &'static str> {
    JAVA.iter().chain(cards::CARDS).map(|j| j.0)
}
/// The source of one of them.
pub fn java(class: &str) -> Option<&'static str> {
    let card = || cards::CARDS.binary_search_by_key(&class, |j| j.0).ok().map(|i| cards::CARDS[i].1);
    JAVA.iter().find(|j| j.0 == class).map(|j| j.1).or_else(card)
}

/// Our definitions of XMage's cards, by the name of XMage's class.
pub fn definitions() -> &'static [(&'static str, &'static str)] {
    cards::OWN
}

pub struct Printing {
    pub class: &'static str,
    pub set: &'static str,
    pub number: &'static str,
    pub rarity: &'static str,
    pub name: &'static str,
}
/// Cards that XMage does not have. Each says at its top what it was printed as.
pub fn printings() -> impl Iterator<Item = Printing> {
    cards::CARDS.iter().filter(|j| j.0.starts_with("convoke.cards.")).flat_map(|&(class, src)| {
        src.lines().map_while(|l| l.strip_prefix("// ")).filter_map(move |l| {
            let mut p = l.splitn(4, ' ');
            Some(Printing { class, set: p.next()?, number: p.next()?, rarity: p.next()?, name: p.next()? })
        })
    })
}
/// The names of the sticker sheets there are.
pub fn sheets() -> &'static [String] {
    static SHEETS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    SHEETS.get_or_init(|| {
        let src = java("convoke.stickers.StickerSheet").unwrap_or_default();
        let re = regex::Regex::new(r#"sheet\(\d+, "([^"]*)", "([^"]*)", "([^"]*)""#).unwrap();
        re.captures_iter(src).map(|m| format!("{} {} {}", &m[1], &m[2], &m[3])).collect()
    })
}

/// Whether a card goes into an Attraction deck and not into the library.
pub fn attraction(class: &str) -> bool {
    static ALL: std::sync::OnceLock<Vec<&str>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| cards::CARDS.iter().filter(|j| j.1.contains("extends CardImpl implements Attraction")).map(|j| j.0).collect()).contains(&class)
}

pub struct Patch {
    /// The class whose file it is.
    pub class: &'static str,
    pub from: &'static str,
    pub to: &'static str,
    pub times: usize,
}
const fn patch(class: &'static str, times: usize, from: &'static str, to: &'static str) -> Patch {
    Patch { class, from, to, times }
}
const SEEN: &str = "new CardView(card, game, CardUtil.canShowAsControlled(card, createdForPlayerId))";
const SHARED: &str = "convoke.Views.card(card, game, CardUtil.canShowAsControlled(card, createdForPlayerId))";
/// Those dice that a player pays to roll again. What was added to one stays with it.
const AGAIN: &str = "for (List<Integer> again = convoke.attractions.RerollAbility.again(game.getPlayer(playerId), dieResults, dieRolls.size(), game); !again.isEmpty(); again = convoke.attractions.RerollAbility.again(game.getPlayer(playerId), dieResults, dieRolls.size(), game)) {
            for (int die : again) {
                Object other = rollDieInner(outcome, game, source, rollDiceEvent.getRollDieType(), rollDiceEvent.getSides(), chaosSidesAmount, planarSidesAmount, 1);
                dieResults.set(die, other);
                dieRolls.set(die, other instanceof PlanarDieRollResult ? new RollDieResult(0, 0, (PlanarDieRollResult) other) : new RollDieResult((Integer) other, dieRolls.get(die).modifier, null));
                if (other instanceof Integer) dieResults.set(die, dieRolls.get(die).getResult());
            }
        }
        int diceRolledTotal = dieRolls.size();";
/// What changes a result once the dice lie there, before anything is told of them.
const CHANGED: &str = "if (rollDiceEvent.getRollDieType() == RollDieType.NUMERICAL) {
            List<Integer> before = new ArrayList<>();
            for (RollDieResult die : dieRolls) before.add(die.getResult());
            List<Integer> after = convoke.dice.Rolls.after(game.getPlayer(playerId), before, rollDiceEvent.getSides(), game);
            for (int i = 0; i < before.size(); i++) {
                int change = after.get(i) - before.get(i);
                if (change == 0) continue;
                int whole = i * dieResults.size() / before.size();
                dieResults.set(whole, (Integer) dieResults.get(whole) + change);
                dieRolls.set(i, new RollDieResult(dieRolls.get(i).naturalResult, dieRolls.get(i).modifier + change, null));
            }
        }
        // raise affected roll events";
/// What some of XMage's questions begin with that are known by their words. A change of XMage's there
/// is noticed like any other.
pub const LOOPING: &str = "Draw game because of infinite looping?";
pub const LOOK_AT: &str = "Look at ";
pub const PATCHES: &[Patch] = &[
    patch("mage.game.GameImpl", 1, LOOPING, LOOPING),
    patch("mage.players.PlayerImpl", 1, "lookMessage = \"Look at \" +", "lookMessage = \"Look at \" +"),
    // A hand that is revealed does not tell when its cards were drawn.
    patch("mage.players.PlayerImpl", 1, "int last = cards.size();", "cards = convoke.rules.Shown.byName(cards, game); int last = cards.size();"),
    // What was shuffled is called something else from then on. (The cards that Jalum Grifter hides stay on
    // the battlefield with XMage, for everyone to see.)
    patch("mage.players.PlayerImpl", 1, "this.library.shuffle();", "this.library.shuffle(); convoke.Fixes.shuffled(library.getCardList(), game);"),
    patch("mage.cards.g.GhastlyConscription", 1, "Collections.shuffle(cardsToManifest);", "Collections.shuffle(cardsToManifest); convoke.Fixes.shuffled(cardsToManifest, game);"),
    patch("mage.cards.j.JeskaiInfiltrator", 1, "Collections.shuffle(cardsToManifest);", "Collections.shuffle(cardsToManifest); convoke.Fixes.shuffled(cardsToManifest, game);"),
    patch("mage.cards.e.ExposeTheCulprit", 1, "Collections.shuffle(cardsToCloak);", "Collections.shuffle(cardsToCloak); convoke.Fixes.shuffled(cardsToCloak, game);"),
    // It would say the names of those from the library, too.
    patch("mage.cards.b.BecomeAnonymous", 1, "cards.add(permanent);", "cards.getCards(game).forEach(card -> card.setFaceDown(true, game)); cards.add(permanent);"),
    patch("mage.cards.b.BecomeAnonymous", 1, "Set<Card> cardSet = cards.getCards(game);", "Set<Card> cardSet = convoke.Fixes.shuffle(cards.getCards(game), game);"),
    // It may have left before it is paid for.
    patch("mage.cards.v.VaporousDjinn", 1, "if (controller != null) {", "if (controller != null && permanent != null) {"),
    patch("mage.view.PlayerView", 3, SEEN, SHARED),
    patch("mage.view.CardsView", 1, SEEN, SHARED),
    patch("mage.view.ExileView", 1, SEEN, SHARED),
    patch("mage.view.PlayerView", 1, "new PermanentView(permanent, game", "convoke.Views.permanent(permanent, game"),
    patch("mage.view.PlayerView", 1, "new CommanderView(", "convoke.Views.commander("),
    patch("mage.view.CombatGroupView", 2, "new PermanentView(", "convoke.Views.permanent("),
    patch("mage.view.PermanentView", 2, "new CardView(card.copy(), (Game) null)", "convoke.Views.original(card)"),
    patch("mage.view.CardView", 1, "Card card = sourceCard.copy();", "Card card = convoke.Views.copy(sourceCard);"),
    patch("mage.view.CardView", 1, "card.getMeldsToCard()", "convoke.Views.meld(card)"),
    patch("mage.util.ManaUtil", 2, "rule.replaceAll(\"(?i)<i.*?</i>\", \"\")", "convoke.Views.plain(rule)"),
    patch("mage.util.ManaUtil", 2, "rule.matches(regexWhite)", "convoke.Views.symbol(rule, \"W\")"),
    patch("mage.util.ManaUtil", 2, "rule.matches(regexBlue)", "convoke.Views.symbol(rule, \"U\")"),
    patch("mage.util.ManaUtil", 2, "rule.matches(regexBlack)", "convoke.Views.symbol(rule, \"B\")"),
    patch("mage.util.ManaUtil", 2, "rule.matches(regexRed)", "convoke.Views.symbol(rule, \"R\")"),
    patch("mage.util.ManaUtil", 2, "rule.matches(regexGreen)", "convoke.Views.symbol(rule, \"G\")"),
    patch("mage.game.combat.Combat", 1, "controller.selectBlockers(source, game, defenderId);", "convoke.Fixes.block(controller, aiTries, source, game, defenderId);"),
    patch("mage.abilities.mana.ManaOptions", 1, "ConditionalMana condMana = ((ConditionalMana) addMana).copy();", "if (convoke.Fixes.limited(mana, addMana)) { add(convoke.Fixes.sum(mana, addMana)); continue; } ConditionalMana condMana = ((ConditionalMana) addMana).copy();"),
    patch("mage.ConditionalMana", 1, "                addCondition(condition);", "                if (!convoke.Fixes.known(this, condition)) addCondition(condition);"),
    patch("mage.game.combat.Combat", 1, "new TargetDefender(possibleDefenders);", "new TargetDefender(possibleDefenders); convoke.Fixes.attacking(target, creatureId, game);"),
    patch("mage.game.match.MatchImpl", 1, "shufflePlayers();", "if (!convoke.Fixes.seated()) shufflePlayers();"),
    // XMage puts everyone before those who sat down earlier, so turns and priority would go round the wrong way.
    patch("mage.util.CircularList", 1, "add(this.index, element);", "add(convoke.Fixes.seated() ? list.size() : this.index, element);"),
    // The land's {C} and the color it makes for a life are not the same to whoever pays.
    patch("mage.player.human.HumanPlayer", 1, "ManaUtil.tryToAutoPay(unpaid, useableAbilities);", "convoke.Fixes.ways(unpaid, useableAbilities);"),
    // The score, whether it is rated, how many wins it takes: nothing that is so of our games.
    patch("mage.game.match.MatchImpl", 1, "sb.append(\"<br/><b>Match score:</b><br/>\");", "if (convoke.Fixes.seated()) return \"Game has started\"; sb.append(\"<br/><b>Match score:</b><br/>\");"),
    patch("mage.player.ai.ComputerPlayer7", 1, "root = root.children.get(0);", "root = convoke.Fixes.chosen(root.children.get(0));"),
    patch("mage.player.ai.ComputerPlayer7", 1, "logger.info(\"AI player can't find next action: \" + getName());", "root = null;"),
    // A card that is on the battlefield leaves it as the permanent it is there.
    patch("mage.abilities.keyword.ForetellAbility", 1, "controller.moveCardsToExile(card, source, game, false, exileId,", "controller.moveCardsToExile(game.getPermanent(card.getId()) == null ? card : game.getPermanent(card.getId()), source, game, false, exileId,"),
    // It may have exiled nothing as it entered.
    patch("mage.cards.d.Dermotaxi", 1, "game.getCard(sourcePermanent.getImprinted().get(0));", "sourcePermanent.getImprinted().isEmpty() ? null : game.getCard(sourcePermanent.getImprinted().get(0));"),
    patch("mage.game.GameImpl", 1, "Map<Player, Card> playerCompanionMap = new HashMap<>();", "convoke.attractions.Attractions.deal(this); convoke.stickers.Stickers.deal(this); convoke.rules.CircledColorsAbility.circle(this); Map<Player, Card> playerCompanionMap = new HashMap<>();"),
    patch("mage.game.ZonesHandler", 1, "game.setZone(event.getTargetId(), event.getToZone());", "game.setZone(event.getTargetId(), event.getToZone()); convoke.stickers.Stickers.moved(event.getTargetId(), event.getToZone(), game);"),
    patch("mage.players.PlayerImpl", 1, "int min = dieResults.stream().map(Integer.class::cast).mapToInt(Integer::intValue).min().orElse(0);", "int min = convoke.stickers.Dice.ignored(rollDiceEvent, dieResults, i, game);"),
    patch("mage.players.PlayerImpl", 1, "this.choose(Outcome.Neutral, choice, game);\n            final RollDieResult chosen", "convoke.stickers.Dice.chooser(this, rollDiceEvent, game).choose(Outcome.Neutral, choice, game);\n            final RollDieResult chosen"),
    patch("mage.game.ZonesHandler", 1, "game.addCommander(new Commander(card));", "if (!convoke.attractions.Attractions.junked(card, game)) game.addCommander(new Commander(card));"),
    patch("mage.cards.CardImpl", 1, "for (CommandObject commandObject : game.getState().getCommand()) {", "removed = convoke.attractions.Attractions.leaves(this, game); for (CommandObject commandObject : game.getState().getCommand()) {"),
    patch("mage.game.turn.PreCombatMainStep", 1, "saga.addCounters(CounterType.LORE.createInstance(), activePlayerId, null, game, false);\n            }\n        }", "saga.addCounters(CounterType.LORE.createInstance(), activePlayerId, null, game, false);\n            }\n        }\n        convoke.attractions.Attractions.mainPhase(activePlayerId, game);"),
    patch("mage.players.PlayerImpl", 1, "game.fireEvent(new DieRolledEvent(source, this.getId(), rollDiceEvent.getRollDieType(), rollDiceEvent.getSides(), result.naturalResult, result.modifier, result.planarResult));", "convoke.attractions.Attractions.rolled(new DieRolledEvent(source, this.getId(), rollDiceEvent.getRollDieType(), rollDiceEvent.getSides(), result.naturalResult, result.modifier, result.planarResult), game);"),
    patch("mage.players.PlayerImpl", 1, "int diceRolledTotal = dieRolls.size();", AGAIN),
    // A result with its modifiers is what the card that had the die rolled gets, not only what looks on.
    patch("mage.players.PlayerImpl", 1, "rollResult = naturalResult;", "rollResult = naturalResult + rollDieEvent.getResultModifier();"),
    patch("mage.players.PlayerImpl", 1, "totalSum += singleResult;", "totalSum += singleResult + rollDieEvent.getResultModifier();"),
    patch("mage.players.PlayerImpl", 1, "// raise affected roll events", CHANGED),
    patch("mage.game.combat.CombatGroup", 1, "return Math.max(0, permanent.getPower().getValue());", "return Math.max(0, convoke.rules.NegativePowerAbility.power(permanent, game));"),
    patch("mage.game.combat.Combat", 1, "} while (!game.getCombat().checkAttackRestrictions(player, game));", "} while (!game.getCombat().checkAttackRestrictions(player, game)); convoke.rules.AttacksToo.pull(player, game);"),
    patch("mage.game.combat.CombatGroup", 1, "if (!blocked || hasTrample(attacker)) {\n                    defenderDamage(", "if (!blocked && convoke.rules.AimedDamageAbility.aim(attacker, getDamageValueFromPermanent(attacker, game), defendingPlayerId, game)) {\n                    continue;\n                }\n                if (!blocked || hasTrample(attacker)) {\n                    defenderDamage("),
    patch("mage.game.combat.CombatGroup", 1, "public void applyDamage(Game game) {", "public void applyDamage(Game game) { convoke.rules.AimedDamageAbility.deal(attackers, game);"),
    patch("mage.abilities.AbilityImpl", 1, "if (!getModes().choose(game, this)) {", "convoke.rules.ModesOfX.count(this, game); if (!getModes().choose(game, this)) {"),
    patch("mage.abilities.Modes", 1, "if (this.getSelectedModes().size() >= MAX_MODES_TO_SELECT) {", "if (this.getSelectedModes().size() >= Math.max(MAX_MODES_TO_SELECT, this.getMinModes())) {"),
    patch("mage.abilities.ActivatedAbilityImpl", 1, "return isControlledByPlayer(playerId, game);", "return isControlledByPlayer(playerId, game) || convoke.rules.Piracy.may(this, playerId, game);"),
    patch("mage.abilities.keyword.ForetellAbility", 1, "public class ForetellAbility extends SpecialAction {\n\n    private final ManaCosts<ManaCost> foretellCost;", "public class ForetellAbility extends SpecialAction {\n\n    public final ManaCosts<ManaCost> foretellCost;"),
    patch("mage.abilities.effects.common.DestroyAllEffect", 1, "private final FilterPermanent filter;", "public final FilterPermanent filter;"),
    patch("mage.abilities.effects.mana.ManaEffect", 1, "Mana manaToAdd = produceMana(game, source);", "Mana manaToAdd = convoke.rules.Piracy.only(produceMana(game, source), source, game);"),
    patch("mage.abilities.effects.common.PlaneswalkEffect", 1, "Plane.createRandomPlane();", "convoke.rules.PlanarChoiceAbility.next(controller, planesVisited, game);"),
    patch("mage.abilities.effects.common.RollPlanarDieEffect", 1, "controller.rollPlanarDie(outcome, source, game);", "convoke.rules.Chaos.ensues(this) ? PlanarDieRollResult.CHAOS_ROLL : controller.rollPlanarDie(outcome, source, game);"),
    patch("mage.abilities.keyword.CastFromGraveyardAbility", 1, "return ((SplitCard) card).getLeftHalfCard().getSpellAbility().canActivate(playerId, game);", "return convoke.rules.Lent.canActivate(((SplitCard) card).getLeftHalfCard().getSpellAbility(), playerId, game);"),
    patch("mage.abilities.keyword.CastFromGraveyardAbility", 1, "return ((SplitCard) card).getRightHalfCard().getSpellAbility().canActivate(playerId, game);", "return convoke.rules.Lent.canActivate(((SplitCard) card).getRightHalfCard().getSpellAbility(), playerId, game);"),
    patch("mage.abilities.keyword.CastFromGraveyardAbility", 1, "return ((ModalDoubleFacedCard) card).getLeftHalfCard().getSpellAbility().canActivate(playerId, game);", "return convoke.rules.Lent.canActivate(((ModalDoubleFacedCard) card).getLeftHalfCard().getSpellAbility(), playerId, game);"),
    patch("mage.abilities.keyword.CastFromGraveyardAbility", 1, "return ((ModalDoubleFacedCard) card).getRightHalfCard().getSpellAbility().canActivate(playerId, game);", "return convoke.rules.Lent.canActivate(((ModalDoubleFacedCard) card).getRightHalfCard().getSpellAbility(), playerId, game);"),
    patch("mage.abilities.keyword.CastFromGraveyardAbility", 1, "return card.getSpellAbility().canActivate(playerId, game);", "return convoke.rules.Lent.canActivate(card.getSpellAbility(), playerId, game);"),
    patch("mage.abilities.keyword.DisturbAbility", 1, "return card.getSpellAbility().canActivate(playerId, game);", "return convoke.rules.Lent.canActivate(card.getSpellAbility(), playerId, game);"),
    patch("mage.abilities.AbilityImpl", 1, "boolean effectResult = effect.apply(game, this);", "boolean effectResult = convoke.rules.Words.apply(effect, this, game);"),
    patch("mage.game.permanent.token.TokenImpl", 1, "CreateTokenEvent event = new CreateTokenEvent(source, controllerId, amount, tokens);", "tokens.forEach(token -> convoke.rules.Words.change(token, source, game)); CreateTokenEvent event = new CreateTokenEvent(source, controllerId, amount, tokens);"),
    patch("mage.game.permanent.token.TokenImpl", 1, "newPermanent.setTapped(tapped);", "newPermanent.setTapped(tapped); if (!created) { convoke.rules.ChangedWordsEffect.becomes(source, newPermanent, game); }"),
    patch("mage.game.stack.Spell", 1, "new Spell(copiedPart, this.ability.copySpell(this.card, copiedPart),", "new Spell(copiedPart, convoke.rules.Words.unchanged(this.ability, game).copySpell(this.card, copiedPart),"),
    patch("mage.game.stack.Spell", 1, "SpellAbility newAbility = spellAbility.copy(); // e.g. spliced spell", "SpellAbility newAbility = convoke.rules.Words.unchanged(spellAbility, game).copy(); // e.g. spliced spell"),
    patch("mage.game.stack.Spell", 1, "spellCopy.syncZoneChangeCounterOnStack(this, game);", "spellCopy.syncZoneChangeCounterOnStack(this, game); convoke.rules.SwirledWordsEffect.see(spellCopy, game);"),
    // The color of all color words in a spell. Empty if they are as before, and null as long as nobody has seen to it.
    patch("mage.game.stack.Spell", 1, "private boolean prototyped;", "private boolean prototyped; public String swirled;"),
    patch("mage.game.stack.Spell", 1, "this.prototyped = spell.prototyped;", "this.prototyped = spell.prototyped; this.swirled = spell.swirled;"),
    // With a game, it is a copy without the words that were changed.
    patch("mage.game.stack.Spell", 1, "protected Spell(final Spell spell) {", "protected Spell(final Spell spell) { this(spell, null); } public Spell(final Spell spell, Game game) {"),
    patch("mage.game.stack.Spell", 1, "this.spellAbilities.add(spellAbility.copy());", "this.spellAbilities.add((game == null ? spellAbility : convoke.rules.Words.unchanged(spellAbility, game)).copy());"),
    patch("mage.game.stack.Spell", 1, "return card.getRules(game);", "return convoke.rules.Words.text(this, card.getRules(game), game);"),
    patch("mage.abilities.SpellAbility", 1, "return super.canChooseTarget(game, playerId);", "SpellAbility cast = convoke.rules.SwirledWordsEffect.cast(this, game); return canChooseTargetAbility(cast, cast.getModes(), game, playerId);"),
    patch("mage.abilities.SpellAbility", 1, "return canChooseTargetAbility(abilityToModify, getModes(), game, abilityToModify.getControllerId());", "return canChooseTargetAbility(abilityToModify, convoke.rules.SwirledWordsEffect.cast(this, game).getModes(), game, abilityToModify.getControllerId());"),
    patch("mage.abilities.AbilityImpl", 1, "game.getContinuousEffects().applySpliceEffects(this, game);", "convoke.rules.Paying.begins(this); game.getContinuousEffects().applySpliceEffects(this, game); convoke.rules.SwirledWordsEffect.see(game.getStack().getSpell(getId()), game);"),
    patch("mage.abilities.AbilityImpl", 1, "private TargetAdjuster targetAdjuster = null;", "public TargetAdjuster targetAdjuster = null;"),
    patch("mage.abilities.effects.EffectImpl", 1, "protected Map<String, Object> values;", "public Map<String, Object> values;"),
    patch("mage.target.TargetImpl", 1, "private void rememberZoneChangeCounter(UUID id, Game game) {", "public void chosenAs(TargetImpl other) { targets.clear(); targets.putAll(other.targets); zoneChangeCounters.clear(); zoneChangeCounters.putAll(other.zoneChangeCounters); chosen = other.chosen; } private void rememberZoneChangeCounter(UUID id, Game game) {"),
    patch("mage.abilities.effects.ContinuousEffects", 1, "if (!effect.isUsed()) {", "if (!effect.isUsed() && !convoke.rules.StaysPut.from(effect, event, game)) {"),
    patch("mage.abilities.effects.ContinuousEffects", 1, "if (effect.applies(idToCheck, affectedAbility, ability, game, controllerId)) {", "if (effect.applies(idToCheck, affectedAbility, ability, game, controllerId) && !convoke.rules.Lent.passedOn(effect, possibleApprovingObjects)) {"),
    patch("mage.abilities.AbilityImpl", 1, "// 2. ADDITIONAL COST", "if (alternativeChosen != null) { convoke.rules.Paying.alternative(this); }"),
    patch("mage.players.ManaPool", 1, "public boolean pay(ManaType manaType, Ability ability, Filter filter, Game game, Cost costToPay, Mana usedManaToPay) {", "public boolean pay(ManaType manaType, Ability ability, Filter filter, Game game, Cost costToPay, Mana usedManaToPay) { convoke.rules.Paying.with(usedManaToPay); try { return spend(manaType, ability, filter, game, costToPay, usedManaToPay); } finally { convoke.rules.Paying.with(null); } } private boolean spend(ManaType manaType, Ability ability, Filter filter, Game game, Cost costToPay, Mana usedManaToPay) {"),
    patch("mage.player.ai.ComputerPlayer", 1, "ManaType possibleAsThoughPoolManaType = game.getContinuousEffects().asThoughMana(checkType, possiblePoolItem, abilityToPay.getSourceId(), abilityToPay, abilityToPay.getControllerId(), game);", "ManaType possibleAsThoughPoolManaType = convoke.rules.Paying.asThough(checkType, possiblePoolItem, abilityToPay, checkCost, game);"),
    // What is left of a cost is known by the same mana as the cost.
    patch("mage.abilities.costs.mana.GenericManaCost", 1, "return unpaid;", "unpaid.usedManaToPay = usedManaToPay; return unpaid;"),
    patch("mage.abilities.costs.mana.ColorlessManaCost", 1, "return unpaid;", "unpaid.usedManaToPay = usedManaToPay; return unpaid;"),
    // Ours come with the card that needs them, and what asks for one goes without.
    patch("mage.game.GameState", 1, "return watcherClass.cast(getWatcher(watcherKey));", "return !watchers.containsKey(watcherKey) && watcherClass.getName().startsWith(\"convoke.\") ? null : watcherClass.cast(getWatcher(watcherKey));"),
    // Which source has marked how much of the damage: this comes and goes with the damage.
    patch("mage.game.permanent.PermanentImpl", 1, "protected int damage;", "protected int damage; public Map<MageObjectReference, Integer> marks;"),
    patch("mage.game.permanent.PermanentImpl", 1, "this.damage = permanent.damage;", "this.damage = permanent.damage; this.marks = permanent.marks;"),
    patch("mage.game.permanent.PermanentImpl", 1, "this.damage = CardUtil.overflowInc(this.damage, actualDamageDone);", "this.damage = CardUtil.overflowInc(this.damage, actualDamageDone); this.marks = convoke.rules.Marks.add(this.marks, attackerId, attacker, source, actualDamageDone, game);"),
    patch("mage.game.permanent.PermanentImpl", 2, "damage = 0;", "damage = 0; this.marks = null;"),
    patch("mage.game.GameImpl", 1, "filterLegendName.add(new NamePredicate(legend.getName()));", "filterLegendName.add((mage.filter.predicate.Predicate<MageObject>) (other, game) -> CardUtil.haveSameNames(other, legend));"),
    patch("mage.filter.predicate.mageobject.NamePredicate", 1, "String[] inputNames = extractNames(input.getName());", "if (convoke.rules.EveryNameAbility.has(input, name)) { return true; } String[] inputNames = extractNames(input.getName());"),
    patch("mage.filter.predicate.mageobject.ChosenNamePredicate", 1, "return CardUtil.haveSameNames(input.getObject().getName(), cardName);", "return convoke.rules.EveryNameAbility.has(input.getObject(), cardName) || CardUtil.haveSameNames(input.getObject().getName(), cardName);"),
    patch("mage.util.CardUtil", 1, "return object1 != null && object2 != null && haveSameNames(object1.getName(), object2.getName());", "return object1 != null && object2 != null && (convoke.rules.EveryNameAbility.share(object1, object2) || haveSameNames(object1.getName(), object2.getName()));"),
    patch("mage.game.GameImpl", 1, "AtomicBoolean somethingHappened = new AtomicBoolean(false);", "AtomicBoolean somethingHappened = new AtomicBoolean(convoke.rules.Sectors.assign(this));"),
    patch("mage.player.human.HumanPlayer", 1, "java.util.List<? extends Card> pile2, Game game) {", "java.util.List<? extends Card> pile2, Game game) { convoke.rules.PilesWatcher.choosing(game);"),
    patch("mage.player.ai.ComputerPlayer", 1, "List<? extends Card> pile2, Game game) {", "List<? extends Card> pile2, Game game) { convoke.rules.PilesWatcher.choosing(game);"),
    patch("mage.cards.s.SixyBeast", 1, "int guessedAmount = opponent.getAmount(", "convoke.rules.PilesWatcher.guessing(game); int guessedAmount = opponent.getAmount("),
];

/// The source of a class as it is to be read, and the patches that no longer fit it.
pub fn patched(class: &str, mut src: String) -> (String, Vec<String>) {
    let mut lost = vec![];
    for p in PATCHES.iter().filter(|p| p.class == class) {
        let n = src.matches(p.from).count();
        if n != p.times {
            lost.push(format!("{class}: {:?} is there {n} times, not {}", p.from, p.times));
        }
        src = src.replace(p.from, p.to);
    }
    (src, lost)
}

/// What stands for all that is mended in a class, if anything is: another one when that changes.
pub fn mark(class: &str) -> Option<String> {
    let all: String = PATCHES.iter().filter(|p| p.class == class).map(|p| format!("{}\0{}\0{}\0", p.times, p.from, p.to)).collect();
    (!all.is_empty()).then(|| format!("{:016x}", crate::upstream::fnv(&all)))
}

/// What was made for one moment's views, by the kind of thing, the object it shows and how much of it.
pub type Moment = FxHashMap<(u8, H, bool), V>;

fn shared(vm: &mut Vm, kind: u8, of: &V, all: bool, name: &str, a: &[V]) -> R<V> {
    let make = |vm: &mut Vm| vm.original("convoke.Views", name, &V::Null, a);
    let V::Obj(h) = of else { return make(vm) };
    let key = (kind, *h, all);
    match vm.moment.as_ref().map(|m| m.get(&key).cloned()) {
        None => make(vm),
        Some(Some(v)) => Ok(v),
        Some(None) => {
            let v = make(vm)?;
            if let Some(m) = &mut vm.moment {
                m.insert(key, v.clone());
            }
            Ok(v)
        }
    }
}
/// Whether both are the same, or of one class with the same in them, a few steps down.
fn alike(vm: &Vm, a: &V, b: &V, deep: u32) -> bool {
    if super::run::same(a, b) {
        return true;
    }
    let (V::Obj(a), V::Obj(b), true) = (a, b, deep > 0) else { return false };
    let (a, b) = (vm.heap.get(*a), vm.heap.get(*b));
    let list = match (&a.base, &b.base) {
        (Base::None, Base::None) => true,
        (Base::List(a), Base::List(b)) => a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| alike(vm, a, b, deep - 1)),
        // Nothing is said about the others: then they count as different.
        _ => false,
    };
    list && a.cls == b.cls && a.f.len() == b.f.len() && (0..a.f.len()).all(|i| alike(vm, &a.f.at(i), &b.f.at(i), deep - 1))
}
/// Whose card it is only matters while it lies face down.
fn hidden(vm: &mut Vm, card: &V, game: &V, controlled: bool) -> R<bool> {
    Ok(controlled && !game.is_null() && vm.call_str(card, "isFaceDown", std::slice::from_ref(game))?.truthy())
}
fn viewed_by(vm: &mut Vm, card: &V, viewer: &V) -> R<bool> {
    let whose = vm.call_str(card, "getControllerOrOwnerId", &[])?;
    Ok(matches!((whose, viewer), (V::Id(a), V::Id(b)) if a == *b))
}

pub const NATIVES: &[(&str, &str, Native)] = &[
    ("mage.game.GameImpl", "rollbackTurnsExecution", |vm, this, a| {
        // The turns before this one were written small while the game waited.
        let V::Obj(m) = vm.field(this, s::gameStatesRollBack)? else { return Err(vm.npe("rollback")) };
        if let Some(V::Obj(h)) = super::jdk::map_get(vm, m, &a[0])? {
            vm.heap.thaw(h);
        }
        vm.original("mage.game.GameImpl", "rollbackTurnsExecution", this, a)
    }),
    ("mage.game.GameStates", "rollback", |vm, this, a| {
        // So were the moments before what was done in this turn.
        let out = vm.original("mage.game.GameStates", "rollback", this, a)?;
        if let V::Obj(h) = out {
            vm.heap.thaw(h);
        }
        Ok(out)
    }),
    ("mage.game.GameStates", "get", |vm, this, a| {
        let out = vm.original("mage.game.GameStates", "get", this, a)?;
        if let V::Obj(h) = out {
            vm.heap.thaw(h);
        }
        Ok(out)
    }),
    ("convoke.Fixes", "alike", |vm, _, a| Ok(V::Bool(alike(vm, &a[0], &a[1], 5)))),
    ("convoke.Fixes", "tell", |vm, _, a| {
        let mut all = super::jdk::items(vm, &a[0])?;
        for x in &mut all {
            if !matches!(x, V::Id(_)) {
                *x = vm.call_str(x, "getId", &[])?;
            }
        }
        vm.emit(intern("shuffled"), all)?;
        Ok(V::Null)
    }),
    ("convoke.rules.Words", "swap", super::words::swap),
    ("convoke.rules.Words", "shared", super::words::shared),
    ("convoke.rules.Words", "restore", super::words::restore),
    ("convoke.Fixes", "sameScope", |vm, _, a| {
        let (one, other) = (vm.field(&a[0], intern("scope"))?, vm.field(&a[1], intern("scope"))?);
        Ok(V::Bool(super::run::same(&one, &other)))
    }),
    ("convoke.Views", "card", |vm, _, a| {
        let all = hidden(vm, &a[0], &a[1], a[2].truthy())?;
        shared(vm, 0, &a[0], all, "card", a)
    }),
    ("convoke.Views", "permanent", |vm, _, a| {
        // Its controller also sees the card it is.
        let all = viewed_by(vm, &a[0], &a[2])?;
        shared(vm, 1, &a[0], all, "permanent", a)
    }),
    ("convoke.Views", "commander", |vm, _, a| {
        let mine = viewed_by(vm, &a[1], &a[3])?;
        let all = hidden(vm, &a[1], &a[2], mine)?;
        shared(vm, 2, &a[0], all, "commander", a)
    }),
    ("convoke.Views", "original", |vm, _, a| shared(vm, 3, &a[0], true, "original", a)),
    ("convoke.Views", "copy", |vm, _, a| {
        // A view only reads, and is all that is left of the moment.
        if vm.moment.is_some() { Ok(a[0].clone()) } else { vm.original("convoke.Views", "copy", &V::Null, a) }
    }),
    ("convoke.Views", "meld", |vm, _, a| {
        let id = vm.call_str(&a[0], "getId", &[])?;
        vm.numbered(&id, |vm| vm.call_str(&a[0], "getMeldsToCard", &[]))
    }),
    ("convoke.Views", "plain", |vm, _, a| {
        let t = vm.str(&a[0])?;
        Ok(match plain(&t) {
            Some(p) => V::str(p),
            None => a[0].clone(),
        })
    }),
    ("convoke.Views", "symbol", |vm, _, a| {
        let (t, l) = (vm.str(&a[0])?, vm.str(&a[1])?);
        Ok(V::Bool(symbol(&t, l.as_bytes()[0])))
    }),
];

/// The text without its italics, or nothing when it has none.
fn plain(t: &str) -> Option<String> {
    let b = t.as_bytes();
    let find = |from: usize, what: &[u8]| (from..(b.len() + 1).saturating_sub(what.len())).find(|&i| b[i..i + what.len()].eq_ignore_ascii_case(what));
    let mut out: Option<String> = None;
    let mut at = 0;
    while let Some(i) = find(at, b"<i") {
        // The dot of Java's patterns stops at the end of a line.
        let end = find(i + 2, b"</i>").filter(|&e| !breaks(&t[i..e]));
        let o = out.get_or_insert_default();
        match end {
            Some(e) => {
                o.push_str(&t[at..i]);
                at = e + 4;
            }
            None => {
                o.push_str(&t[at..i + 2]);
                at = i + 2;
            }
        }
    }
    out.map(|o| o + &t[at..])
}
fn breaks(t: &str) -> bool {
    t.contains(['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}'])
}
/// A symbol like `{W}`, `{2/W}` or `{W/P}`, in a text of one line.
fn symbol(t: &str, letter: u8) -> bool {
    let b = t.as_bytes();
    let mut at = 0;
    while let Some(i) = b[at..].iter().position(|&c| c == b'{').map(|i| i + at) {
        at = i + 1;
        // What lies between is a few letters, so bytes stand for characters.
        let Some(n) = b[at..].iter().take(6).position(|&c| c == b'}') else { continue };
        let inside = &b[at..at + n];
        if inside.iter().enumerate().any(|(k, &c)| c == letter && k <= 2 && n - k - 1 <= 2) {
            return !breaks(t);
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A card without its line at the top would only be missing, with nothing to say so.
    #[test]
    fn every_card_says_what_it_was_printed_as() {
        let cards: Vec<_> = classes().filter(|c| c.starts_with("convoke.cards.")).collect();
        assert!(!cards.is_empty());
        for class in cards {
            let mine: Vec<_> = printings().filter(|p| p.class == class).collect();
            assert!(!mine.is_empty(), "{class} has no printing");
            for p in mine {
                assert!(["COMMON", "UNCOMMON", "RARE", "MYTHIC", "SPECIAL"].contains(&p.rarity), "{class}: {}", p.rarity);
                assert!(p.number.starts_with(|c: char| c.is_ascii_digit()), "{class}: {}", p.number);
                assert!(p.name.is_ascii(), "{class}: names are looked up without accents");
            }
        }
        assert_eq!(sheets().len(), 48);
        assert_eq!(classes().filter(|c| attraction(c)).count(), 22);
    }

    #[test]
    fn finds_what_xmages_patterns_find() {
        let rule = regex::Regex::new(r"^.*\x7b.{0,2}W.{0,2}\x7d.*$").unwrap();
        let italics = regex::Regex::new(r"(?i)<i.*?</i>").unwrap();
        for t in [
            "", "{W}", "Add {G}.", "{2/W}: Add {W/P}.", "{W/U/P}", "W {T}", "{T}: Add {C}. <i>({W} is white.)</i>", "<I>{W}</I> and {W}", "<i>{W}", "a <i class='x'>{W}</i><i></i> b",
            "{{W}}", "{abW}", "{abcW}", "{Wab}", "{Wabc}", "{", "{W", "}W{", "a\n{W}", "<i>a\nb</i> {W}", "<img src='x'> {U} </i> {W}",
        ] {
            let p = plain(t).unwrap_or(t.into());
            assert_eq!(p, italics.replace_all(t, ""), "{t:?}");
            assert_eq!(symbol(t, b'W'), rule.is_match(t), "{t:?}");
        }
    }
}
