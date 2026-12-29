// UNF 177 UNCOMMON Roxi, Publicist to the Stars
package convoke.cards;

import convoke.stickers.PutStickerEffect;
import convoke.stickers.StickerFilters;
import convoke.stickers.StickerKind;
import convoke.stickers.Stickers;
import convoke.stickers.Stuck;
import convoke.stickers.UsesStickers;
import java.util.HashSet;
import java.util.Set;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.dynamicvalue.DynamicValue;
import mage.abilities.effects.Effect;
import mage.abilities.effects.common.continuous.SetBasePowerSourceEffect;
import mage.abilities.keyword.FlyingAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.constants.SuperType;
import mage.constants.Zone;
import mage.game.Game;
import mage.game.permanent.Permanent;
import mage.players.Player;

public final class RoxiPublicistToTheStars extends CardImpl implements UsesStickers {

    public RoxiPublicistToTheStars(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{U}{R}");
        this.supertype.add(SuperType.LEGENDARY);
        this.subtype.add(SubType.HUMAN);
        this.subtype.add(SubType.EMPLOYEE);
        this.power = new MageInt(0);
        this.toughness = new MageInt(4);

        // Flying
        this.addAbility(FlyingAbility.getInstance());

        // Roxi's power is equal to the number of permanents you control with an art sticker plus the number of cards in your graveyard with an art sticker.
        this.addAbility(new SimpleStaticAbility(Zone.ALL, new SetBasePowerSourceEffect(RoxiPublicistToTheStarsValue.instance)));

        // When Roxi enters, distribute up to two art stickers among one or two nonland permanents you own.
        Ability ability = new EntersBattlefieldTriggeredAbility(new PutStickerEffect(StickerKind.ART, StickerFilters.NONLAND)
                .setText("distribute up to two art stickers among one or two nonland permanents you own"));
        ability.addEffect(new PutStickerEffect(StickerKind.ART, StickerFilters.NONLAND).setText(""));
        this.addAbility(ability);
    }

    private RoxiPublicistToTheStars(final RoxiPublicistToTheStars card) {
        super(card);
    }

    @Override
    public RoxiPublicistToTheStars copy() {
        return new RoxiPublicistToTheStars(this);
    }
}

enum RoxiPublicistToTheStarsValue implements DynamicValue {
    instance;

    @Override
    public int calculate(Game game, Ability source, Effect effect) {
        Player player = game.getPlayer(source.getControllerId());
        if (player == null) {
            return 0;
        }
        Set<UUID> found = new HashSet<>();
        for (Stuck stuck : Stickers.all(StickerKind.ART, game)) {
            Permanent permanent = Stickers.permanent(stuck.getOn(), game);
            if (permanent != null ? permanent.isControlledBy(player.getId()) : player.getGraveyard().contains(stuck.getOn())) {
                found.add(stuck.getOn());
            }
        }
        return found.size();
    }

    @Override
    public RoxiPublicistToTheStarsValue copy() {
        return this;
    }

    @Override
    public String toString() {
        return "X";
    }

    @Override
    public String getMessage() {
        return "the number of permanents you control with an art sticker plus the number of cards in your graveyard with an art sticker";
    }
}
