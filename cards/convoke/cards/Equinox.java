// LEG 13 COMMON Equinox
package convoke.cards;

import convoke.rules.WouldDestroy;
import java.util.UUID;
import mage.abilities.Ability;
import mage.abilities.common.SimpleActivatedAbility;
import mage.abilities.common.SimpleStaticAbility;
import mage.abilities.costs.common.TapSourceCost;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.AttachEffect;
import mage.abilities.effects.common.continuous.GainAbilityAttachedEffect;
import mage.abilities.keyword.EnchantAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.constants.AttachmentType;
import mage.constants.CardType;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.game.Game;
import mage.game.stack.Spell;
import mage.target.TargetPermanent;
import mage.target.TargetSpell;
import mage.target.common.TargetLandPermanent;

public final class Equinox extends CardImpl {

    public Equinox(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ENCHANTMENT}, "{W}");
        this.subtype.add(SubType.AURA);

        // Enchant land
        TargetPermanent auraTarget = new TargetLandPermanent();
        this.getSpellAbility().addTarget(auraTarget);
        this.getSpellAbility().addEffect(new AttachEffect(Outcome.AddAbility));
        this.addAbility(new EnchantAbility(auraTarget));

        // Enchanted land has "{T}: Counter target spell if it would destroy a land you control."
        Ability ability = new SimpleActivatedAbility(new EquinoxEffect(), new TapSourceCost());
        ability.addTarget(new TargetSpell());
        this.addAbility(new SimpleStaticAbility(new GainAbilityAttachedEffect(ability, AttachmentType.AURA)
                .setText("Enchanted land has \"{T}: Counter target spell if it would destroy a land you control.\"")));
    }

    private Equinox(final Equinox card) {
        super(card);
    }

    @Override
    public Equinox copy() {
        return new Equinox(this);
    }
}

class EquinoxEffect extends OneShotEffect {

    EquinoxEffect() {
        super(Outcome.Detriment);
        staticText = "counter target spell if it would destroy a land you control";
    }

    private EquinoxEffect(final EquinoxEffect effect) {
        super(effect);
    }

    @Override
    public EquinoxEffect copy() {
        return new EquinoxEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Spell spell = game.getStack().getSpell(getTargetPointer().getFirst(game, source));
        if (spell == null || !WouldDestroy.aLand(spell, source.getControllerId(), game)) {
            return false;
        }
        return game.getStack().counter(spell.getId(), source, game);
    }
}
