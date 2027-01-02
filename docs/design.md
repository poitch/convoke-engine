# Design

## Run XMage's scripts, replace its engine

Measured on XMage 1.4.63V2:

- 32,832 card files. About 24,000 only combine shared parts; 8,700 carry code of
  their own.
- Writing the shared parts by hand reaches 12,648 cards after the 300 most used
  parts, then slows down, and never reaches the 8,700.
- 200 method names cover what 29,500 of the card files call themselves.
- Neither the cards nor the core use much of the Java library: collections,
  streams, optionals, strings.

So the engine is a small virtual machine that runs XMage's Java source for cards,
abilities, effects, filters and targets. The parts every game leans on are
replaced one method at a time by native Rust. XMage's 8,000 tests are Java too, so
the same machine runs them, and each replacement has to keep them passing.

## Cards in words of our own

XMage's cards are getting definitions that do not need Java to be read. `cards/xmage` has the first, and
[its README](../cards/xmage/README.md) shows one. A tool makes them from XMage's Java, so that what XMage adds
or mends can be taken over by running it again.

- One table, `cards/words.txt` and `cards/more-words.txt`, has every word with the Java it stands for. The tool
  goes from the Java to the word, and the engine from the word to the Java, so the two cannot disagree. When
  something is written in Rust, its word can stand for that, and the cards stay as they are.
- The same card should give the same text, however XMage writes it. So comments and the names of locals, fields
  and classes are gone, constructors are written out to the one that says the most, and what a card has besides
  its abilities has one order. A method that only this card has stays one, by XMage's name.
- A word stays once it is there. When XMage gives a constructor more to say, and the old one calls the new
  one, the old word goes on standing for the same.
- A card is converted only if there is a word for all of it, and if its definition, read back, is the same card.
  Otherwise it is played from XMage's Java, and the tool says why.
- `convert --check` builds a card both ways and compares what it consists of, down to the last field. It does
  not play them. XMage's tests do that, with the definitions that are built in.

## A game is data

- Everything in a game lives in one heap of plain values, split into pages.
- To go back, the heap has marks. What is written after a mark notes first what was
  there, so a mark costs nothing and going back only as much as was changed.
- When a player must decide, the machine stops where it is. The calls it is in are
  data of the game and not a thread's stack. The answer goes in and it runs on. So no
  thread waits for a player, and a game can be put away at any question.
- Some questions come up while native code is calling back into Java, such as from a
  stream. That code cannot be stopped halfway. When the answer comes, the heap goes back
  to the last question that was not like that, and the machine runs on from there with
  the answers it has.
- Randomness lives in the heap, so running a step again gives the same result.

## Native code answers to the Java

- `vm/fast.rs` does small methods natively, only for speed. Each gives what its
  Java gives; `CHECK=1` runs both and says where they differ, and XMage's tests
  are run that way before a change to them is kept.
- `vm/ours.rs` changes lines of XMage's Java as they are read. Each change names
  the exact text it replaces and how often it is there.
- `natives.txt` holds a mark for every method that native code stands in for,
  made from its Java without comments or spacing. When XMage changes one, the
  mark differs, and a person compares the two before the version is moved.

## Many games

- A table is a game and an inbox. A few threads take turns on the tables that have
  something to do, so a thousand games waiting for their players use no thread.
- While a game waits, its objects are moved together, and the turns it could be
  taken back to are written down as bytes. After ten seconds the whole game is, with
  every object keeping its number, and is read back when somebody does something.
  That takes a few milliseconds and a sleeping game about 1 MB.
- XMage copies the whole game before nearly everything a player does, to take it back
  if they cannot pay, and a long turn keeps hundreds of those. All but the last two are
  written down as bytes too, some 60 KB each.
- The most objects a game may hold is fixed, so a loop that never ends stops that
  game and not the server. The move is taken back, and the diary says so, as for one
  that takes too long: made again, it might just fit. A move that did fit may take four
  times as much when it is made again, as that depends on what was lying around. If it is
  the start that is given up, the game is over and has no diary any more.
- Views for everyone at a table are made together and share the cards that look
  the same to all. Anything made for a view is taken back afterwards, with ids of
  its own, so looking at a game cannot change it. By the bridge's protocol whoever
  comes to watch gets an id of the game's, which is a move in its diary.

## A game outlives its server

- The same start and the same moves make the same game. With `--diary` a table writes
  both down, some 100 bytes for each move, and that is all there is to save. A copy of
  the game's memory would come back sooner, but it is full of numbers that only mean
  something to the process that made it.
- A move is written before it is made and before its sender hears that it was taken, so
  it is there after a crash. An answer that takes several moves, such as one that names
  all attackers, is acknowledged with the first of them. If the disk cannot be written,
  the game goes on, and what is missing is written once it can be.
- To have the game again its moves are made with nobody watching. Views are most of
  the work of a move, so that takes about a third of the time. An error, or a word for
  one player, is told after that unless the diary says that it was told before. So they
  may hear it twice. By the bridge's protocol only those hear it who are connected by
  then. By the engine's own a word waits until its player is shown the game, which can be
  some moves later, and until then every line of the diary says that they are owed it.
  Whoever is away keeps the last 50 of these, however the game goes on.
- With each move goes a checksum of where the game stood: its random numbers, the ids
  it has given out, and what was asked of whom. One that does not match means another
  game, which is not passed off as the old one.
- If the thread goes down with a move, the game is made again without it, at once. If
  the whole server does, the next one tries once in good faith. Games that were coming
  back when that failed too are tried last and one at a time, noting each of their
  last moves first. One at which that ends twice is left out by the start after that.
- There are ends to this. A game is given up, and its diary moved to `lost`, when its
  thread goes down for the third time, when more than twenty moves would have to go, or
  when servers go down over its very first move, or six times at no move in particular.
- That is only for what is wrong with the game. A file that cannot be read, as when too many
  are open, is tried again for some three seconds. After that the thread goes down with
  whatever needed it, so that nothing is kept of half a card, and the next game to want
  that card reads it again. A move that needed it is left out like any other, but that does
  not count toward the three times.
- A game is given up as well if it cannot be made again without such a file, if its diary is
  the file, or if it came to one three times after the same move, since then it may not get
  past it. But its diary stays where it is for the next server, unless somebody ends
  the game before that. To that one it is as if this one had been down from then on, so the
  diary is no older. People can still give such a game up, or leave it by the bridge's
  protocol, which is written down as in any other.
- Of a diary that cannot be read as the server starts, only the name is known, which is that of
  the game. So there is no table to follow it at or to remove, and nobody can give it up or
  leave it. `Stop` ends it all the same, whichever protocol it was played by.
- A diary that cannot be removed when its game is done with is tried again every minute. Until
  then the next server would have that game again, so `status` counts it with those.
- A diary says when its game has ended. For an hour it still comes back so that whoever was
  away can see how, but after those that are on, unless servers went down with them. One
  that will not, or that the server went down with, is deleted: nothing is lost. Only
  moves from after the end are ever left out of it.
- Answers that came after a move that is left out go with it, since they were to
  questions that may never be asked now. What holds whatever is asked stays: that
  somebody watched, left or conceded, or said how much they want to be asked. That a move
  is left out is one more line in the diary, and nothing is taken out of the file.
- `crash` checks from outside that games come back, with a server that is killed and
  players that compare what they are shown before and after. What stays and goes with a
  move that is left out, and what happens when the disk is full, only unit tests check.

## Many machines

- An engine knows nothing of the others. What they would have to agree on is only where
  a table is, and that is in its id.
- The router is a relay that keeps next to nothing. Which engine is least busy it asks
  them every second, and which games a client has it hears in passing. Losing one costs a
  client another dial, and `--wait` begins anew for an engine that is away. It remembers for
  an hour where it sent a request to begin a game, as whoever never heard the answer asks
  again and must not get a second game. A request that was still waiting for one engine when
  another got the next goes there too. All that is lost with the router: whoever asks again
  after it was started anew may get another engine, and so a second game. An engine that takes
  no new tables may say so before the router has asked again, and then the next one is tried.
- A client has connections of its own, so an engine sees the same as without a router, and
  what it sends is passed on as it is. By the bridge's protocol there is one to each engine
  that is up, and by the engine's own to each that the client has asked something of.
- A machine that loses its power does not hang up. When the router loses its own connection to
  an engine, it hangs up on that engine for its clients too, on those that are older.
- By the bridge's protocol the router reads which game or table a message is about, and from
  a few replies and events who hears of it from then on: that somebody sat down or got up,
  that a game began, is over, goes on after all or is gone, or that somebody watches or does
  not any more.
- When an engine goes down, a client of the bridge's protocol stays connected. What it asks
  about a game there is refused until the engine is back, with the advice to try again in a
  moment. Only a snapshot waits some seconds for that. The router then asks what has become
  of each game the client had there, and of each table whose match had not started. It tells
  the players if one is lost or has ended, or if a match has started that they have not
  heard of. An engine says that in a word of its own (`fate`), and remembers it of the last
  thousand games of this protocol that are gone, also after a restart if it writes diaries.
- A client of the engine's own protocol is cut off if it follows a game there, since going
  on from what it has is what it can do anyway. One that follows none there stays, and what
  it asks of that engine is refused with `CODE_AWAY`.
- By the bridge's protocol an engine shows its open questions again to every connection
  that is new to a game, the first time that asks for it. A question is never lost with the
  connection it was sent on.
- `crash --routed` kills, freezes, empties and removes engines under their games, and
  the router too. With `--new` its players follow their games again when they are cut off, and
  without it they are only refused what they ask meanwhile.
