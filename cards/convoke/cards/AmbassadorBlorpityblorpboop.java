// UNF 161 UNCOMMON Ambassador Blorpityblorpboop
package convoke.cards;

import convoke.stickers.StickerKind;
import convoke.stickers.Stickers;
import convoke.stickers.Stuck;
import convoke.stickers.TicketsAndStickerAbility;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.continuous.SetBasePowerToughnessSourceEffect;
import mage.abilities.triggers.BeginningOfCombatTriggeredAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.constants.SuperType;
import mage.constants.TargetController;
import mage.game.Game;
import mage.game.permanent.Permanent;

public final class AmbassadorBlorpityblorpboop extends CardImpl implements UsesStickers {

    public AmbassadorBlorpityblorpboop(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{3}{G}{U}");
        this.supertype.add(SuperType.LEGENDARY);
        this.subtype.add(SubType.ALIEN);
        this.subtype.add(SubType.ADVISOR);
        this.subtype.add(SubType.GUEST);
        this.power = new MageInt(3);
        this.toughness = new MageInt(3);

        this.addAbility(new TicketsAndStickerAbility(3));

        // At the beginning of each combat, you may have Ambassador Blorpityblorpboop's base power become equal to the total power of all stickers on permanents you control and its base toughness become equal to those stickers' total toughness.
        this.addAbility(new BeginningOfCombatTriggeredAbility(TargetController.ANY, new AmbassadorBlorpityblorpboopEffect(), true));
    }

    private AmbassadorBlorpityblorpboop(final AmbassadorBlorpityblorpboop card) {
        super(card);
    }

    @Override
    public AmbassadorBlorpityblorpboop copy() {
        return new AmbassadorBlorpityblorpboop(this);
    }
}

class AmbassadorBlorpityblorpboopEffect extends OneShotEffect {

    AmbassadorBlorpityblorpboopEffect() {
        super(Outcome.BoostCreature);
        staticText = "have {this}'s base power become equal to the total power of all stickers on permanents you control "
                + "and its base toughness become equal to those stickers' total toughness";
    }

    private AmbassadorBlorpityblorpboopEffect(final AmbassadorBlorpityblorpboopEffect effect) {
        super(effect);
    }

    @Override
    public AmbassadorBlorpityblorpboopEffect copy() {
        return new AmbassadorBlorpityblorpboopEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        if (source.getSourcePermanentIfItStillExists(game) == null) {
            return false;
        }
        int power = 0;
        int toughness = 0;
        for (Stuck stuck : Stickers.all(StickerKind.SIZE, game)) {
            Permanent permanent = Stickers.permanent(stuck.getOn(), game);
            if (permanent != null && permanent.isControlledBy(source.getControllerId())) {
                power += stuck.getSticker().getPower();
                toughness += stuck.getSticker().getToughness();
            }
        }
        game.addEffect(new SetBasePowerToughnessSourceEffect(power, toughness, Duration.Custom), source);
        return true;
    }
}
