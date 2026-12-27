# A notation for games

Chess has PGN: a text file that a person can read and a program can play again. Magic has nothing
like it that people have agreed on. Arena, Cockatrice, 17Lands and this engine each have a record of
their own, for their own use. The nearest is MTG Replay Notation, in JSON, which so far only its
author's program writes. Poker's PHH shows that such a format can catch on, and is the model here for
keeping to what was decided and leaving out what follows from it.

The engine's diary has everything: the decks, the random numbers and every answer. But only this
engine, with these cards, can read it. The notation is the part for people and for other programs.

`convoke-engine notate <diary>` writes it. It is made from the log alone (`src/notate.rs`), so whoever
follows a game can do the same.

## What it looks like

A game between bots with random decks that cast whatever comes first, as it was played, with most turns
left out here:

```
[Game "Commander"]
[Date "2026-12-27"]
[Seat 1 "P4" "Anowon, the Ruin Sage"]
[Seat 2 "P1" "Black Widow, Daring Operative"]
[Seat 3 "P2" "Jet, Freedom Fighter"]
[Seat 4 "P3" "Felothar, Dawn of the Abzan"]

1.1   land Swamp
1.2   cast Fountain of Youth; land Swamp; cast Eyetwitch
      @1 cast Ashnod's Intervention (Eyetwitch)
1.3   land Plains
...
3.2   cast Vampire Opportunist; land Swamp
      attack Eyetwitch -> @1
      @1 block Bloodcurdler x Eyetwitch
      > Eyetwitch
...
4.2   cast Arterial Flow
      @3 > Arterial Flow: discards Shellshock + Banishment Decree
      @4 > Arterial Flow: discards Dusk Rose Reliquary + Wall of Reverence
      @1 > Arterial Flow: discards Transmogrifying Wand + Urza's Hot Tub
      land Swamp
      attack Vampire Opportunist -> @1
      = 35 43 37 38
...
12.3  cast Gnarled Effigy; land Mountain
      3 times { use Umbral Mantle (Jet, Freedom Fighter): Equip }
      attack Jet, Freedom Fighter -> @2
      = 17 45 37 38
...
14.3  cast Salt Road Patrol; use Umbral Mantle (Rebel Token): Equip
      attack Rebel Token -> @2 + Knight Token -> @1
      @1 use PuPu UFO: until end of turn, PuPu UFO's base power becomes equal to...
      @2 block Ravenous Skirge x Rebel Token
      = 13 43 37 36
```

## How it reads

A turn begins with its number, and goes on until the next. What is done in it stands on lines of its
own or behind `; `.

| | |
|---|---|
| `7.4` | round 7, the fourth player's turn: the way people count. An extra turn has the same number again. `0` is before the game |
| `[Seat 1 ...]` | who begins, and their commanders. The seats go on in the order of the turns |
| `[Won 1]` | the seat that won, once somebody has |
| `land`, `cast`, `use`, `attack`, `block`, `mulligan` | what was done, by whoever's turn it is |
| `@2 cast ...` | the same by the player in seat 2 |
| `(A + @2)` | what it aims at: a card, a player |
| `[X=3, mode 2, from graveyard]` | what is not the usual about a spell: X, its mode, where it was cast from, another cost |
| `use A (B): untap target artifact` | how the ability begins, to tell it from the card's others |
| `A x3 -> @2` | three of A attack player 2 |
| `A x B` | A blocks B |
| `> A x2 + B` | abilities that triggered: A's twice, then B's |
| `> A: finds B` | something else that does not follow by itself, and the card that made it happen: a card that is found, discarded or sacrificed, a coin, a choice |
| `100 times { ...; ... }` | the same steps a hundred times over |
| `= 33 40 16 -` | life totals at the end of the turn by seat, if they changed. `-` is out |
| `-- a remark` | a comment, to the end of the line |

A name that has something of the notation in it stands in quotes: `cast "Erase (Not the Urza's Legacy
One)"`.

Passing is not written. Neither is how a spell was paid for, nor what follows by itself: that a spell
resolves, that a creature dies in a fight.

## Being enough

Read by itself it is a summary: a program can show it, and not always play it again, because Magic has
too many small choices. For that `--diary` attaches the diary at the end, under `[Diary]`, where whoever
cannot use it skips it. The diary has everyone's decks, and the numbers that every shuffle of that game
follows from. The keys to the game's seats are left out.

`read` in `src/notate.rs` turns the text back into what was done. `notate` does so with everything it
writes, and fails if it is not the same. `--left` says which lines of the log it made nothing of.

## Not yet

- **Hidden cards.** It has what the whole table saw. Hands and the cards that were drawn are left out,
  even where a recording shows them.
- **The second of several with one name.** `Rat#2` would tell them apart where it matters, as when one
  of two is destroyed.
- **What an attack is aimed at** if it is a planeswalker or a battle. It names the player.
- **Attackers that are gone before blockers are chosen.** The log names them only then.
- **Playing it again**, or writing one by hand from a game that was played on a table. That needs marks
  for what a player missed, and for putting right what does not fit.
- Convoke does not show or offer it.

## Decided

On 26 December 2026:

- **Text**, not JSON. It can be pasted into a chat or a forum, and JSON can be made from it.
- **"land; cast; attack" is the right amount.** How a spell was paid for is left out.
- **It stays convoke's own at first**, and is offered to others once it has proven itself.
