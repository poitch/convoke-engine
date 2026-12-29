// UNF 323 COMMON Bamboozling Beeble
// UNF 37 COMMON Bamboozling Beeble
package convoke.cards;

import convoke.stickers.Dice;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.costs.mana.GenericManaCost;
import mage.abilities.keyword.ProtectionAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;
import mage.constants.SubType;
import mage.filter.FilterCard;
import mage.target.TargetPlayer;

public final class BamboozlingBeeble extends CardImpl {

    private static final FilterCard filter = new FilterCard("Robots");

    static {
        filter.add(SubType.ROBOT.getPredicate());
    }

    public BamboozlingBeeble(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.CREATURE}, "{U}");
        this.subtype.add(SubType.BEEBLE);
        this.power = new MageInt(1);
        this.toughness = new MageInt(1);

        // Protection from Robots
        this.addAbility(new ProtectionAbility(filter));

        // {1}, {T}: The next time target player would roll one or more dice this turn, instead they roll that many dice plus one and you choose one of those rolls to ignore.
        Ability ability = new SimpleActivatedAbility(new Dice.OneMoreEffect(), new GenericManaCost(1));
        ability.addCost(new TapSourceCost());
        ability.addTarget(new TargetPlayer());
        this.addAbility(ability);
    }

    private BamboozlingBeeble(final BamboozlingBeeble card) {
        super(card);
    }

    @Override
    public BamboozlingBeeble copy() {
        return new BamboozlingBeeble(this);
    }
}
