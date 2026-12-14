# Online play for friends: peers with the same engine and the same history

Status: design, 2026-11-25. Built in `web/src/net/`: two to six seats (2026-11-26: the players present
in the order they joined, those who chose to watch and any past the sixth watching; the room leader, the
first present, starts; no concession, no votes). `scripts/online-e2e.mjs` plays two browsers with
injected faults, and with `SEATS=4` four browsers in one room. The order of work is in `docs/ROADMAP.md`.

**Scope.** A group of friends playing (Commander first). Information is hidden by the UI only: every
browser has every deck, the seed and the whole history. Play against untrusted opponents is a later,
separate step, with the engine on a server (section 9).

## The guarantee

**The shared game survives whatever happens**: a disconnection, a reload, a desync, an engine panic, a
lost peer, a bad build. Everything below serves this, and a choice that trades it away is wrong.

1. **The history is the game.** An engine's state is derived from it and can be thrown away and rebuilt
   at any time. Nothing is recorded only in an engine.
2. **The history lives outside the engine.** A panic traps the engine's wasm instance and its memory
   isn't trusted after that. The history is a JavaScript document (Yjs), saved in IndexedDB.
3. **Tried, saved, sent, shown.** The writer's engine applies an answer first. Only one that worked is
   saved, then sent. An answer that panics is never sent: the engine is rebuilt from the history, and
   the player chooses again.
4. **Every peer has everything.** The game exists while one browser has its history. Any peer, or an
   exported file, can reopen the room. The page shows how many peers hold the latest entry, and warns
   a player who is alone with it.
5. **Nothing is deleted.** Losing branches and rewound entries stay (section 4).
6. **Every failure has a way back to play.** A pause is a step of a recovery, never its end (section 7).

## What we don't write

Netcode isn't ours. Checked 2026-11-25 (npm registry and the libraries' documentation):

| Piece | Who does it |
|---|---|
| Rooms, signalling, WebRTC mesh, requests, chunking, TURN | **Trystero** 0.27.0 (2026-11-11, MIT), about 46 KB compressed |
| Identity (a verified user id, kept over reloads, one for two tabs), the lobby's state, presence | Trystero (`userId`, `makeState`, `makeUserState`); its key also signs the history (`net/sign.ts`, section 2) |
| Merging the history in any order, with gaps and repeats, and catching up from a peer | ours since 2026-11-30 (`net/sync.ts`: signed append-only streams). **Yjs** (13.6.33) did it until then; any peer could delete or overwrite anything in a Yjs document, which signatures can't prevent (netcode review 6) |
| Saving it in the browser | ours since 2026-11-30 (`net/store.ts`, about 60 lines): y-indexeddb (9.0.12) gave no way to wait for a write, and the guarantee's "saved, then sent" needs one |

Ours: what an entry is, which branch is current (section 4), `allowed` and `permitted` (section 6), the
recovery ladder (section 7), and the replication: `net/sync.ts` (the streams, the store, the messages,
catching up) knows neither the network nor IndexedDB, so the simulator (`net/sim/`, section 8) runs the
page's own code.

- **Signed streams** (netcode review 6, 2026-11-30). Each page writes one stream of records, numbered from
  0, each signed with its player's key: record 0 holds the key and a nonce, the stream's id is a hash of
  both (nobody can claim another's) and its writer is the user id the key hashes to. A record is taken
  only in order, only if its signature is its writer's, whoever passes it on, and never changed or
  deleted after. The records are the history's entries (start, answer, rewind; an entry's id is its
  stream and number), the player's member record and their links (the latest of each counts).
- **A page that lost its storage starts a new stream**, so a player never signs two records for one
  place. One who does is a forger: the two records, passed on as a proof, freeze that stream at the
  place for everyone (section 7). A page's own records are saved with IndexedDB's `strict` durability
  before they are sent: Chrome otherwise reports a write done before it reaches the disk, and a browser
  killed then came back without records its peers held, wrote them again differently, and was frozen
  as a forger (found by `online-e2e.mjs`'s SIGKILL step).
- **Rooms saved before the streams** (Yjs, `tcg-room-<id>`) don't open; the page offers to delete them.

- **The relay is Trystero's `ws-relay`**, in the small Node server that serves the page (`Dockerfile`,
  `web/server.mjs`, `/relay`). A build without one (`VITE_RELAY` unset, as `scripts/web.sh` makes) uses
  Trystero's public Nostr relays, which see encrypted connection messages; `?relay=public` forces them.
- **Seen in the prototype** (2026-11-25, two local Chromiums, a local relay): a reloaded or killed browser
  rejoins and catches up. **Not tried:** the public relays, NATs, other browsers, a link that drops while
  both pages stay open.
- **TURN** (2026-11-28): the server offers TURN servers at `/api/ice` (`TURN_URLS`, and `TURN_SECRET`:
  coturn's `static-auth-secret`, from which each answer makes credentials good for a day); the
  `turn` service of `compose.yaml` runs coturn. Without TURN, players whose NATs can't be punched
  through (mobile carriers, CGNAT, symmetric NATs, offices) never connect, and each sees an empty room.
- **What the page tells** (2026-11-28): the lobby shows each peer's route (direct, or through the TURN
  server) and why someone couldn't connect (Trystero's `peer-connect-failed`: no TURN offered, or TURN
  failed too; `relay-failed`: the signalling relay is unreachable). `tcg.online.net` has the candidate
  pair's types for reports. `?ice=relay` allows only TURN, the path two symmetric NATs leave; `?ice=host`
  only this machine's own addresses.
- **Tested on one machine** (`scripts/online-e2e.mjs`): the default run connects directly; `ICE=relay`
  plays the whole run through a local coturn; `ICE=none` (TURN only, none offered) checks that both
  pages say why no one joins. Not yet: real NATs (a lab of network namespaces or containers with NAT
  routers, if a failure remains that these don't explain).
- Trystero's `roles()` isn't used: an
  admin there is one key, and the leader's role passes on.
- **Not `y-webrtc`:** its last release is of 2023 and it stands on `simple-peer` (2022).
- **Not Trystero's shared state for the history:** it keeps the last write of a slot, with quotas.
- **One stream per page load's storage.** A stream's records wait for the ones before them, so a lost
  record holds back its page's later ones until the next digest round (below) finds it; they wait
  anyway, since each entry follows the one before. (With Yjs, the same held for its client ids; one
  per entry, until 2026-11-30, made the state vector grow with the game: 35 KB at 4,000 answers.)
- **What goes over the wire** (`sync.ts`): `update` (records: this page's own once saved, a peer's
  passed on), `have` (per stream, how many records and a running hash of their signatures) answered by
  `diff` (the records the asker misses, a stream whose records differ whole; not passed on), every 5 s
  `sum`, 8 bytes digesting the `have`, answered with `have` by a peer whose own differs, and `proof`.
  A quiet room sends about 5 bytes a second per peer.
- **Passed on only where needed** (2026-11-30): each page writes the users it is connected to in the
  document (`links`), and passes a peer's update only to its own peers that the sender's record
  doesn't name, so two who can't connect still play through a third. Passing everything to everyone
  sent each answer about 12 times in a four-player room. A record out of date (a link that just
  dropped) leaves a peer without an update until the next digest, 5 s at most; so does a lost
  message, which flooding used to make up for (the simulator's 20% loss plays half as fast; WebRTC's
  data channels are reliable, so a real loss is a dropped connection).
- **Records are packed** (`sync.ts`: `[stream, n, body, signature]`, the body an array by kind): about
  160 bytes an answer with its state hash and its 64-byte signature (base64).
- **Measured** (`node src/net/sim/report.ts`, 2026-11-30, a four-player game of 3,700 answers, a state
  hash on every answer): 587 KB saved; a page that lost its storage gets it back from one peer, then only
  the rest from the others: 594 KB, 5.9 s through TURN at 100 KB/s. (Unsigned in Yjs, the same day:
  258 KB and 2.5 s; before the netcode review, 1.6 MB and 16 s.)
- Exact versions are pinned in `package.json`; Trystero is young (0.x, breaking changes) and is reached
  through one small module.

## 1. Shape

- Every browser runs the engine (wasm) and applies the same ordered history of commands.
- **There is no host.** Every peer has the deck lists and the history, and any of them can bring
  another up to date.
- **The room leader** is the player who made the room. They arrange seats, set options and press
  Start; after that they are an ordinary player. If they leave the lobby, the next to have joined
  takes over.
- **WebRTC data channels, full mesh** (6 connections for four players), STUN, and TURN when the server
  offers it (Trystero's `turnConfig`, from `/api/ice`; "What we don't write" above).
- **Anyone passes anything on.** Records are signed by their writers, so they are the same whoever
  brings them, and two players who can't connect directly still play together through a third.
- A room is only a name while someone is in it; signalling holds no game data.
- Four seats on the board first, up to six in the protocol, seats as data everywhere (the engine is
  n-player).

## 2. Identity and rooms

- Trystero's `userId`: a key pair in the browser, verified by every peer. No scheme of ours, and a seat
  belongs to a `userId`. The username is presence data.
- The same key signs every record a player writes (2026-11-30, `net/sign.ts`): the page reads
  Trystero's identity from its IndexedDB (`trystero_identity_v1`, under the app id; the private key
  can't be exported but signs), and the user id is a hash of the public key, as Trystero derives it
  (`sim/sign.test.ts` checks the derivation against Trystero's own). So a record proves who wrote it,
  whoever passes it on.
- A room is a random id in the link's fragment: `/b/<build>/#room=<id>`.
- A player who lost their storage has a new `userId`: anyone may give them the seat (section 6).

## 3. The same client

The link names the build, so everyone who opens it loads the same files; the static host keeps old
builds. (Amended 2026-11-26, `docs/architectures/web.md` §5.6: the server keeps the current build and one
previous build, a build being the engine: the hash of the wasm and the bundle. A room, or a local game, on
the previous build finishes its game there; its next game is on the current one. Links are
`/play/room#<id>`, or `/b/<build>/play/room#<id>` for the previous build.)
At join, peers compare:

1. the build;
2. the card database's hash (the card compiler uses hash maps, so equal sources aren't enough);
3. the golden game's hash, **computed in each browser**: a browser that computes differently is
   found before the game.

Any difference blocks Start and names the player.

## 4. The history

Entry 0 is `start {build, db_hash, seed, seats, decks, options}`. Each later one is

    entry {epoch, n, author, body, prev, state_hash}

`prev` is the hash of the chain up to entry `n - 1`, and `state_hash` the engine's state hash after
the entry. The chain identifies a history: two peers with the same chain hash at `n` have the same
first `n` entries.

Bodies:

| Body | Written by |
|---|---|
| `respond {decision, option, answer}` | the decider of the pending decision |
| `concede {seat}` | anyone |
| `rewind {to}` | anyone |

**Answers have one writer.** Only the decider can answer, so within an epoch at most one peer can
write each answer, and answers alone never conflict.

**`concede` and `rewind` can be written by anyone, at any time** (for now: section 6), so they can
race an answer or each other. They start a **new epoch**: a branch whose first entry they are, from
the writer's head (`concede`) or from entry `to` (`rewind`), with the writer's highest known epoch
plus one.

**Which branch is current:** the greatest `(epoch, author's public id)`. It is the same at every peer
whatever order messages arrive in. An entry of a losing branch isn't applied; its writer is told
("your answer was undone by Ann's rewind").

**Nothing is erased.** The history is a tree: the branches that lost, and what a rewind left, are
kept and can be returned to by another rewind.

| Received | Do |
|---|---|
| the next entry of the current branch, author allowed | apply, compare `state_hash` |
| an entry already held | ignore |
| an entry of a branch that wins over the current one | get what is missing of it, go back to the fork, replay |
| an entry of a losing branch | keep it, don't apply it |
| an entry whose predecessor is missing | ask for it |
| an answer not by the decider, or one the engine refuses | refuse it and report |
| a different answer at a position already answered, same epoch | section 7: a double writer |

**A split network.** Answers alone don't diverge: the side with the decider goes on, the other waits.
If both sides write `concede` or `rewind`, they diverge; when they meet, the winning branch becomes
current everywhere, the page says so, and the other is kept.

## 5. Reconnecting

1. Ask **everyone** for `head {epoch, author, n, chain, state_hash}`.
2. Ask **one** peer, of the winning branch and the furthest ahead, for the entries missing. The
   others give their chain hash at their own `n`.
3. Compare the chains, replay, compare `state_hash`.
4. All agree: rejoin. A peer only behind agrees, since its chain is a prefix.
5. Otherwise pause, show who differs and from where, and climb the recovery ladder (section 7).

Steps 1–3 are `have` and `diff` (`sync.ts`; Yjs's state vector and update until 2026-11-30), plus our hashes: the peer's own saved history means that
usually only its tail is sent. Measured 2026-11-25, natively,
in random games: 4,000 answers of a two-seat game are about 14 KB; replaying 3,500–6,000 answers of a
four-seat game took 0.4–1.5 s; the state hash takes 0.04 ms, so it goes with every entry.

A peer answers nothing until it has synchronized. Built 2026-11-30 (`sync.ts`): a page that loads
asks the first peer that connects for what it misses (`have`, answered by `diff`), then each other
one for what is still missing; it is caught up once every peer connected has answered (or sent a
digest equal to its own), or after 5 s with nobody there, and until then its board is
locked (`Remote.held`) and it writes nothing, not even a rewind. A page that lost its storage can
still miss what only a peer not yet connected holds; section 7, double writer, settles that.

## 6. Permissions

Authors are verified (section 2), so permissions mean something. Since 2026-11-30 (`history.ts`):

- **An answer** counts only from the player of the seat that decides (`allowed`; `current` keeps only
  answers by their seat's player, so a forged one can't even win a place).
- **A start** counts when no game has begun, or when its writer sits in the game that counted last: the
  room's next game is started by a player of this one (`permitted`).
- **A rewind** counts when its writer sits in the game it goes back into, and that game's start counts.

So a watcher, or anyone else in the room, can't take a game over. No vote and no clock yet: any player
of a game may rewind it to any entry. Restrictions (consent to rewinds, votes to drop a player, clocks)
are added in `allowed` and `permitted`, and nowhere else.

## 7. Safety nets

| Failure | Net |
|---|---|
| **Desync** (a state hash differs) | The recovery ladder below |
| **Engine panic, own answer** | It was never sent: rebuild the engine, choose again; a report is saved |
| **Engine panic, another's answer** (it worked for its writer) | The recovery ladder below |
| **Double writer** (two tabs, or a reload that answers again) | A tab lock; an entry is saved before it is sent; a peer synchronizes before answering. If it still happens (a page that lost its storage, section 5), both answers are kept, and the one more answers follow is current (then the smaller id): the forgotten answer, arriving late, never undoes what the table played after the second. Any player's rewind (a new epoch) can go back to the other |
| **The game out of step** (`online.trouble`: a desync that a rebuild didn't heal, an answer that can't be applied) | The board is locked (`Remote.held`): an answer would run this engine ahead of the history. A rewind is the way on |
| **Reload, crash** | The records in IndexedDB (`store.ts`) after each one, a page's own on disk before it is sent; rejoin by replay |
| **A forger** (a record not signed by its writer, or altered on the way; an answer, start or rewind not permitted; two records for one place) | Refused on arrival, or kept and not counted (section 6). Two records signed for one place are passed on as a proof: that writer's stream counts up to the place, for everyone. The page says once, quietly, who passed a forgery on (`online.forgery`). Simulated in `sim/` (`forger`) |
| **Storage lost or refused** (a private window, eviction) | The other peers' copies; the page asks for persistent storage and says when it has none |
| **Everyone leaves** | Any one of them reopens the room from its saved history; the link stays the same |
| **A build that can't go on** | Entries keep the answer itself besides its index, so a history can be replayed on a fixed build, as far as each answer is still legal; what can't follow stays as a branch |
| **Lost, repeated, reordered messages** | Entries are identified by `(epoch, author, n, chain)`; repeats are ignored, gaps are asked for |
| **A player gone** | The game waits for them; anyone may concede for them |
| **Automation** | Auto-pass and auto-pay run in the decider's browser and travel as ordinary answers. No peer runs them for another seat |

**The recovery ladder**, each step only if the one before failed, the history untouched throughout:

1. Rebuild this engine from its own history, and compare again.
2. Get the history again from another peer (the others check its chain), rebuild, compare.
3. The peers agree on the last entry whose state hash is the same for all. Everyone is taken there
   by a rewind, and play goes on from it; the entries after it stay as a branch.
4. If one engine keeps differing, that player's page shows the game from another peer's engine, which
   sends them views and takes their answers (the `GameSource` of section 9, between peers). They go
   on playing; a report is saved.

Step 4 also serves a browser that can't run the engine at all. It is built last; until then, a peer
whose engine keeps failing can only be rewound with the others or wait.

Known limits: anyone can read hidden cards with developer tools; peers see each other's IP addresses,
and the STUN server's operator sees theirs.

## 8. Where it lives

- `web/src/net/`: the history's rules (pure functions from the set of entries to the current branch, and
  `allowed`, `permitted`: `history.ts`), the replication (`sync.ts`), keys (`sign.ts`), the recovery
  ladder (`online.svelte.ts`), and the modules that reach Trystero (`room.ts`) and IndexedDB
  (`store.ts`). The rules and the replication have no I/O and are tested in Node over simulated peers
  (`net/sim/`, 2026-11-30): seeded, on a virtual clock (WebCrypto's SHA-256 and ECDSA replaced by
  stand-ins that resolve at once, `sim/keys.ts`, or a seed wouldn't replay), through loss, repeats,
  reordering, splits, reloads, lost storage, racing rewinds, reloads while saving and a forger; every
  honest peer must end on the same branch with the same entries, nothing received lost, no double
  writer but after lost storage, nothing of the forger's counting, no honest player taken for a forger.
  Real keys: `sim/sign.test.ts`. `npm run test:net` (in the commit gate when `web/src` changed);
  `node src/net/sim/report.ts` measures a long game (sizes, idle traffic, a rejoin);
  `node src/net/sim/report.ts SCENARIO`, and `SEED=n TRACE=1`, one seed's events.
- `tcg-play`: the n-seat session.
- `web/`: the lobby, the board.

## 9. Toward a server

The page reads the game through one interface, `GameSource` (the view, submitting a command, what
changed). A server that runs the engine and sends views is another implementation of it and replaces
the replicated history. Before that, the engine must stop identifying hidden cards: today an object's
id and key follow deck-list order and survive shuffling (measured 2026-11-25: with the deck list
known, all 140 cards of 20 opening hands were named), and the PRNG isn't cryptographic.

## 10. The connection log

(Added 2026-11-28.) The TURN server relays for anyone
holding credentials, and any page can ask `/api/ice` for them, so the server keeps a log, to see misuse
and how many players need TURN rather than a direct connection.

- **Where:** `NET_LOG_DIR` (compose: `./netlog`, owned by uid 1000, the user of both containers). One
  file a day (UTC) from each writer: `net_<day>.jsonl` from the server (`web/src/lib/server/netlog.ts`),
  `turn_<day>.log` from coturn (`-v`, its own daily roll). Both are deleted after `NET_LOG_DAYS` (30).
  Unset: no log, and the page doesn't report.
- **What, with the address it came from** (`X-Forwarded-For`, the hop Caddy adds):
  - `ice`: credentials handed out, to which browser. The browser id is random, kept in the browser
    (`localStorage`), and is the TURN username's second part (`<expiry>:<id>`), so coturn's lines name it.
  - `ping`: a page in a room, when its routes or failures change (at most every 10 s) and every two
    minutes: its Trystero user id, a hash of the room's id (never the id: it opens the game), each peer's
    state, route (direct or TURN), candidate pair and round trip, and the failures.
  - coturn: each session's username, its allocations, bytes each way (logged every 4,096 packets and at
    the end, as intervals), and the client's address and the reason when it closes.
- **Read it:** `python3 -I scripts/net-usage.py netlog`. Per day: browsers that were all direct, through
  TURN, or never connected; connections by route; TURN's sessions and bytes by browser, with the
  addresses its page and its TURN sessions came from; warnings for TURN used by a browser that never
  pinged or from an address its page never came from, and for an address asking for credentials often.
- **Limits that make misuse worth little:** coturn allows 12 allocations a username, 300 in all, 100 KB/s
  a session (a four-player game moved about 1.7 MB a browser over a minute of fast random play), and
  never relays to private or loopback addresses; `/api/ice` answers 60 times an hour an address,
  `/api/net` 600.
- The lobby's privacy line says the log exists.
- Tested: `scripts/online-e2e.mjs` writes the log of its run and checks the summary against what the
  pages saw (two and four browsers; direct, through TURN, and with no path).
