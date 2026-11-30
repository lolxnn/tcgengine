# The netcode review, items 1 to 5 (2026-11-30)

The ROADMAP's netcode review (2026-11-29) listed six items; the first five were built in one session,
in three commits (`5363a3c1`, `70aff5cf`, `4f171c98`), each through the commit gate and
`scripts/online-e2e.mjs` (two browsers; the last also with `SEATS=4`). Signed entries (6) wait, as the
ROADMAP says, for play with people who aren't friends.

## How it was measured

`web/src/net/sync.ts` took the replication out of `room.ts`: the Yjs document, a `Store` and a wire,
no network and no IndexedDB, so Node runs the page's own code. `web/src/net/sim/` runs n of them on a
virtual clock, seeded, through loss, repeats, reordering, splits, reloads, lost storage, racing
rewinds and reloads while an answer is saved (`multiplayer.md` §8). The convergence test is in the
commit gate when `web/src` changed (`npm run test:net`, about 25 s): every peer ends with the same
entries on the same branch, caught up; nothing another peer received is lost; no double writer but
after lost storage, and none that undoes more than its own answer. `node src/net/sim/report.ts`
measures a long game; `SEED=n TRACE=1 node src/net/sim/report.ts SCENARIO` prints one seed's events.

## Numbers (a four-player game of about 4,000 answers, no faults)

| | before (`c3c4606b`) | after |
|---|---|---|
| document | 746 KB, 189 B an entry | 258 KB, 69 B (a state hash on every answer) |
| state vector | 35 KB | under 100 B |
| a quiet room, per peer | 21 KB/s | 5 B/s |
| a rejoin with nothing saved | 1.6 MB, 16 s through TURN at 100 KB/s | 255 KB, 2.5 s |
| double writers, reload while saving (12 seeds) | 3 | 0 |

## What the simulator found

- **The baseline was sound but for item 3.** Every scenario converged before any change. A reload
  inside the few milliseconds an answer takes to save made a double writer in 3 seeds of 12.
- **Lost storage still allows a double writer** (seed 19): a page answered, sent, lost its storage,
  and caught up from the one peer that had missed the answer while the peer that held it was not yet
  connected; it answered the same place again and the table played on. No wait fixes this (the page
  can't know who holds what it forgot), so the rule changed: of two answers at one place the one more
  answers follow is current (`history.ts`), and the forgotten answer, arriving late, undoes only itself.
- **A page could wait forever to catch up** once the tick sent only a digest: a lost question was
  never asked again. Found by the lossy scenario playing a sixth of its usual answers; fixed, and the
  test now fails a page that never catches up.
- **A rejoin cost three copies of the game**: every peer sent everything, then the rejoining page
  passed each diff on to everyone. Now one peer first, the rest for what is missing, and no diff is
  passed on.

## After the report (the owner's choices, same day)

- **Updates were flooded**: each page passed every update it received to all its peers, so that two
  who can't connect play through a third; in a four-player mesh an answer was sent about 12 times
  (3.5 MB in the 4,000-answer game, against a 255 KB document), through TURN the server's bandwidth.
  Now each page names its connections in the document (`links`) and passes an update only to a peer
  the sender isn't connected to: 872 KB. The owner accepted the cost: a record out of date, or a lost
  message, waits for the next digest (5 s). Under the simulator's 20% loss the game plays half as fast.
- **A bug of `4f171c98`, found measuring this**: a page that caught up from the peer it asked first
  kept asking it again every 5 s (`#asking` was never cleared), 20 B/s a peer in a quiet room
  instead of 5. Fixed; the calm scenario now fails a quiet room that sends more than digests.
- `online-e2e.mjs`'s engine-trap check arms the trap only once that page decides.

## Item 6: signed streams (same day)

Signatures over Yjs would have stopped impersonation only: any Yjs client can delete or overwrite any
key, so a peer could still erase the history. The owner chose to take the history off Yjs. Each page
now writes a signed append-only stream (`sync.ts`), the key being the player's Trystero identity
(`sign.ts`; its key-to-user-id derivation is checked against Trystero's own in `sim/sign.test.ts`);
starts and rewinds count only from seated players (`history.ts`, `permitted`). Old rooms don't open
(the owner's choice); Yjs and y-indexeddb are out of `package.json`.

What the simulator and the browsers found while building it:

- **Seeds didn't replay**: WebCrypto's SHA-256 resolves on its own thread's time. The simulator now
  uses stand-ins that resolve at once (`sim/keys.ts`); two runs of a scenario give the same output.
- **An honest player taken for a forger** (lost storage, 4 seeds of 40): a page answered `have` from
  its own records before they were saved, so a reload could forget a record a peer held, and the page
  wrote that place again. Own records now enter the stream only once saved.
- **The same, in Chrome** (`online-e2e.mjs`, a browser killed with SIGKILL): IndexedDB says a write is
  done before it reaches the disk. A page's own records are now written with `strict` durability; the
  e2e checks that nobody is taken for a forger after the kill.
- **The forger** (`sim/`, scenario `forger`: answers for others' seats, rewinds and starts it may not
  write, records under another's stream, records altered as it passes them on, two records for one
  place): over 40 seeds nothing of it counts anywhere, and no honest player is frozen.

| A four-player game, ~3,700 answers | Yjs (morning) | signed streams |
|---|---|---|
| saved | 255 KB | 587 KB (161 B a record: the 64-byte signature) |
| a rejoin with nothing saved | 255 KB, 2.5 s through TURN | 594 KB, 5.9 s |
| a quiet room, per peer | 5 B/s | 5 B/s |

## Left open
- `y-indexeddb` is out of `web/package.json` (`net/store.ts` replaced it); the local lock file, never
  committed, still lists it until the next `npm install`.
- Play with strangers still needs hidden information (`multiplayer.md` §9): every browser has every
  deck and the seed. A seated player can also still rewind at will (no votes yet, §6).
- A forger's two records freeze its stream: if a seated player does it, their later answers don't
  count and the game waits until someone rewinds. Signing twice takes a modified client, so for now it
  ends that player's game rather than anything subtler.
