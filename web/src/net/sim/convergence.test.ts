// The convergence test (ROADMAP, netcode review 1; multiplayer.md phase B): simulated peers through
// every fault end on the same branch, holding the same entries, and none that another peer had
// received is lost. A failure names its scenario and seed: `SEED=… SCENARIO=… npm run test:net`.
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
      doubleWriters += o.doubleWriters;
      undone += o.undone;
      answers += o.answers;
    }
    t.diagnostic(`${seeds.length} seeds, ${answers} answers; double writers ${doubleWriters}, answers undone by them ${undone}`);
  });
}
