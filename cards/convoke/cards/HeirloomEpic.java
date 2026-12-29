// BLB 246 UNCOMMON Heirloom Epic
package convoke.cards;

import convoke.rules.CreaturesPayAbility;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.costs.mana.GenericManaCost;
import mage.abilities.effects.common.DrawCardSourceControllerEffect;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;

public final class HeirloomEpic extends CardImpl {

    public HeirloomEpic(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "{1}");
        this.subtype.add(SubType.BOOK);

        // {4}, {T}: Draw a card. For each mana in this ability's activation cost, you may tap an untapped creature you control rather than pay that mana. Activate only as a sorcery.
        Ability ability = new CreaturesPayAbility(new DrawCardSourceControllerEffect(1), new GenericManaCost(4));
        ability.addCost(new TapSourceCost());
        this.addAbility(ability);
    }

    private HeirloomEpic(final HeirloomEpic card) {
        super(card);
    }

    @Override
    public HeirloomEpic copy() {
        return new HeirloomEpic(this);
    }
}
