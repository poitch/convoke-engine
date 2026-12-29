package convoke.rules;

import mage.MageObject;
import mage.abilities.StaticAbility;
import mage.abilities.effects.common.InfoEffect;
import mage.cards.repository.CardInfo;
import mage.cards.repository.CardRepository;
import mage.constants.CardType;
import mage.constants.SuperType;
import mage.constants.Zone;
import mage.game.permanent.Permanent;

/** It has all names of nonlegendary creature cards in addition to its name. Whatever compares names asks here. */
public class EveryNameAbility extends StaticAbility {

    public EveryNameAbility() {
        super(Zone.BATTLEFIELD, new InfoEffect("{this} has all names of nonlegendary creature cards in addition to its name"));
    }

    private EveryNameAbility(final EveryNameAbility ability) {
        super(ability);
    }

    @Override
    public EveryNameAbility copy() {
        return new EveryNameAbility(this);
    }

    private static boolean every(MageObject object) {
        return object instanceof Permanent && ((Permanent) object).getAbilities().containsClass(EveryNameAbility.class);
    }

    public static boolean has(MageObject object, String name) {
        if (name == null || !every(object)) {
            return false;
        }
        CardInfo card = CardRepository.instance.findCard(name);
        return card != null && card.getTypes().contains(CardType.CREATURE) && !card.getSupertypes().contains(SuperType.LEGENDARY);
    }

    /** Whether two objects share a name because of this. */
    public static boolean share(MageObject object, MageObject other) {
        return object != null && other != null
                && (every(object) && every(other) || has(object, other.getName()) || has(other, object.getName()));
    }
}
