# Protocol 2

The engine's own protocol. `proto/convoke.proto` is the reference, and says how each message is to be
read. This file has the reasons, and what is still to come.

Convoke is the website this engine was made for. It used to run
XMage behind a bridge that spoke lines of JSON, and the engine still speaks that protocol on the same
port. The old one passes on what XMage's desktop client was sent, which made it easy to put this
engine in XMage's place. It is also most of the traffic, and it leaves out things that every client
then has to work out for itself.

## What was wrong with the old one

Measured on 2026-12-26 with bots playing four Commander decks, 25 seconds at a time:

| | |
|---|---|
| A player's view of the game | 82 KB, sent whole every time |
| What in it was new to that player, as a patch | 0.5 KB on average, under 2.7 KB for 95 of 100 |
| Sent for each answer, to four players | about 430 KB |
| Of the engine's 11.9 ms for an answer, spent on views | 7.0 ms |

And from writing players for it, which had to make up for what was missing:

| Missing | What a client did about it |
|---|---|
| Whose a spell or ability on the stack is | guesses from the words of the log |
| Which mana sources can pay for this | reads the rules text for "add" and compares colours |
| What is being paid, in the second and third question about one payment | remembers it from the first |
| Which costs a player can afford | nothing: a bot tried to cast one creature some 500 times in a turn, with a cost it could not pay |
| That something was taken back | nothing: the log kept 500 lines of sacrifices that never came to be |
| That twelve Treasures are the same choice | groups them by how they look |
| Repeating a loop | records its own answers and gives them again, one by one |
| Everyone's hands, for a recording | plays all four seats and puts their views together |

## The shape of it

Protocol Buffers over TCP, on the same port. A connection begins with the four bytes `CVK2`, and
then each message has its length in front, in four bytes, the highest first. That is not the varint
which protobuf libraries put before a message in a stream. Anything else is the old protocol. The
router reads which game a message is for and passes on the rest unread.

One file, `proto/convoke.proto`, says what there is, and the types on both ends are made from it.
So a kind of question or a field that does not exist does not compile, and nobody compares strings.

In Rust that is done with [buffa](https://crates.io/crates/buffa), Anthropic's package. It is all
Rust, where Google's own wraps their C library and would have everyone who builds the engine need a
C compiler. `src/proto.rs` is kept in the repository, so building needs no generator either;
`scripts/proto` writes it again after a change to the schema, and needs `protoc`. The version is
held at 0.9.2, because generated code belongs to the release that made it and 0.10 was days old.
Move to 0.10 once it has settled, and before the port is open to strangers. In TypeScript it will be
Protobuf-ES.

Sizes of three ordinary messages, as JSON and as protobuf:

| | JSON | Protobuf |
|---|---|---|
| A change: one card tapped, one gone | 171 bytes | 26 |
| A question with three options | 347 | 109 |
| An answer | 91 | 11 |

Part of that is that names became numbers. What is lost is reading it off the wire, so
`convoke-engine listen` follows a game and prints what is said in it, or with `--raw` every message.

What came of it, measured on 2026-12-26 on a Mac mini with the same four decks:

| | Old | New |
|---|---|---|
| Sent for each answer, to four players | 303 KB | 0.6 KB |
| The engine's time for an answer | 12.6 ms | 8.8 ms |

### Who may do what

| Whoever has | may |
|---|---|
| the engine's key (`ENGINE_KEY`), or connects to one that has none | start and stop games, and take any seat: a *host* |
| a seat's key, from `Started` | see what that player sees and answer for them |
| the watch key | watch |

A host is a server like convoke that looks after its players itself. With `ENGINE_PLAYERS=1` an
engine also lets in connections without its key, which can only follow games they have a key for.
That is for a client that people run themselves: whoever starts the game hands each player their
key. Such a connection may send less, and follow 32 games at most.

Accounts, finding people to play with, chat and encryption are not in the engine. They belong to
something in front of it.

### Starting a game

One request, `Start`, in place of ten (four logins, a table, four joins, a start). If a deck cannot
be played, the reply names everything that is wrong with it. `Check` does the same without a game.

If the connection is lost before the reply, nobody knows the game's keys. So a host gives the request a
`token` of its own, and sends the same again: it gets the game that began, or else one begins now. The
same goes for `CODE_AWAY`, which a router says also when the request may have got there. This is meant
for the next few minutes. An engine lets go of a game that is stopped, and of any other some time after
it was last played, and may be without it after a restart. Then the same request begins another game.

A game is over when somebody has won it, and also when the last person has left and only computers would go
on playing. Then `over` names no winner. The same goes for one that the engine has to give up because of a
fault of its own. It can still be followed until its table is removed, for what was said last and `over`.

### Following a game

`Follow` names a game and a seat, or a key. A player sees what a player may see. Whoever watches sees
every hand in a game that was started as `open`, and in any other only what lies on the table.
Someone who plays at a table must not have its watch key too if it is open. The engine cannot
know that, so whoever hands out the keys has to see to it.

First comes the whole state, and after that only what is different, numbered.

- In a change, a field that is there replaces and one that is not stays as it was. Lists such as
  counters sit in a message of their own, because an empty list and no list look the same in protobuf.
- After a lost connection, `Follow` with the last `stream` and `n` gets what came since, or the
  whole state again if the engine cannot go on from there. It also cannot if nobody followed that
  seat while the game went on.
- Whoever comes while the computers are thinking is shown the table as it was last seen, at once, and
  what they did after that.
- If the engine cannot read the game, which is a fault of its own, what was said still comes, and how the
  game ended. Whoever has not been shown the game yet gets a whole state with nothing but the players'
  names. What is on the table follows as a change once it can be read, which is tried with the next answer
  and whenever somebody follows.
- The messages, written to a file, are a recording. A replay reads them the way a table does.

### The state

- **`objects`**: everything that is somewhere, by id, in one list: zone, owner, controller,
  tapped, counters, damage, attached to, targets. Things on the stack are in it like
  everything else, so they have a controller too.
- **`cards`**: how each card reads, sent once. An object names its card. This was about 40% of a view.
  It has the printing, and no picture: a client gets those where it likes.
- **`players`**: life, mana, how many cards they hold, how many spells they have cast this turn, and
  the sticker sheets they drew, and how many Attractions they have left to open. A junkyard is not a
  zone: its cards are in the command zone, as the rules have it.
- **`turn`**: whose, which step, who has priority, the storm count, and the number people use
  ("3.2": third round, second player) next to XMage's.
- **Ids** are small numbers and belong to one `stream`. A card that an update has shown to be hidden
  comes back with a new one. So does every card that was shuffled, in a library or a face-down pile, also
  between two updates, so an id never gives away which card is which. For the same reason a line of the
  log has no id for something of which you see only the back. Nor do the old lines that come with a whole
  state, except for players and for what your seat was shown at the time and has seen ever since.
  And a spell or an ability does not name what it aimed at any more once that has been in another zone,
  nor an ability what it is from, if that does not lie open there or has moved on.

### Questions

One shape, `Ask`, in place of ten. Every choice can be carried out, and says what it does: which
card or player it is about, whether it casts, plays or activates, and what it costs with everything
that changes that. An `Answer` picks any of them by number.

- **`kind`** is one of `PRIORITY`, `ATTACK`, `BLOCK`, `CHOOSE` (cards, targets, modes, a pile, a
  yes or no), `PAY`, `NUMBER`, `SPLIT`, `ORDER` and `WORD` (a card's name). A word that cannot be
  chosen comes back with some that can, so a client can complete what is typed without a list.
- **Several picks** are one answer: all attackers with whom each attacks, or all three targets. XMage
  asks about them one by one, and the engine answers for the player until it is done or something
  comes up that they were not asked.
- **`PAY`** says what is left to pay, for what, and lists only sources that help, or all that can be used
  if none does. One choice for each ability and colour, and no second and third question. What was picked
  and is not needed any more is not used.
- An answer to a question that has gone by is refused by its number. After a crash the same question comes
  again with other ids, so an answer also says in which `stream` it was read.
- **Taking back** what was done last, such as making mana, is a choice like the others, for as long as
  XMage can undo it.

### Not being asked

- **`Settings`** say in which steps a player gets priority with nothing on the stack, on their own turns
  and on others'. They are in the diary, because the game goes another way for them.
- **A question with only one answer** is answered by the engine, unless the player's settings say otherwise:
  priority when all they could do is make mana, one kind of land to pay with, a choice among things that
  are alike. In their own main phase, with nothing on the stack, they are always asked.
- **`until`** in an answer says to pass from then on: until the stack has resolved, until the end step, or
  until their turn. They are still asked when somebody else does something, or on the way to their turn
  only when it is about them. `Update.passing` says that it is so, and `Attend` ends it.
- **`always`** lets an ability resolve whenever it comes up, this turn or this game.

After a crash a player is asked again although they had said to pass. Everything that was answered for them
is in the diary as an answer of theirs. A chain of such answers gives way to other requests as it goes.

### Loops

A player goes round a loop once by hand. When its beginning comes up again, the choice they began with
carries `round`: how many answers it took. To pick it with `times` in the answer goes round that often, up
to 1000, with this time. The engine gives the same answers again, in any order, since a trigger comes before
or after a pass as the stack falls. It stops when a question or a choice differs from the first time round,
when somebody does something about it, or after 60 seconds, and says in which round. What is left then
can be asked for again.

An opponent is asked as always the first time. Their question carries `repeats`, how many rounds are left, and
to pass with `times` lets that many go by. A loop can hand them the answer to it, so one who got something out
of a round, such as a card, a permanent or mana, is asked again, whatever it was: stopping only for a card that
matters would tell the table what they drew. If they say `times` again they are asked no more.

A round is told in full once, and those between as "does that 13 more times". In the diary each answer stands
as if it was given by hand. It also has the round it was given in, only so that the log is as short when the
game is made again.

### The log

Each line is a list of words, some of which name an object or a player that the reader can see. Notices
that are for one player only go to them alone.

Still to come: a line that says which lines before it no longer hold, when a cast is taken back.

### Behind a router

A client speaks to a router as to an engine. The router reads as much of a request as it takes to
find the game, and no more of an update than which game it is of. If an engine cannot be reached,
requests for its games are refused with `CODE_AWAY`, and the client is cut off if it was following
one; it dials again and goes on from what it had. An engine that stays away for longer than the
router's `--wait` is given up, and then the answer is `CODE_NO_GAME`. While no engine at all can be
reached, `Hello` itself is refused with `CODE_AWAY`.

## Still to come

### What cannot be paid for

A choice should say what is lacking for its cost as things stand. XMage only finds out by trying. For
mana it can be worked out beforehand; for stranger costs the engine would say nothing rather than guess.

## What stays

One process, a diary for each game, a crash costing nothing, names in front of ids, the
router, `status`, `drain`. The rules code does not change, and neither do XMage's tests.

## What leaves

Chat. It has nothing to do with the rules, and convoke can pass it between players itself.

## A client people download

One is planned: a desktop program that plays against the computer on the engine inside it, or
connects to one elsewhere. The protocol has what that needs. Seats have keys, so a player can
connect directly. Nothing in it assumes convoke. And the engine sends which printing a card is,
from which the program finds its picture, at Scryfall or wherever its owner says.

What is missing is around the engine: a place to meet, accounts, encryption, and a way to ship the
card sources in a small package.

## How it is checked

- `replay --doubt` plays a recorded game again and compares the two protocols: at every second question what
  whoever is asked is shown and offered, at every tenth what everybody else is shown too, and at each
  question that the recorded answer can be given. The recorded games and dozens between random decks agree.
  It does not compare piles, or what emblems, dungeons and planes are called.
- `bots --new` has players that only know the protocol, and check that what they put together from
  the changes is what the engine has.
- `crash --new`, also `--routed`, kills engines and routers under such games.
- `tour --new` tries what each kind of client may and may not do, and sends noise.

## In which order

1. Done: the schema, starting and following, the state and its changes, answers, the router, and
   `replay --doubt`.
2. Done: settings, skipping ahead, only what can be answered, taking back, and loops. Left for later: what
   cannot be paid for, and which lines of the log no longer hold.
3. Done: convoke has moved over, and has let go of XMage and its bridge.
4. The old protocol goes. The state is already read directly from the game, and not from XMage's views.

## Decided

On 2026-12-26:

1. **Loops** go by tournament rules, and an opponent who gets something out of the loop is asked again.
2. **Chat** leaves the engine.
3. **Every hand** is for spectators and recordings only, in games started as open.
4. **Protocol Buffers**, with buffa on the engine's side.
