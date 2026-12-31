# Cards of our own

`xmage` has our definitions of cards that XMage has too, and [a file about them](xmage/README.md).
`words.txt` and `more-words.txt` are the words they are written in.

The rest are cards that XMage does not have, written the way XMage writes its own, in Java 8 and
against the same classes. So they could be offered to XMage, and are read by the same machine.
They are built into the engine. Each says at the top what it was printed as:

```java
// UNF 107 COMMON _____ Goblin
```

Once XMage has a card, its own is used, and `cards` says so. Then ours can go.

**Stickers** (rule 123) are in `convoke/stickers`: all 48 sheets with their 96 abilities.
Names, sizes and abilities change what a card is, stay on it while everyone can see it, and
are lost in a hand or a library. A deck lists the names of ten sheets or more under `Stickers`, and three
of them are drawn at the start. A deck without any draws from all 48 if somebody in the game has
a card for them. What it does not do yet:

- Outside the battlefield, other cards see the abilities that are stuck on a card, but not the
  new name or size.
- A name sticker always fills a blank ("_____") when there is one.
- A spell with its sticker kicker paid does not count as kicked for every card that asks.

**Attractions** (rule 718) are in `convoke/attractions`: how they are opened and visited, the
junkyard, and all 22 of them that Commander allows, with the 24 other cards that ask for them. Attractions in a
deck are taken out of it and make a deck of their own, which has ten or more, all different. Which
numbers are lit depends on the printing, so `1 Trash Bin (UNF) 232b` is not the same as `232a`.

**The others** share what is in `convoke/dice` (changing what a die came to, counting dice)
and `convoke/rules` (space sculptor, offspring that a spell is given, colors circled on a card).
Cards from the Conspiracy sets that ask what was noted or removed while drafting find nothing, since
nobody drafts here. The rest of what they do works. One of the old ones takes a shortcut: Equinox judges whether a
spell would destroy a land by what the spell says and what it targets.

XMage has some code for 21 more, and has them switched off because its engine cannot do what they say. They
are here with what they need (Cybermen, chaos without a die, "choose X", lands that somebody else taps).
Two of them take a shortcut:

- The planar deck has no order, so Susan Foreman's top two planes are any two that were not seen yet.
- The Celestial Toymaker counts what has a player choose a pile. About half of the cards that make piles ask for
  it in ways of their own, and so do all that have somebody guess: it knows those by the words they say as they
  resolve. Sixy Beast, whose guess comes as it enters, is counted by itself.

One of XMage's own cards differs here too. Elvish House Party goes by the hour (UTC) in which its game was
dealt, not by the clock, since a game has to come out the same when it is played again from its diary.

**Changing words in a text** (Magical Hack, Mind Bend, Artificial Evolution) is in `src/vm/words.rs` and
`convoke/rules/Words.java`. A changed card gets copies of its abilities in which the color, land type
or creature type is another one, wherever its code holds one, and its text is changed to match. What
stays as it was:

- A color that a card's own code asks for by name, without keeping it in a filter or a field.
- What a card's own continuous effect looks for in a filter that all copies of the card share.
- What embalm and eternalize say of the token they make: only the text changes.

`tests/java` has tests of these, written like XMage's. `test convoke.test` runs them.
