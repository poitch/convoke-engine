package convoke.stickers;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/**
 * One of the 48 sheets of Unfinity. Each has three name stickers, whose words are the sheet's own name,
 * three with art, two with an ability and two with a power and toughness.
 */
public final class StickerSheet {

    private final int number;
    private final String name;
    private final List<Sticker> stickers = new ArrayList<>();

    private StickerSheet(int number, String name) {
        this.number = number;
        this.name = name;
    }

    /** As in the set of the sheets, from 1. */
    public int getNumber() {
        return number;
    }

    public String getName() {
        return name;
    }

    public List<Sticker> getStickers() {
        return stickers;
    }

    public static List<StickerSheet> all() {
        return ALL;
    }

    /** The sheet with this name, or null. */
    public static StickerSheet named(String name) {
        for (StickerSheet sheet : ALL) {
            if (sheet.name.equalsIgnoreCase(name.trim())) {
                return sheet;
            }
        }
        return null;
    }

    private static StickerSheet sheet(int number, String one, String two, String three,
                                      int cost1, String ability1, int cost2, String ability2,
                                      int cost3, int power1, int toughness1, int cost4, int power2, int toughness2) {
        StickerSheet sheet = new StickerSheet(number, one + ' ' + two + ' ' + three);
        sheet.add(StickerKind.NAME, 1, 0, one, 0, 0);
        sheet.add(StickerKind.NAME, 2, 0, two, 0, 0);
        sheet.add(StickerKind.NAME, 3, 0, three, 0, 0);
        sheet.add(StickerKind.ART, 1, 0, "", 0, 0);
        sheet.add(StickerKind.ART, 2, 0, "", 0, 0);
        sheet.add(StickerKind.ART, 3, 0, "", 0, 0);
        sheet.add(StickerKind.ABILITY, 1, cost1, ability1, 0, 0);
        sheet.add(StickerKind.ABILITY, 2, cost2, ability2, 0, 0);
        sheet.add(StickerKind.SIZE, 1, cost3, power1 + "/" + toughness1, power1, toughness1);
        sheet.add(StickerKind.SIZE, 2, cost4, power2 + "/" + toughness2, power2, toughness2);
        return sheet;
    }

    private void add(StickerKind kind, int place, int cost, String text, int power, int toughness) {
        stickers.add(new Sticker(this, kind, place, cost, text, power, toughness));
    }

    private static final List<StickerSheet> ALL = Arrays.asList(
            sheet(1, "Eldrazi", "Guacamole", "Tightrope",
                    2, "Haste",
                    5, "You may cast this card from your graveyard by paying 2 life in addition to paying its other costs.",
                    2, 1, 4, 3, 5, 3),
            sheet(2, "Trendy", "Circus", "Pirate",
                    2, "Deathtouch",
                    5, "Whenever this creature deals combat damage to a player, create that many 1/1 green Squirrel creature tokens.",
                    2, 5, 1, 3, 3, 6),
            sheet(3, "Night", "Brushwagg", "Ringmaster",
                    2, "Menace",
                    3, "Persist",
                    2, 2, 3, 6, 10, 10),
            sheet(4, "Urza's", "Dark", "Cannonball",
                    2, "Exalted, exalted",
                    3, "Shadow",
                    2, 1, 5, 4, 7, 4),
            sheet(5, "Misunderstood", "Trapeze", "Elf",
                    2, "Whenever you cast a spell, this creature gets +X/+X until end of turn, where X is the amount of generic mana in that spell's mana cost.",
                    3, "Hexproof",
                    2, 4, 2, 4, 6, 6),
            sheet(6, "Zombie", "Cheese", "Magician",
                    2, "First strike",
                    4, "Whenever this creature deals combat damage to a player, draw that many cards.",
                    2, 3, 3, 3, 6, 2),
            sheet(7, "Carnival", "Elephant", "Meteor",
                    2, "Sacrifice this permanent: Draw two cards.",
                    3, "Whenever this creature attacks, proliferate.",
                    2, 4, 1, 5, 8, 7),
            sheet(8, "Happy", "Dead", "Squirrel",
                    2, "{T}: Add {C}{C}. Spend this mana only to cast noncreature spells.",
                    3, "Infect",
                    2, 3, 2, 4, 4, 7),
            sheet(9, "Slimy", "Burrito", "Illusion",
                    2, "Bushido 2",
                    3, "Double strike",
                    2, 2, 4, 4, 5, 6),
            sheet(10, "Spooky", "Clown", "Mox",
                    2, "Vigilance",
                    4, "{1}, {T}: Tap target creature.",
                    2, 1, 5, 3, 5, 4),
            sheet(11, "Mystic", "Doom", "Sandwich",
                    2, "Lifelink",
                    3, "This creature must be blocked if able. Whenever this creature becomes blocked, it gets +1/+1 until end of turn for each creature blocking it.",
                    2, 1, 4, 5, 6, 8),
            sheet(12, "Narrow-Minded", "Baloney", "Fireworks",
                    2, "Whenever this creature attacks, you gain 2 life.",
                    3, "Vigilance, reach",
                    2, 2, 4, 5, 7, 7),
            sheet(13, "Unsanctioned", "Ancient", "Juggler",
                    2, "Whenever this creature attacks, bolster 1.",
                    4, "Indestructible",
                    2, 3, 2, 3, 5, 4),
            sheet(14, "Deep-Fried", "Plague", "Myr",
                    2, "Whenever this creature attacks, scry 1.",
                    3, "Whenever this permanent leaves the battlefield, you may destroy target artifact or enchantment.",
                    3, 4, 5, 4, 8, 4),
            sheet(15, "Contortionist", "Otter", "Storm",
                    2, "{T}: Target creature gains haste until end of turn.",
                    4, "Deathtouch, lifelink",
                    2, 5, 1, 3, 3, 5),
            sheet(16, "Sticky", "Kavu", "Daredevil",
                    2, "Whenever this permanent dies, you may return target creature to its owner's hand.",
                    4, "Whenever this creature attacks, creatures you control get +1/+1 until end of turn.",
                    2, 3, 3, 3, 2, 6),
            sheet(17, "Goblin", "Coward", "Parade",
                    2, "Mentor",
                    3, "When this permanent leaves the battlefield, you may destroy target creature with power 4 or greater.",
                    2, 2, 3, 4, 8, 4),
            sheet(18, "Phyrexian", "Midway", "Bamboozle",
                    2, "Whenever this creature attacks, you get {TK}.",
                    3, "Undying",
                    2, 4, 2, 5, 6, 9),
            sheet(19, "Eternal", "Acrobat", "Toast",
                    2, "Whenever this creature deals combat damage to a player, exile target creature you control, then return it to the battlefield under its owner's control.",
                    3, "{T}: Untap another target permanent.",
                    3, 4, 4, 5, 7, 8),
            sheet(20, "Jetpack", "Death", "Seltzer",
                    2, "Trample",
                    3, "{3}: Monstrosity 3.",
                    3, 2, 7, 4, 6, 5),
            sheet(21, "Demonic", "Tourist", "Laser",
                    2, "Outlast {1}",
                    3, "When this permanent dies, you get seven {TK}.",
                    2, 1, 4, 5, 9, 6),
            sheet(22, "Cursed", "Firebreathing", "Yogurt",
                    2, "Prowess, prowess",
                    5, "{2}, {T}: This permanent deals 2 damage to any target.",
                    2, 4, 2, 4, 4, 8),
            sheet(23, "Ancestral", "Hot Dog", "Minotaur",
                    2, "Afflict 2",
                    3, "Flying",
                    2, 1, 4, 5, 8, 6),
            sheet(24, "Familiar", "Beeble", "Mascot",
                    2, "Whenever this creature attacks, untap target permanent.",
                    4, "Whenever a creature enters under your control, creatures you control get +1/+1 until end of turn.",
                    2, 2, 3, 3, 5, 3),
            sheet(25, "Giant", "Mana", "Cake",
                    2, "When this permanent leaves the battlefield, create two Food tokens.",
                    4, "When this permanent dies, destroy target nonland permanent.",
                    2, 3, 3, 3, 6, 2),
            sheet(26, "Snazzy", "Aether", "Homunculus",
                    2, "{1}: Target creature gains all creature types until end of turn.",
                    3, "Magecraft — Whenever you cast or copy an instant or sorcery spell, draw a card.",
                    2, 2, 4, 5, 8, 7),
            sheet(27, "Squid", "Fire", "Knight",
                    2, "{T}: The next time target player would roll one or more dice this turn, instead they roll that many dice plus one, then you choose one of those rolls to ignore.",
                    3, "Protection from odd mana values",
                    2, 4, 1, 4, 6, 6),
            sheet(28, "Cool", "Fluffy", "Loxodon",
                    2, "When this permanent leaves the battlefield, draw a card.",
                    5, "Whenever a creature enters under your control, this permanent becomes a 13/13 Eldrazi creature in addition to its other types until end of turn.",
                    2, 4, 2, 4, 5, 6),
            sheet(29, "Space", "Fungus", "Snickerdoodle",
                    2, "Skulk",
                    3, "Battle cry",
                    2, 3, 2, 5, 6, 8),
            sheet(30, "Playable", "Delusionary", "Hydra",
                    2, "{T}: Draw a card, then discard a card.",
                    4, "Whenever this creature attacks, you gain 3 life and draw a card.",
                    2, 1, 5, 3, 4, 4),
            sheet(31, "Wrinkly", "Monkey", "Shenanigans",
                    2, "{1}: Target creature can't block this creature this turn.",
                    4, "Morbid — At the beginning of each end step, if a creature died this turn and this permanent is a creature, put a -1/-1 counter on this permanent and draw a card.",
                    2, 2, 4, 3, 7, 2),
            sheet(32, "Geek", "Lotus", "Warrior",
                    2, "{2}: This creature gets +2/+0 until end of turn.",
                    4, "Whenever a creature enters under your control, this permanent deals 2 damage to target player.",
                    2, 4, 1, 3, 3, 6),
            sheet(33, "Primal", "Elder", "Kitty",
                    2, "{1}: This creature gets +1/-1 until end of turn.",
                    3, "When this creature dies, you may put X +1/+1 counters on target creature, where X is this creature's power.",
                    2, 5, 1, 4, 4, 7),
            sheet(34, "Sassy", "Gremlin", "Blood",
                    2, "Whenever this creature attacks, create a Treasure token.",
                    5, "{3}: Target creature gains flying until end of turn.",
                    2, 3, 2, 6, 10, 10),
            sheet(35, "Yawgmoth", "Merfolk", "Soul",
                    2, "When this permanent leaves the battlefield, target player discards a card.",
                    5, "When this permanent leaves the battlefield, create five 1/1 white Clown Robot artifact creature tokens.",
                    2, 3, 3, 4, 6, 5),
            sheet(36, "Unassuming", "Gelatinous", "Serpent",
                    2, "When this permanent dies, return target noncreature, nonland card from your graveyard to your hand.",
                    4, "Whenever this creature deals combat damage to a player, that player mills twice that many cards.",
                    2, 2, 3, 3, 7, 2),
            sheet(37, "Squishy", "Sphinx", "Ninja",
                    2, "Ward {2}",
                    4, "Provoke",
                    3, 5, 3, 5, 7, 7),
            sheet(38, "Unique", "Charmed", "Pants",
                    2, "{T}: Add one mana of any color.",
                    3, "Whenever this creature attacks, if it's not a Brushwagg, it gets +X/+0 until end of turn, where X is the number of supertypes, card types, and subtypes it has.",
                    2, 5, 1, 4, 4, 8),
            sheet(39, "Unhinged", "Beast", "Hunt",
                    2, "{T}: You gain 1 life.",
                    4, "Whenever this creature attacks, tap each creature an opponent controls with the same power and/or same toughness as this creature.",
                    2, 4, 1, 3, 2, 6),
            sheet(40, "Wild", "Ogre", "Bupkis",
                    2, "Whenever this creature attacks, put a +1/+1 counter on it.",
                    3, "Metalcraft — This permanent has protection from noncreature permanents as long as you control three or more artifacts.",
                    2, 5, 1, 4, 7, 4),
            sheet(41, "Notorious", "Sliver", "War",
                    2, "{5}: Creatures you control get +1/+1 until end of turn.",
                    3, "Protection from creatures with two or more creature types",
                    2, 3, 3, 5, 9, 6),
            sheet(42, "Weird", "Angel", "Flame",
                    2, "Heroic — Whenever you cast a spell that targets this permanent, put two +1/+1 counters on it.",
                    3, "Protection from even mana values",
                    2, 2, 3, 5, 7, 8),
            sheet(43, "Vampire", "Champion", "Fury",
                    2, "Hellbent — This creature gets +3/+3 as long as you have no cards in hand.",
                    4, "{2}, Sacrifice this creature: It deals X damage divided as you choose among any number of target creatures, where X is its power.",
                    2, 1, 5, 3, 6, 3),
            sheet(44, "Trained", "Blessed", "Mind",
                    2, "{T}: Exile target card from a graveyard.",
                    3, "Threshold — As long as seven or more cards are in your graveyard, this creature gets +4/+0 and has trample.",
                    2, 4, 2, 5, 6, 9),
            sheet(45, "Unglued", "Pea-Brained", "Dinosaur",
                    2, "{T}: Add {2}. Spend this mana only to cast creature spells.",
                    4, "At the beginning of combat on your turn, target noncreature artifact you control becomes a 4/4 artifact creature with flying until end of turn.",
                    2, 2, 4, 5, 8, 6),
            sheet(46, "Elemental", "Time", "Flamingo",
                    2, "Exile this permanent: You may cast target nonland card from your graveyard this turn.",
                    4, "Whenever a creature you control dies, each opponent loses 1 life and you gain 1 life.",
                    2, 1, 5, 3, 5, 4),
            sheet(47, "Unstable", "Robot", "Dragon",
                    2, "{1}: Switch this creature's power and toughness until end of turn.",
                    4, "Whenever this creature attacks, it gets +5/+5 until end of turn.",
                    2, 3, 2, 3, 2, 7),
            sheet(48, "Werewolf", "Lightning", "Mage",
                    2, "Landfall — Whenever a land enters under your control, put a +1/+1 counter on this permanent.",
                    4, "Whenever a creature blocks this creature, that creature gets -4/-4 until end of turn.",
                    2, 4, 1, 3, 3, 5)
    );
}
