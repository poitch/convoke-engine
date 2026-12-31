# convoke-engine

A Magic: The Gathering rules server with no user interface. It runs turns, steps,
priority, the stack and the cards, asks each player their questions, and lets
others watch. The name is a working title.

**Status: early, and it plays whole games.** On XMage as it was on 26 December 2026
(`xmage.version`) it builds all 32,891 cards and passes 99% of XMage's own tests. It adds 178
cards that XMage lacks, among them those for stickers and Attractions (see "Cards of its own"). Not
there yet: matches of more than one game, and computer players that are cheap to run.

## Why

XMage has the most complete set of Magic rules in the open, and an engine that
needs a lot of memory and one blocked thread per game. This project keeps the
first and replaces the second. See `docs/design.md`.

## Run it

It needs Rust and git:

```sh
scripts/setup                           # gets the cards, once
cargo run --release -- serve            # 127.0.0.1:17200
```

The cards are XMage's, at the version in `xmage.version`. `scripts/setup` gets them from its repository
into `xmage/` (about 35 MB to download, 230 MB on disk), and is to be run again when that version has
changed. The engine reads them as they are, unless it has [a definition of its own](cards/xmage/README.md)
for a card, and needs no Java. It looks for them where it is started,
so start it at the top of this tree, or set `XMAGE_SRC` to the directory they are in, `xmage/<version>`.

There is no password, unless you set `ENGINE_KEY`. Convoke and a router (see below) send it if
they have the same one set. Set `BRIDGE_HOST` to listen elsewhere only where nothing but your own
server can reach it.

It speaks two protocols on that port, and tells them apart by how a client begins:

- Its own, in Protocol Buffers: a client gets the state of a game once and then only what
  changes, and every question with the choices there are. `proto/convoke.proto` says all of
  it, and `docs/protocol-2.md` why. It is new and can still change.
- That of convoke's XMage bridge: a line of JSON for each request, reply and event. A
  client of that bridge needs no change, unless there is an `ENGINE_KEY`: then its first line
  has to be `{"op":"hello","key":"..."}`.

## Who may do what

By its own protocol, whoever connects with the engine's key, or to an engine that has none,
may start games and take any seat. That is meant for a server that looks after its players.

A game that was started so has a key for each seat and one for watching. With
`ENGINE_PLAYERS=1` as well as `ENGINE_KEY`, anybody may connect without the engine's key, and
can only follow a game they have a key for. Without an `ENGINE_KEY` they could do anything, so
then the engine does not start. Nothing is encrypted yet, so this is for a network you trust.

## In a container

```sh
docker build -t convoke-engine .
docker run -d --name engine --restart unless-stopped -p 127.0.0.1:17200:17200 \
    -v convoke-engine:/var/lib/convoke-engine convoke-engine
```

The image is about 380 MB: the engine, and the part of XMage's source that it reads. The
games that are on are in the volume, so a new container with the same volume goes on with
them. `docker stop` kills it at once, which loses nothing.

Several engines behind a router (see below) can share a network:

```sh
export ENGINE_KEY=...
docker network create games
docker run -d --name east --restart unless-stopped --network games -e ENGINE_KEY \
    -e ENGINE_NAME=east -v east:/var/lib/convoke-engine convoke-engine
docker run -d --name west --restart unless-stopped --network games -e ENGINE_KEY \
    -e ENGINE_NAME=west -v west:/var/lib/convoke-engine convoke-engine
docker run -d --name router --restart unless-stopped --network games -e ENGINE_KEY \
    -e ENGINES=east:17200,west:17200 -p 127.0.0.1:17200:17200 convoke-engine convoke-engine route
```

## When it goes down

With `--diary dir` every move is written down before it is made. The next `serve`
with the same directory has each game that was on again, exactly as it was, down to
the ids and the open question. It answers at once and brings the games back behind
that, those somebody asks for first: a person's game takes a few seconds, one with
computers as long as they had to think.

- A client dials again and sends `snapshot` for each game, as after any lost
  connection. If a game needs more than five seconds, the reply is empty, and the
  table and the question follow as events.
- Answers are refused until the client has been shown the question again, so that
  one to an old question is never taken for the new one.
- Every move notes how the game stood before it. A game that comes out differently,
  because the cards or the engine have changed since, is given up and not continued:
  let games end before upgrading. Its diary is moved to `lost`.
- If a file cannot be read, a diary or a card, that does not make the game a lost one. A move that
  needs it is taken back, and the game goes on. If it gets no further that way, it is over for this
  `serve`, but unless somebody ends it, its diary stays where it is for the next one, and is no older
  by then. `status` counts it among those `forNext`. If it was the diary that could not be read as this
  `serve` started, only `Stop` of the engine's own protocol ends the game. A `serve` that cannot tell
  which diaries there are does not start.
- A move that brings the server down time and again is left out. If that does not help, or it
  is the very first one, the game is given up, so it cannot go on for ever.
- Lines of chat are not kept. A power cut can also cost the last moves, and then the
  game is a little further back.
- While the disk cannot be written, games go on and what is missing is kept in memory.
  It is written as soon as that is possible, but would not survive a crash until then.

The files hold the players' decks, the keys to their seats and what the rest of a game is shuffled by.
So only the user that `serve` runs as can read them, and a copy of one is a secret for as long as the
game is on. A diary is deleted an hour after its game has ended, or when
nobody has played it for 24 hours, not counting those the server was down. It goes at once when
the game is stopped or its table removed, and, by the bridge's protocol, when everybody has left it.
With `--keep` it is moved to `over` instead. A server that starts within that hour tries once to
have the ended game again, for whoever missed the end. Those that are on come first, except one that
the last server went down with as it came back.

## How it is doing

`convoke-engine status` prints, and the request `{"id":1,"op":"status"}` returns, the
games on, asleep and coming back, how busy the threads were over the last ten seconds
(`load`, from 0 to 1), the longest wait for a thread and the longest move in that
time, the memory in use, and how many games the next one may have that are not on here (`forNext`).
`status` fails when the server does not answer, so it serves as a health check.

## Upgrading

`convoke-engine drain` has an engine take no new tables. When `status` says it has no games, stop
it and start the new one. `--undo` takes that back. With `--diary` an engine that goes down before
its last game is over takes no new ones after that either. The same goes for one that has games
`forNext`: start the same version once more for those. If its log says that a diary cannot be taken
away, see to that first: it is tried again every minute, and would bring a game back that somebody has
stopped.

If the new version is for other sources of XMage's, run its `scripts/setup` first. The old ones stay
where they are for the engine that still reads them.

## Several engines

One engine should carry a thousand games or so on a machine like a Mac mini (reckoned from
500 measured), so most people need no more. For those who do:

```sh
export ENGINE_KEY=...        # on every machine, the same
# on one machine, and on another with --name west
BRIDGE_HOST=0.0.0.0 convoke-engine serve --name east --diary /srv/games
# in front of them, beside your own server
convoke-engine route east.lan:17200 west.lan:17200
```

The router speaks what an engine speaks, so a client only needs its address. A new table
goes to the engine that is least busy, and stays there.

- **Names** are up to 32 letters, digits, dashes and underscores. An engine's name is in
  front of the ids of its tables and games (`east.5f3c0a9e-…`), which is how the router
  knows where a request belongs. Engines may share a directory for diaries.
- **An engine goes down:** the others play on, and its own games go on when it is started
  again. By the engine's own protocol, whoever follows a game there loses the connection to the
  router, dials again and follows their games again, as after any lost connection. Everybody
  else stays connected, and what they ask of that engine is refused until it is back. By the
  bridge's protocol nobody has to do anything. If the engine stays away for ten minutes
  (`--wait secs`), or has lost a game when it comes back, players hear that the game is lost, or
  that their table is gone if its match had not started.
- **The router goes down:** start it again. That is also how to add an engine. It forgets which
  engine it lately asked to begin a game, in case somebody asks for the same game again, and
  how long an engine has been away: the ten minutes begin anew, and until it is back
  `status` does not know its name.
- **Upgrading:** one engine after the other, as above. `drain` is asked of the engine itself
  (`--at east.lan:17200`), and the router sends new tables to the others meanwhile. The router's own
  `status` shows every engine, and why one of them is not in use.
- **Moving an engine:** start one with the same name and files at another address that
  the router knows.
- **The key** keeps strangers out, but it and the games travel unencrypted. Engines
  belong on a private network or a VPN. The router asks its own clients for the same key, by
  either protocol. One that says none is let in as a player, by the new protocol, if the engines
  have `ENGINE_PLAYERS=1`. Like an engine, it only listens on its own machine unless `BRIDGE_HOST`
  says otherwise.

## Commands

| | |
|---|---|
| `serve` | host games; `--port n` or `BRIDGE_PORT`, `--threads n`, `--name name` or `ENGINE_NAME`, `--diary dir` or `ENGINE_DIARY`, `--keep`, and `--sleep secs` for how long a game waits before it is packed away |
| `route <host:port>...` | stand in front of several engines as if they were one; `ENGINES` can name them too, `--port n`, `--wait secs` |
| `status` | how an engine or a router is doing, `--at host:port` |
| `drain` | have an engine take no new tables, `--at host:port`; `--undo` |
| `replay <diary>` | a game from its diary again, for finding out what went wrong in it; `--quiet` as a server does it, `--doubt` comparing what the two protocols show. `LOG=1` prints what is said in it, `ASKED=1` each question, and `MARKS=1` what is needed to compare two runs |
| `listen <host:port> <game> [key]` | follow a game and print what is said in it; `--raw` has every message, as text |
| `play <deck>...` | one game with nobody thinking, printing its log |
| `games <deck>...` | many of those at once, for crashes |
| `bots <deck>...` | games over the wire, on this server or `--at host:port` |
| `tour <deck>...` | watching, reconnecting, undo, skipping, chat and conceding, over the wire |
| `crash <deck>...` | kill a server with games on, over and over, and check that every one comes back as it was; `--routed` with three engines behind a router. Whoever kills `crash` itself, or `tour --new`, has to stop the servers it had started |
| `load <deck>... --at host:port` | many tables at a person's pace, for the waits, CPU and memory of a server (`--pids`) |
| `bench <deck>...` | time per answer, with everything its players are sent |
| `test [name part]...` | XMage's own tests, and ours, for 55 seconds or `--secs n`; `--known failing.txt` for those that may fail |
| `cards [name part]...` | build every card |
| `convert [class]...` | our definitions of XMage's cards, made from its Java: see [cards/xmage/README.md](cards/xmage/README.md). `--out dir` keeps them, `--again` takes those that are there already too, `--check` builds each card both ways and compares, and nothing is kept if one differs, `--add` makes up the words that are missing, `--words dir` takes the words from there, and `--java` shows what a definition is turned back into |
| `check [package]...` | a list of the Java this engine does not understand |
| `natives [--against natives.txt]` | the Java it stands in for, and what changed there |

`status` and `drain` ask the engine at `BRIDGE_HOST` and `BRIDGE_PORT` unless there is an `--at`. What
`serve` or `route` cannot make sense of, on the command line or in the environment, keeps it from
starting. `convoke-engine` alone lists every flag. The other commands are as strict, and a setting that
is empty counts as not set.

Whatever looks for mistakes ends with an exit code other than 0 if a check failed, if an error came up in
a game that it played, or if there was nothing to look at, and `test` also if it did not get to all of the
tests. Some only tell: `check` makes a list, `listen` prints what it hears, and `tour` tells of an error only
where that spoils one of its checks. Lines that begin with `note:` or `[engine]` change no exit code. What
XMage only writes to its own log counts for `play`, `games` and our own tests.

`bots`, `crash` and `tour` speak the bridge's protocol, and with `--new` the engine's own. The bridge's
cannot say which sticker sheets are with a deck, so without `--new` they refuse one that has any, as `load`
does. `bots`, `load` and, without `--new`, `tour` can be sent to a server with `--at`. They play only at
tables of their own there, and take those away in the end. If somebody interrupts them, the tables stay
until they have been idle for a day, or for an hour if their game is over.

`--random` in place of decks makes some up. A deck is a text file with lines like `1 Sol Ring`: its
commanders under `Commander`, its sticker sheets under `Stickers`, with or without a number, and
everything else, Attractions too, under `Deck` or before any heading. What is under `Sideboard`,
`Maybeboard`, `Companion` or `Tokens` is not played. Anywhere else a line that is neither a heading nor
begins with a number is refused.

`CHECK=1` with any of these also runs the Java behind each shortcut of `src/vm/fast.rs`, and where a game
is played by the engine's own protocol, as with `--new` and `replay --doubt`, it puts together what a
client has. A difference is printed, and is an error like others, but one that comes up while the game is
only shown to somebody may be an `[engine]` line and nothing else. A server that is named with `--at` needs
it itself.
`STRESS=20000` packs a game away and takes it out again each time it waits for somebody, and while
it is set up after every 20,000 new objects. That must change nothing. `WEIGH=1` with `play` or
`replay` says what its memory goes on, and `TRACE=1` with `play`, `cards` or `test` what it is at.

`scripts/replays` plays the games in `tests/games` again. `scripts/record` makes them anew, all but one,
which a newer XMage needs: a diary only fits the cards it was played with. See
[tests/games/README.md](tests/games/README.md).

`src/proto.rs` is made from `proto/convoke.proto` by `scripts/proto`, which needs `protoc`.
Building the engine does not.

## Cards of its own

XMage lacks some cards, among them those with stickers and Attractions. `cards/` has 178 of them,
written the way XMage writes its own, and they are built into the engine.
[cards/README.md](cards/README.md) says how, and what they do not do yet.

The cards that XMage has are getting definitions of our own. A tool writes them, and writes them again
when XMage changes a card.
[cards/xmage](cards/xmage/README.md) has the first 36.

## Following XMage

`scripts/follow` fetches XMage's newest release beside the one in use, lists the
cards that are new or changed, runs `cards`, `natives`, `check`, `convert` and `test` on it, and writes a
report. It changes nothing: a person reads the report and then moves
`xmage.version`, `natives.txt` and `failing.txt`, writes our definitions again with `scripts/convert`, and
records `tests/games` again.

`tools/missing_cards.py` lists the cards that XMage lacks by group, and in each the most played first. It
compares a checkout with Scryfall's "oracle cards" file, and its first lines say how.

## License

MIT or Apache-2.0, at your choice. The XMage scripts it runs are MIT; see `NOTICE`.

convoke-engine is unofficial fan software. It is not produced by, endorsed by or affiliated with
Wizards of the Coast or the XMage project.
