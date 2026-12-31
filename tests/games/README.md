# Games to play again

Each is the diary of a game between bots: its start and its moves. `scripts/replays` plays them
again, and they have to come out as they did and look the same by both protocols.

| | |
|---|---|
| `blocks-alone` | With nobody left to block but a creature that "can't block alone", XMage asks for blockers again until the blocks are legal, so it asked for ever. See `src/vm/java/Fixes.java` |
| `failed-look` | While the game looks for what can be played, War Room (Star Wars) throws. The arguments of the call it was in stayed on the stack of the game underneath, which went on with them |
| `computers` | Two computer players, who think for as long as there is room. How much there was once went by the garbage lying around, so that a game played again could go another way |
| `random` | Four random decks, for the cards in them. `scripts/replays` also plays it with too little room for one of its moves, which has to count as an error |
| `stickers` | Four times every card with stickers but the two that are in `attractions`, for the sheets that are dealt and for how stickers look by the engine's own protocol |
| `many-blocks` | A bot that goes on trying blocks which are not legal, and says 81 times in one step what blocks what. XMage keeps the whole game as it was before each, and those were not written down as bytes any more after it had given them a list of their own (`bookmarkStates`), so that the game ran out of memory. `scripts/replays` looks at how much this one holds, and plays it again with hardly any room too |
| `attractions` | Four times every Attraction with the cards that ask for them, for what is opened, rolled and visited, and for the junkyards by the engine's own protocol |

A game can only be played again with the very cards it was played with. After a move to another
version of XMage `scripts/record` plays new ones from `decks`, by the seeds that are in it. After a change to our
own cards name the games that have them, as in `scripts/record attractions stickers`. It cannot do so
for `many-blocks`, which came up by chance among random games. That one stays for as long as it plays as
it did. If one of its cards changes, among them our Ride Guide, look for another such game, or let it go
and take its name out of `scripts/replays`.

`blocks-alone` is of use only while it fails without what mends it. To see that, build once without
the patch in `src/vm/ours.rs` that calls `convoke.Fixes.block`: the game then never ends. `failed-look` comes
out right even if neither `Vm::finish` nor `Vm::aside` cuts the stack back, since by now more places do.
