// The convergence test (ROADMAP, netcode review 1; multiplayer.md phase B): simulated peers through
// every fault end on the same branch, holding the same entries, none that another peer had
// received is lost, and no answer is written twice at one place. A failure names its scenario and seed: `SEED=… SCENARIO=… npm run test:net`.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { faults, SCENARIOS } from './scenarios.ts';
import { World } from './world.ts';

const SEEDS = Number(process.env.SEEDS ?? 12);
const only = process.env.SCENARIO;
const seeds = process.env.SEED ? [Number(process.env.SEED)] : Array.from({ length: SEEDS }, (_, i) => i + 1);

for (const name of Object.keys(SCENARIOS)) {
  if (only && only !== name) continue;
  test(`converges: ${name}`, async (t) => {
    let doubleWriters = 0;
    let undone = 0;
    let answers = 0;
    for (const seed of seeds) {
      const peers = 2 + (seed % 3);
      const w = new World({ seed, peers, play: 90_000, faults: faults(name) });
      const o = await w.run();
      assert.ok(o.converged, `${name}, seed ${seed}, ${peers} peers: ${o.why}`);
      // Saved, then sent, and caught up before answering: nobody answers twice at one place. A page
      // that lost its storage can't know who holds what it wrote, so it can; then the answer it
      // forgot is all that is undone, never what was played after the second (history.ts).
      const f = faults(name);
      // The forger's records that aren't its own are refused on arrival (the rest don't count: checked
      // in `converged`).
      if (o.forgeries > 5) assert.ok(o.refused > 0, `${name}, seed ${seed}: ${o.forgeries} forgeries and nothing refused`);
      // A quiet room sends digests only (netcode review 4): 8 bytes per peer per 5 s to each other.
      assert.ok(o.idlePerPeerSecond <= 2 * peers, `${name}, seed ${seed}, ${peers} peers: a quiet room sends ${o.idlePerPeerSecond.toFixed(1)} B/s per peer`);
      if (!f.wipeEvery) assert.equal(o.doubleWriters, 0, `${name}, seed ${seed}, ${peers} peers: double writers`);
      assert.ok(o.undone <= o.doubleWriters, `${name}, seed ${seed}, ${peers} peers: ${o.undone} answers undone by ${o.doubleWriters} double writers`);
      doubleWriters += o.doubleWriters;
      undone += o.undone;
      answers += o.answers;
    }
    t.diagnostic(`${seeds.length} seeds, ${answers} answers; double writers ${doubleWriters}, answers undone by them ${undone}`);
  });
}
