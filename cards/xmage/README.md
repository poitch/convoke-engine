# Our definitions of XMage's cards

Each file here says what one card does, in words of our own. A tool, `convert`, writes them from
XMage's Java, and they are not edited by hand, so that they can follow XMage. There are 37 so far, picked to show
all kinds of cards. The others are still played from XMage's Java.

## Reading one

This is all of Mulldrifter:

```
card([creature], {4}{U})
  subtype(elemental)
  power(2)
  toughness(2)
  ability(flying)
  ability(when_enters(draw(2)))
  ability(evoke(pay({2}{U})))
```

- A line that is further in belongs to the one above it.
- `part1`, `part2` and so on are what only this card has. Such a part starts with what it is built on, and
  `on apply` and the like are what the rules call.
- In those, names are `a`, `b`, `c` in the order they come up, whatever XMage calls them. `my1`, `my2` are what a
  part remembers, in the order XMage has them. A method that only the card has keeps XMage's name: `my_twice`.
- `shared1` is there once for all copies of the card, as in XMage's Java: a filter, for instance, or an id by which
  two of its lines know each other.
- `making` stands over lines that are carried out one after the other, as where one asks what came of another.
- `itself` is the thing that the line is about.
- `mended` at the end stands for what the engine changes in XMage's Java of the card, and the definition has that.
  Once the engine changes something else there, it plays XMage's Java until the definition is written again.

## The words

`cards/words.txt` has the words that people wrote, and its first lines explain the rows.
`cards/more-words.txt` has those that the tool made up, after XMage's names, for whatever had none. To give
something a better word, write it in `words.txt` and take the other one out, and convert the cards again.

## The tool

```sh
scripts/run convert MyrBattlesphere            # show the definition of a card, by its class
scripts/run convert MyrBattlesphere --check    # build it both ways and compare the two
scripts/convert MyrBattlesphere                # keep it here: the next build plays it
scripts/convert                                # write all that are here again
```

`scripts/convert` compares every card with XMage's before it writes anything. If one is another card, or one that
you name cannot be converted, all of them stay as they were.

After a move to another version of XMage, or another word, the ones here have to be written again. Until then
`scripts/run convert --check --quiet` names those that fell behind. A game that was going on may not come back
with another definition of one of its cards, as with any other change to a card. If `scripts/replays` no longer
passes, see `tests/games/README.md`.

What it writes changes only if the card does, or something that it is made of. Other names of locals, parameters,
fields and classes, comments, spacing, or another order of methods or of what a card has besides its abilities
give the same text. A method of the card's own by another name does not, nor do its fields in another order. A
word, once there, stays, and is used before any that comes later. Each row serves only for what its first word says,
so that no new `mod` takes the place of a `dot`. From XMage of November 17 to that of December 26,
2026, 574 cards had other Java and 568 definitions changed, 3 of them since something that the card is made of did.

It converts 32,804 of XMage's 32,891 cards, and says of each of the other 87 why not. Often that is an enum
with more than one value, or with one that is not called `instance`; others have several constructors, or share a
class with another card.

To play the definitions in some other directory, name it in `OWN_CARDS`. An empty directory plays all
cards from XMage's Java. If one of them cannot be read, the engine does not start, and says which. They have to
be made from the XMage that the engine plays: a card that speaks of something it does not have is not there.
