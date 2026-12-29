// 2X2 332 COMMON Cryptic Spires
package convoke.cards;

import convoke.rules.CircledColorsAbility;
import convoke.rules.CircledColorsManaAbility;
import java.util.UUID;
import mage.abilities.common.EntersBattlefieldTappedAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.CardType;

public final class CrypticSpires extends CardImpl {

    public CrypticSpires(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.LAND}, "");

        // As you create your deck, circle two of the colors below.
        this.addAbility(new CircledColorsAbility());

        // This land enters tapped.
        this.addAbility(new EntersBattlefieldTappedAbility());

        // {T}: Add one mana of either of the circled colors.
        this.addAbility(new CircledColorsManaAbility());
    }

    private CrypticSpires(final CrypticSpires card) {
        super(card);
    }

    @Override
    public CrypticSpires copy() {
        return new CrypticSpires(this);
    }
}
