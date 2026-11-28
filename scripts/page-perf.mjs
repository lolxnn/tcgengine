// The page's performance against a baseline (scripts/check.sh page; the commit tier when web/ changed):
// the built page served as in production (web/server.mjs, on web/build), two runs of the seeded watch
// game (scripts/page-profile.mjs), the better value of each measure kept (noise only ever makes a run
// worse), compared with scripts/page-baseline.txt. What it gates is what the table's regression showed
// (docs/reports/2026-11-28-table-performance.md): frames over 50 ms, style recalculation and layout time.
//   node scripts/page-perf.mjs [--save]      (needs web/build: scripts/web.sh build)
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const ROOT = path.resolve(import.meta.dirname, '..');
const BASE = path.join(ROOT, 'scripts/page-baseline.txt');
const SECS = 20;
const PORT = 9920 + Math.floor(Math.random() * 50);
const save = process.argv.includes('--save');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// A measure, how to read it from a profile, and how much worse than the baseline still passes. Two runs
// of the same page differ by about 2% (it runs last in the commit tier, the machine otherwise idle), so a
// regression is a fifth over the baseline and past a small absolute margin: the grid regions put back
// (one of the table's three causes) measure 38% over, and are caught.
const MEASURES = {
  framesOver50ms: { read: (r) => r.frames.over50ms, fails: (v, b) => v > b + 5 },
  styleMs: { read: (r) => r.chrome.RecalcStyleMs, fails: (v, b) => v > b * 1.2 + 250 },
  layoutMs: { read: (r) => r.chrome.LayoutMs, fails: (v, b) => v > b * 1.2 + 100 },
};

if (!fs.existsSync(path.join(ROOT, 'web/build/handler.js'))) {
  console.error('no web/build: scripts/web.sh build first');
  process.exit(2);
}
const server = spawn(process.execPath, [path.join(ROOT, 'web/server.mjs')], {
  env: { ...process.env, PORT: String(PORT), HOST: '127.0.0.1', NET_LOG_DIR: '', TURN_URLS: '' },
  stdio: 'ignore',
});
let up = false;
for (let i = 0; i < 100 && !up; i++) {
  try {
    up = (await fetch(`http://127.0.0.1:${PORT}/healthz`)).ok;
  } catch {
    await sleep(100);
  }
}
if (!up) {
  server.kill();
  console.error('the page server did not start');
  process.exit(2);
}

const best = {};
try {
  for (let run = 1; run <= 2; run++) {
    const out = path.join(os.tmpdir(), `tcg-page-perf-${process.pid}-${run}.json`);
    const r = spawnSync(process.execPath, [path.join(ROOT, 'scripts/page-profile.mjs'), `http://127.0.0.1:${PORT}/play/watch`, String(SECS), out], {
      stdio: 'ignore',
      timeout: (SECS + 60) * 1000,
    });
    if (r.status !== 0 || !fs.existsSync(out)) throw new Error(`profile run ${run} failed (${r.status ?? r.signal})`);
    const report = JSON.parse(fs.readFileSync(out, 'utf8'));
    fs.rmSync(out, { force: true });
    for (const [k, m] of Object.entries(MEASURES)) best[k] = Math.min(best[k] ?? Infinity, m.read(report));
  }
} finally {
  server.kill();
}

const line = Object.entries(best).map(([k, v]) => `${k} ${v}`).join('  ');
if (save || !fs.existsSync(BASE)) {
  // Comment lines (#) are kept: the history of baselines and the machines they were taken on.
  const notes = fs.existsSync(BASE) ? fs.readFileSync(BASE, 'utf8').split('\n').filter((l) => l.startsWith('#')) : [];
  fs.writeFileSync(BASE, [...notes, ...Object.entries(best).map(([k, v]) => `${k} ${v}`)].join('\n') + '\n');
  console.log(`  page: ${line} (saved as the baseline)`);
  process.exit(0);
}
const base = Object.fromEntries(
  fs.readFileSync(BASE, 'utf8').split('\n').filter((l) => l && !l.startsWith('#')).map((l) => l.split(/\s+/)).map(([k, v]) => [k, Number(v)]),
);
const worse = Object.entries(MEASURES).filter(([k, m]) => k in base && m.fails(best[k], base[k]));
console.log(`  page: ${line}`);
console.log(`  baseline: ${Object.entries(base).map(([k, v]) => `${k} ${v}`).join('  ')}`);
if (worse.length) {
  console.log(`  REGRESSION: ${worse.map(([k]) => `${k} ${best[k]} (baseline ${base[k]})`).join(', ')}`);
  console.log('  (profile it: node scripts/page-profile.mjs; if intended: scripts/check.sh page --save)');
  process.exit(1);
}
