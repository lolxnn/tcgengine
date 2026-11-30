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

## Left open

- **Updates are flooded**: each page passes every update it receives to all its peers, so that two
  who can't connect play through a third. In a four-player mesh an answer is sent about 12 times
  (3.5 MB in the 4,000-answer game, against a 258 KB document); through TURN that is the server's
  bandwidth. Each page could name its connections in its member record, and pass an update only to a
  peer not connected to the one it came from (a stale record costs one digest round, 5 s).
- `y-indexeddb` is out of `web/package.json` (`net/store.ts` replaced it); the local lock file, never
  committed, still lists it until the next `npm install`.
- `online-e2e.mjs`'s "engine trapped on its own answer" waits 3 s for page A to answer: when B decides
  throughout, it fails (2 runs of 4 here, unrelated to the netcode).
