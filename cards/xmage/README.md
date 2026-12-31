# Our definitions of XMage's cards

Each file here says what one card does, in words of our own. A tool, `convert`, writes them from
XMage's Java, and they are not edited by hand, so that they can follow XMage. There are 36 so far, picked to show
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
  part remembers.
- `shared1` is one thing that all copies of the card use, or that several lines need to be the same.
- `itself` is the thing that the line is about.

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

After a move to another version of XMage, or another word, the ones here have to be written again. Until then
`scripts/run convert --check --quiet` names those that fell behind. A game that was going on may not come back
with another definition of one of its cards, as with any other change to a card. If `scripts/replays` no longer
passes, see `tests/games/README.md`.

What it writes changes only if the card does, or something that it is made of. Other names, comments, spacing,
or another order of what can be in any order give the same text, and a word, once there, stays. From XMage of
November 17 to that of December 26, 2026, 574 cards had other Java and 571 definitions changed, 3 of them since
something that the card is made of did.

It converts 32,805 of XMage's 32,891 cards, and says of each of the other 86 why not. Often that is an enum
with more than one value; others have several constructors, or share a class with another card.

To play the definitions in some other directory, name it in `OWN_CARDS`. An empty directory plays all
cards from XMage's Java.
