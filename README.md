# convoke-engine

A Magic: The Gathering rules server with no user interface. It runs turns, steps,
priority, the stack and the cards, asks each player their questions, and lets
others watch. The name is a working title.

**Status: early, and it plays whole games.** On XMage as it was on 26 December 2026
(`xmage.version`) it builds all 32,891 cards and passes 99% of XMage's own tests. Not
there yet: matches of more than one game, and computer players that are cheap to run.

## Why

XMage has the most complete set of Magic rules in the open, and an engine that
needs a lot of memory and one blocked thread per game. This project keeps the
first and replaces the second. See `docs/design.md`.

## Run it

It reads XMage's Java source, so it needs a checkout, and no Java:

```sh
scripts/sources ../xmage "$(cat xmage.version)"
export XMAGE_SRC=../xmage
cargo run --release -- serve            # 127.0.0.1:17200
```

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
- A move that brings the server down time and again is left out. If that does not help, or it
  is the very first one, the game is given up, so it cannot go on for ever.
- Lines of chat are not kept. A power cut can also cost the last moves, and then the
  game is a little further back.

- While the disk cannot be written, games go on and what is missing is kept in memory.
  It is written as soon as that is possible, but would not survive a crash until then.

The files hold the players' decks. One is deleted an hour after its game has ended, or when
nobody has played it for 24 hours, not counting those the server was down. It goes at once when
the game is stopped or its table removed, and, by the bridge's protocol, when everybody has left it.
With `--keep` it is moved to `over` instead.

`convoke-engine notate <diary>` writes a game down for people: who played, cast and attacked
what, turn by turn. [docs/notation.md](docs/notation.md) says how to read it. It has no decks
in it unless `--diary` puts the diary at the end.

## How it is doing

`convoke-engine status` prints, and the request `{"id":1,"op":"status"}` returns, the
games on, asleep and coming back, how busy the threads were over the last ten seconds
(`load`, from 0 to 1), the longest wait for a thread and the longest move in that
time, and the memory in use. `status` fails when the server does not answer, so it
serves as a health check.

## Several engines

One engine should carry a thousand games or so on a machine like a Mac mini (reckoned from
500 measured), so most people need no more. For those who do:

```sh
export ENGINE_KEY=...        # on every machine, the same
# on one machine, and on another with --name west
BRIDGE_HOST=0.0.0.0 convoke-engine serve --name east --diary /srv/games
# beside convoke
convoke-engine route east.lan:17200 west.lan:17200
```

The router speaks what an engine speaks, so convoke only needs its address. A new table
goes to the engine that is least busy, and stays there.

- **Names** are up to 32 letters, digits, dashes and underscores. An engine's name is in
  front of the ids of its tables and games (`east.5f3c0a9e-…`), which is how the router
  knows where a request belongs. Engines may share a directory for diaries.
- **An engine goes down:** the others play on, and its own games go on when it is started
  again. By the engine's own protocol, whoever follows a game there loses the connection to the
  router, dials again and follows their games again, as after any lost connection. Everybody
  else stays connected, and what they ask of that engine is refused until it is back. By the
  bridge's protocol nobody has to do anything. If the engine stays away for ten minutes
  (`--wait secs`), or has lost a game when it comes back, players hear that the game is lost.
- **The router goes down:** start it again. That is also how to add an engine. All it forgets
  is which engine it lately asked to begin a game, in case somebody asks for the same game again.
- **Upgrading:** `convoke-engine drain --at east.lan:17200` has an engine take no new
  tables. When `status` says it has no games, stop it. `--undo` takes that back.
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
| `serve` | host games; `--threads n`, `--name name`, `--diary dir`, `--keep`, and `--sleep secs` for how long a game waits before it is packed away |
| `route <host:port>...` | stand in front of several engines as if they were one |
| `status` | how an engine or a router is doing, `--at host:port` |
| `drain` | have an engine take no new tables, `--at host:port`; `--undo` |
| `replay <diary>` | a game from its diary again, for finding out what went wrong in it; `--quiet` as a server does it, `--doubt` comparing what the two protocols show |
| `listen <host:port> <game> [key]` | follow a game and print what is said in it; `--raw` has every message, as text |
| `play <deck>...` | one game with nobody thinking, printing its log |
| `games <deck>...` | many of those at once, for crashes |
| `bots <deck>...` | games over the wire, on this server or `--at host:port` |
| `tour <deck>...` | watching, reconnecting, undo, skipping, chat and conceding, over the wire |
| `crash <deck>...` | kill a server with games on, over and over, and check that every one comes back as it was; `--routed` with three engines behind a router |
| `load <deck>... --at host:port` | many tables at a person's pace, for the waits, CPU and memory of a server (`--pids`) |
| `bench <deck>...` | time per answer, with everything four players are sent |
| `test [name part]` | XMage's own tests |
| `cards [name part]` | build every card |
| `check` | Java this engine does not understand |
| `natives [--against file]` | the Java it stands in for, and what changed there since that was written to the file |

`bots`, `crash` and `tour` speak the bridge's protocol, and with `--new` the engine's own.

`--random` in place of decks makes some up. A deck is a text file with lines like
`1 Sol Ring`, its commanders under `Commander` and its sticker sheets under `Stickers`.
Attractions can stand anywhere among the cards.

`CHECK=1` with any of these runs the Java behind each shortcut of `src/vm/fast.rs` as well, and
stops where the two differ. `STRESS=20000` packs a game away and takes it out again each
time it waits for somebody, and while it is set up after every 20,000 new objects. That
must change nothing. `WEIGH=1` with `play` says what its memory goes on.

`src/proto.rs` is made from `proto/convoke.proto` by `scripts/proto`, which needs `protoc`.
Building the engine does not.

## Cards of its own

XMage lacks some cards, among them those with stickers and Attractions. `cards/` has the rules they
need. The cards themselves are not here yet. [cards/README.md](cards/README.md) says more.

## Licence

MIT or Apache-2.0, at your choice. The XMage scripts it runs are MIT; see `NOTICE`.

convoke-engine is unofficial fan software. It is not produced by, endorsed by or affiliated with
Wizards of the Coast or the XMage project.
