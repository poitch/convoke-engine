// UNF 134 UNCOMMON Clandestine Chameleon
package convoke.cards;

import convoke.stickers.AbilityStickers;
import convoke.stickers.StickerKind;
import convoke.stickers.Stickers;
import convoke.stickers.Stuck;
import convoke.stickers.TicketsAndStickerAbility;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.effects.ContinuousEffectImpl;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Layer;
import mage.constants.Outcome;
import mage.constants.SubLayer;
import mage.constants.SubType;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;

public final class ClandestineChameleon extends CardImpl implements UsesStickers {

    public ClandestineChameleon(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{G}");
        this.subtype.add(SubType.LIZARD);
        this.subtype.add(SubType.GUEST);
        this.power = new MageInt(4);
        this.toughness = new MageInt(3);

        this.addAbility(new TicketsAndStickerAbility(2));

        // Clandestine Chameleon has all abilities of ability stickers on other permanents you own and cards in your graveyard.
        this.addAbility(new SimpleStaticAbility(new ClandestineChameleonEffect()));
    }

    private ClandestineChameleon(final ClandestineChameleon card) {
        super(card);
    }

    @Override
    public ClandestineChameleon copy() {
        return new ClandestineChameleon(this);
    }
}

class ClandestineChameleonEffect extends ContinuousEffectImpl {

    ClandestineChameleonEffect() {
        super(Duration.WhileOnBattlefield, Layer.AbilityAddingRemovingEffects_6, SubLayer.NA, Outcome.AddAbility);
        staticText = "{this} has all abilities of ability stickers on other permanents you own and cards in your graveyard";
    }

    private ClandestineChameleonEffect(final ClandestineChameleonEffect effect) {
        super(effect);
    }

    @Override
    public ClandestineChameleonEffect copy() {
        return new ClandestineChameleonEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Permanent permanent = game.getPermanent(source.getSourceId());
        Player player = game.getPlayer(source.getControllerId());
        if (permanent == null || player == null) {
            return false;
        }
        for (Stuck stuck : Stickers.all(StickerKind.ABILITY, game)) {
            Permanent other = Stickers.permanent(stuck.getOn(), game);
            if (other != null
                    ? !other.getId().equals(permanent.getId()) && other.isOwnedBy(player.getId())
                    : player.getGraveyard().contains(stuck.getOn())) {
                for (Ability ability : AbilityStickers.of(stuck.getSticker())) {
                    permanent.addAbility(ability, source.getSourceId(), game);
                }
            }
        }
        return true;
    }
}
