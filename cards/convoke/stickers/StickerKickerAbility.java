package convoke.stickers;

import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.SpellAbility;
import mage.abilities.StaticAbility;
import mage.abilities.costs.Cost;
import mage.abilities.costs.CostImpl;
import mage.abilities.costs.OptionalAdditionalSourceCosts;
import mage.abilities.costs.mana.ManaCost;
import mage.abilities.costs.mana.ManaCosts;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.constants.Outcome;
import mage.constants.Zone;
import mage.counters.CounterType;
import mage.game.Game;
import mage.game.events.GameEvent;
import mage.players.Player;

/**
 * Rule 702.33h: kicker, and "as an additional cost to cast this spell, if it's kicked, you get a ticket
 * counter and you may put a sticker on this spell". What a card says about having been kicked is only
 * about the kickers printed on it (702.33e), so this one leaves none of XMage's marks for those.
 */
public class StickerKickerAbility extends StaticAbility implements OptionalAdditionalSourceCosts {

    private final String mana;

    public StickerKickerAbility(String mana) {
        super(Zone.STACK, null);
        this.mana = mana;
        this.setRuleAtTheTop(true);
    }

    private StickerKickerAbility(final StickerKickerAbility ability) {
        super(ability);
        this.mana = ability.mana;
    }

    @Override
    public StickerKickerAbility copy() {
        return new StickerKickerAbility(this);
    }

    @Override
    public void addOptionalAdditionalCosts(Ability ability, Game game) {
        if (!(ability instanceof SpellAbility)) {
            return;
        }
        Player player = game.getPlayer(ability.getControllerId());
        ManaCosts<ManaCost> cost = new ManaCostsImpl<>(mana);
        if (player == null || !cost.canPay(ability, this, player.getId(), game)
                || !player.chooseUse(Outcome.AIDontUseIt, "Pay " + mana + " for a ticket and a sticker?", ability, game)) {
            return;
        }
        ability.addManaCostsToPay(cost);
        ability.addCost(new TicketAndStickerCost());
        game.fireEvent(GameEvent.getEvent(GameEvent.EventType.KICKED, ability.getSourceId(), ability, player.getId()));
    }

    @Override
    public String getCastMessageSuffix() {
        return "";
    }

    @Override
    public String getRule() {
        return "Sticker kicker " + mana + " <i>(You may pay an additional " + mana
                + " as you cast this spell. If you do, you get {TK}, then you may put a sticker on it.)</i>";
    }
}

class TicketAndStickerCost extends CostImpl {

    TicketAndStickerCost() {
        this.text = "get a ticket counter, and you may put a sticker on this spell";
    }

    private TicketAndStickerCost(final TicketAndStickerCost cost) {
        super(cost);
    }

    @Override
    public TicketAndStickerCost copy() {
        return new TicketAndStickerCost(this);
    }

    @Override
    public boolean canPay(Ability ability, Ability source, UUID controllerId, Game game) {
        return true;
    }

    @Override
    public boolean pay(Ability ability, Game game, Ability source, UUID controllerId, boolean noMana, Cost costToPay) {
        Player player = game.getPlayer(controllerId);
        if (player != null) {
            player.addCounters(CounterType.TICKET.createInstance(), controllerId, source, game);
            Stickers.mayPut(null, game.getCard(source.getSourceId()), source, game);
        }
        paid = true;
        return true;
    }
}
