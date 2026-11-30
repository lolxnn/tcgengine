// The netcode's numbers, from the simulator (ROADMAP, netcode review 4 and 5):
//   node src/net/sim/report.ts                 what a long game costs: the document, the state vector,
//                                              idle traffic, a rejoin with nothing saved
//   node src/net/sim/report.ts SCENARIO [N]    each seed's outcome in a scenario (default 12 seeds)
import { faults, SCENARIOS } from './scenarios.ts';
import { CALM, World } from './world.ts';

const [name, n] = process.argv.slice(2);

if (name) {
  if (!SCENARIOS[name]) throw new Error(`no scenario ${name}: ${Object.keys(SCENARIOS).join(', ')}`);
  console.log('seed peers converged entries answers double undone lost why');
  for (let seed = 1; seed <= Number(n ?? 12); seed++) {
    const peers = 2 + (seed % 3);
    const o = await new World({ seed, peers, play: 90_000, faults: faults(name) }).run();
    console.log(seed, peers, o.converged, o.entries, o.answers, o.doubleWriters, o.undone, o.lost.length, o.why);
  }
} else {
  // A long four-player game, no faults: about 4,000 answers.
  const w = new World({ seed: 1, peers: 4, play: 360_000, faults: { ...CALM, think: [20, 200] } });
  w.track = false;
  const o = await w.run();
  const s = w.sizes();
  const kb = (b: number) => `${(b / 1024).toFixed(1)} KB`;
  console.log(`answers            ${o.answers}`);
  console.log(`document           ${kb(s.doc)} (${(s.doc / o.entries).toFixed(0)} B per entry)`);
  console.log(`state vector       ${kb(s.stateVector)}`);
  console.log(`idle, per peer     ${kb(o.idlePerPeerSecond)}/s`);
  console.log(`sent in the game   update ${kb(o.bytes.update)}, have ${kb(o.bytes.have)}`);
  const before = o.bytes.update + o.bytes.have;
  const r = await w.rejoin(3);
  const sent = r.bytes - before;
  console.log(`rejoin, nothing saved: ${kb(sent)} sent (${(sent / 100 / 1024).toFixed(1)} s through TURN at 100 KB/s)`);
}
