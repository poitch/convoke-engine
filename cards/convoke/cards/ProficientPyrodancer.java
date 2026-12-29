// UNF 120 UNCOMMON Proficient Pyrodancer
package convoke.cards;

import convoke.stickers.PutStickerEffect;
import convoke.stickers.StickerFilters;
import convoke.stickers.StickerKind;
import convoke.stickers.UsesStickers;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.mana.ManaCostsImpl;
import mage.abilities.effects.common.continuous.BoostTargetEffect;
import mage.abilities.effects.common.continuous.GainAbilityTargetEffect;
import mage.abilities.keyword.MenaceAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.SubType;
import mage.target.TargetPermanent;

public final class ProficientPyrodancer extends CardImpl implements UsesStickers {

    public ProficientPyrodancer(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{2}{R}");
        this.subtype.add(SubType.HUMAN);
        this.subtype.add(SubType.PERFORMER);
        this.power = new MageInt(2);
        this.toughness = new MageInt(3);

        // When this creature enters, you may put an art sticker on a nonland permanent you own.
        this.addAbility(new EntersBattlefieldTriggeredAbility(new PutStickerEffect(StickerKind.ART, StickerFilters.NONLAND)));

        // {2}{R}: Another target creature with an art sticker on it gets +2/+0 and gains menace until end of turn.
        Ability ability = new SimpleActivatedAbility(new BoostTargetEffect(2, 0, Duration.EndOfTurn)
                .setText("another target creature with an art sticker on it gets +2/+0"), new ManaCostsImpl<>("{2}{R}"));
        ability.addEffect(new GainAbilityTargetEffect(new MenaceAbility(false), Duration.EndOfTurn)
                .setText("and gains menace until end of turn"));
        ability.addTarget(new TargetPermanent(StickerFilters.anotherCreature(StickerKind.ART)));
        this.addAbility(ability);
    }

    private ProficientPyrodancer(final ProficientPyrodancer card) {
        super(card);
    }

    @Override
    public ProficientPyrodancer copy() {
        return new ProficientPyrodancer(this);
    }
}
