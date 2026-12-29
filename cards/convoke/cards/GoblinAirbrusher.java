// UNF 108 UNCOMMON Goblin Airbrusher
package convoke.cards;

import convoke.stickers.PutStickerTriggeredAbility;
import convoke.stickers.StickerKind;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.effects.OneShotEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.permanent.token.TreasureToken;

public final class GoblinAirbrusher extends CardImpl {

    public GoblinAirbrusher(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{1}{R}");
        this.subtype.add(SubType.GOBLIN);
        this.subtype.add(SubType.EMPLOYEE);
        this.power = new MageInt(2);
        this.toughness = new MageInt(1);

        // Whenever you place a sticker, create a Treasure token. If it's an art sticker, instead create two Treasure tokens.
        this.addAbility(new PutStickerTriggeredAbility(Zone.BATTLEFIELD, new GoblinAirbrusherEffect(), false,
                null, PutStickerTriggeredAbility.On.ANYTHING));
    }

    private GoblinAirbrusher(final GoblinAirbrusher card) {
        super(card);
    }

    @Override
    public GoblinAirbrusher copy() {
        return new GoblinAirbrusher(this);
    }
}

class GoblinAirbrusherEffect extends OneShotEffect {

    GoblinAirbrusherEffect() {
        super(Outcome.PutCreatureInPlay);
        staticText = "create a Treasure token. If it's an art sticker, instead create two Treasure tokens";
    }

    private GoblinAirbrusherEffect(final GoblinAirbrusherEffect effect) {
        super(effect);
    }

    @Override
    public GoblinAirbrusherEffect copy() {
        return new GoblinAirbrusherEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        return new TreasureToken().putOntoBattlefield(getValue("sticker") == StickerKind.ART ? 2 : 1, game, source);
    }
}
