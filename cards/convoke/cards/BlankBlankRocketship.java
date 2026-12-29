// UNF 191 UNCOMMON _____ _____ Rocketship
package convoke.cards;

import convoke.rules.Computers;
import convoke.stickers.PutStickerEffect;
import convoke.stickers.Sticker;
import convoke.stickers.StickerKind;
import convoke.stickers.Stickers;
import convoke.stickers.UsesStickers;
import java.util.LinkedHashSet;
import java.util.Map;
import java.util.TreeMap;
import java.util.UUID;
import mage.MageInt;
import mage.abilities.Ability;
import mage.abilities.common.AttacksTriggeredAbility;
import mage.abilities.common.EntersBattlefieldTriggeredAbility;
import mage.abilities.effects.OneShotEffect;
import mage.abilities.effects.common.continuous.BoostSourceEffect;
import mage.abilities.keyword.CrewAbility;
import mage.abilities.keyword.FlyingAbility;
import mage.cards.CardImpl;
import mage.cards.CardSetInfo;
import mage.choices.Choice;
import mage.choices.ChoiceImpl;
import mage.constants.CardType;
import mage.constants.Duration;
import mage.constants.Outcome;
import mage.constants.SubType;
import mage.game.Game;
import mage.players.Player;

public final class BlankBlankRocketship extends CardImpl implements UsesStickers {

    public BlankBlankRocketship(UUID ownerId, CardSetInfo setInfo) {
        super(ownerId, setInfo, new CardType[]{CardType.ARTIFACT}, "{4}");
        this.subtype.add(SubType.VEHICLE);
        this.power = new MageInt(2);
        this.toughness = new MageInt(3);

        // Flying
        this.addAbility(FlyingAbility.getInstance());

        // When this Vehicle enters, you may put up to two name stickers on it.
        Ability ability = new EntersBattlefieldTriggeredAbility(
                new PutStickerEffect(StickerKind.NAME).setText("you may put up to two name stickers on it"));
        ability.addEffect(new PutStickerEffect(StickerKind.NAME).setText(""));
        this.addAbility(ability);

        // Whenever this Vehicle attacks, choose a letter. This Vehicle gets +1/+1 until end of turn for each name sticker on it that begins with the chosen letter.
        this.addAbility(new AttacksTriggeredAbility(new BlankBlankRocketshipEffect()));

        // Crew 2
        this.addAbility(new CrewAbility(2));
    }

    private BlankBlankRocketship(final BlankBlankRocketship card) {
        super(card);
    }

    @Override
    public BlankBlankRocketship copy() {
        return new BlankBlankRocketship(this);
    }
}

class BlankBlankRocketshipEffect extends OneShotEffect {

    BlankBlankRocketshipEffect() {
        super(Outcome.BoostCreature);
        staticText = "choose a letter. {this} gets +1/+1 until end of turn for each name sticker on it that begins with the chosen letter";
    }

    private BlankBlankRocketshipEffect(final BlankBlankRocketshipEffect effect) {
        super(effect);
    }

    @Override
    public BlankBlankRocketshipEffect copy() {
        return new BlankBlankRocketshipEffect(this);
    }

    @Override
    public boolean apply(Game game, Ability source) {
        Player player = game.getPlayer(source.getControllerId());
        if (player == null) {
            return false;
        }
        // Any other letter does nothing.
        Map<String, Integer> letters = new TreeMap<>();
        for (Sticker sticker : Stickers.onSource(source, StickerKind.NAME, game)) {
            letters.merge(sticker.getText().substring(0, 1).toUpperCase(), 1, Integer::sum);
        }
        if (letters.isEmpty()) {
            return true;
        }
        String letter = letters.keySet().iterator().next();
        if (letters.size() > 1 && !Computers.decides(player)) {
            Choice choice = new ChoiceImpl(true);
            choice.setMessage("Choose a letter");
            choice.setChoices(new LinkedHashSet<>(letters.keySet()));
            if (player.choose(outcome, choice, game)) {
                letter = choice.getChoice();
            }
        }
        int x = letters.get(letter);
        game.informPlayers(player.getLogName() + " chooses the letter " + letter);
        game.addEffect(new BoostSourceEffect(x, x, Duration.EndOfTurn), source);
        return true;
    }
}
