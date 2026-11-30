// The faults the convergence test plays through (ROADMAP, netcode review 1), each over many seeds.
import { CALM, type Faults } from './world.ts';

export const SCENARIOS: Record<string, Partial<Faults>> = {
  calm: {},
  lossy: { loss: 0.2, dup: 0.1, delay: [5, 600] },
  reloads: { reloadEvery: 6000 },
  'lost storage': { wipeEvery: 20_000, reloadEvery: 15_000 },
  splits: { splitEvery: 15_000, splitFor: [2000, 20_000] },
  rewinds: { rewindEvery: 4000 },
  'reload while saving': { reloadAfterAnswer: 0.05 },
  forger: { forgeEvery: 1500 },
  everything: {
    loss: 0.15,
    dup: 0.1,
    delay: [5, 600],
    reloadEvery: 8000,
    wipeEvery: 40_000,
    splitEvery: 20_000,
    splitFor: [2000, 15_000],
    rewindEvery: 6000,
    reloadAfterAnswer: 0.02,
    forgeEvery: 5000,
  },
};

export const faults = (name: string): Faults => ({ ...CALM, ...SCENARIOS[name] });
