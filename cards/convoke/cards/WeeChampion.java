// UNF 127 COMMON Wee Champion
package convoke.cards;

import convoke.stickers.PutStickerTriggeredAbility;
import convoke.stickers.StickerKind;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.continuous.BoostSourceEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.Zone;
import mage.counters.CounterType;
import mage.game.Game;
import mage.game.permanent.Permanent;

public final class WeeChampion extends CardImpl {

    public WeeChampion(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{R}");
        this.subtype.add(SubType.MINOTAUR);
        this.subtype.add(SubType.CHILD);
        this.subtype.add(SubType.GUEST);
        this.power = new MageInt(0);
        this.toughness = new MageInt(1);

        // Whenever you place a sticker, this creature gets +1/+1 until end of turn. If it's an art sticker, instead put a +1/+1 counter on this creature.
        this.addAbility(new PutStickerTriggeredAbility(Zone.BATTLEFIELD, new WeeChampionEffect(), false,
                null, PutStickerTriggeredAbility.On.ANYTHING));
    }

    private WeeChampion(final WeeChampion card) {
        super(card);
    }

    @Override
    public WeeChampion copy() {
        return new WeeChampion(this);
    }
}

class WeeChampionEffect extends OneShotEffect {

    WeeChampionEffect() {
        super(Outcome.BoostCreature);
        staticText = "{this} gets +1/+1 until end of turn. If it's an art sticker, instead put a +1/+1 counter on {this}";
    }

    private WeeChampionEffect(final WeeChampionEffect effect) {
        super(effect);
    }

    @Override
    public WeeChampionEffect copy() {
        return new WeeChampionEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Permanent permanent = source.getSourcePermanentIfItStillExists(game);
        if (permanent == null) {
            return false;
        }
        if (getValue("sticker") == StickerKind.ART) {
            return permanent.addCounters(CounterType.P1P1.createInstance(), source.getControllerId(), source, game);
        }
        game.addEffect(new BoostSourceEffect(1, 1, Duration.EndOfTurn), source);
        return true;
    }
}
