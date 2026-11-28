// Profile the simulator's watch mode in headless Chromium over CDP: the same games every run (a seeded
// Math.random), then frame times, Long Animation Frames (script vs style/layout vs render), Chrome's
// own counters (style recalcs, layouts, their time) and a CPU profile summarized by function and file.
// Compare two builds on the same game (docs/reports/2026-11-28-table-performance.md):
//   scripts/web.sh build && (cd web && PORT=9911 node server.mjs &)
//   timeout 120 node scripts/page-profile.mjs http://127.0.0.1:9911/play/watch 30 out.json
// PROF_CSS='…': a stylesheet added to the page (switch a feature off, measure again).
// PROF_COUNT=1: getBoundingClientRect and getComputedStyle calls counted by caller (map them with the
// build's source maps).
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const [url, secs = '30', out = 'profile.json'] = process.argv.slice(2);
const CHROME = process.env.CHROME || '/usr/bin/chromium';
const port = 9300 + Math.floor(Math.random() * 500);
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'tcg-profile-'));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const proc = spawn(CHROME, ['--headless=new', `--remote-debugging-port=${port}`, `--user-data-dir=${dir}`, '--no-first-run', '--no-sandbox', '--window-size=1440,900', '--disable-background-timer-throttling', 'about:blank'], { stdio: 'ignore' });
let ws;
for (let i = 0; i < 60; i++) {
  try {
    const t = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((x) => x.type === 'page');
    ws = new WebSocket(t.webSocketDebuggerUrl);
    await new Promise((a, b) => ((ws.onopen = a), (ws.onerror = b)));
    break;
  } catch {
    await sleep(200);
  }
}
let nid = 0;
const wait = new Map();
ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  if (d.id) (wait.get(d.id)?.(d), wait.delete(d.id));
};
const cmd = (method, params = {}) => new Promise((r) => { const id = ++nid; wait.set(id, r); ws.send(JSON.stringify({ id, method, params })); });
const ev = async (x) => (await cmd('Runtime.evaluate', { expression: x, awaitPromise: true, returnByValue: true })).result?.result?.value;

// The same games every run: Math.random seeded; frames and long animation frames recorded from the start.
const SEED = `(() => {
  let s = 12345; Math.random = () => ((s = (s * 1103515245 + 12345) % 2147483648) / 2147483648);
  window.__frames = []; let last = 0;
  const tick = (t) => { if (last) window.__frames.push(t - last); last = t; requestAnimationFrame(tick); }; requestAnimationFrame(tick);
  window.__loaf = [];
  try { new PerformanceObserver((l) => { for (const e of l.getEntries()) window.__loaf.push({ d: e.duration, block: e.blockingDuration, render: e.renderStart ? e.startTime + e.duration - e.renderStart : 0, style: e.styleAndLayoutStart ? e.startTime + e.duration - e.styleAndLayoutStart : 0, script: e.scripts.reduce((n, x) => n + x.duration, 0), top: e.scripts.map((x) => [x.duration, (x.sourceFunctionName || x.invoker || '?') + ' ' + (x.sourceURL || '').split('/').pop() + ':' + x.sourceCharPosition]).sort((a, b) => b[0] - a[0]).slice(0, 2) }); }).observe({ type: 'long-animation-frame', buffered: true }); } catch {}
})()`;
await cmd('Page.enable');
await cmd('Page.addScriptToEvaluateOnNewDocument', { source: SEED });
// PROF_COUNT: count getBoundingClientRect and getComputedStyle calls by caller (the first frame outside the wrapper).
if (process.env.PROF_COUNT)
  await cmd('Page.addScriptToEvaluateOnNewDocument', {
    source: `(() => { window.__calls = new Map();
      const wrap = (o, k) => { const f = o[k]; o[k] = function (...a) { const at = (new Error().stack.split('\\n')[2] || '').trim(); const key = k + ' ' + at; window.__calls.set(key, (window.__calls.get(key) || 0) + 1); return f.apply(this, a); }; };
      wrap(Element.prototype, 'getBoundingClientRect'); wrap(window, 'getComputedStyle'); })()`,
  });
// PROF_CSS: a stylesheet added to the page (an experiment: switch a feature off and measure again).
if (process.env.PROF_CSS)
  await cmd('Page.addScriptToEvaluateOnNewDocument', {
    source: `addEventListener('DOMContentLoaded', () => { const s = document.createElement('style'); s.textContent = ${JSON.stringify(process.env.PROF_CSS)}; document.head.append(s); });`,
  });
await cmd('Performance.enable');
await cmd('Page.navigate', { url });
for (let i = 0; i < 120; i++) { if (await ev('!!(window.tcg && window.tcg.game && window.tcg.game.state && window.tcg.game.watch)')) break; await sleep(250); }
await sleep(2000);
await ev('window.__frames = []; window.__loaf = []; if (window.__calls) window.__calls.clear(); 0');
const m0 = Object.fromEntries((await cmd('Performance.getMetrics')).result.metrics.map((m) => [m.name, m.value]));
await cmd('Profiler.enable');
await cmd('Profiler.setSamplingInterval', { interval: 250 });
await cmd('Profiler.start');
await sleep(Number(secs) * 1000);
const prof = (await cmd('Profiler.stop')).result.profile;
const m1 = Object.fromEntries((await cmd('Performance.getMetrics')).result.metrics.map((m) => [m.name, m.value]));
const page = await ev(`({ frames: window.__frames, loaf: window.__loaf, turn: tcg.game.state?.turn, games: tcg.game.watch?.games, calls: window.__calls ? [...window.__calls].sort((a, b) => b[1] - a[1]).slice(0, 15) : null })`);
proc.kill();

// Self time by function and by file, from the samples.
const byId = new Map(prof.nodes.map((n) => [n.id, n]));
const self = new Map();
const dt = prof.timeDeltas;
prof.samples.forEach((id, i) => self.set(id, (self.get(id) ?? 0) + (dt[i + 1] ?? 0) / 1000));
const fn = new Map(), file = new Map();
for (const [id, ms] of self) {
  const c = byId.get(id).callFrame;
  const f = (c.url || '').split('/').pop().replace(/\?.*$/, '') || `(${c.functionName || 'native'})`;
  const k = `${c.functionName || '(anonymous)'} ${f}:${c.lineNumber + 1}`;
  fn.set(k, (fn.get(k) ?? 0) + ms);
  file.set(f, (file.get(f) ?? 0) + ms);
}
const top = (m, n) => [...m].sort((a, b) => b[1] - a[1]).slice(0, n).map(([k, v]) => [k, Math.round(v)]);
const f = page.frames.slice().sort((a, b) => a - b);
const q = (p) => Math.round(f[Math.floor((f.length - 1) * p)] * 10) / 10;
const sum = (k) => Math.round(page.loaf.reduce((n, e) => n + e[k], 0));
const d = (k) => Math.round((m1[k] - m0[k]) * (k.endsWith('Duration') ? 1000 : 1));
const report = {
  url, secs: Number(secs), turn: page.turn, games: page.games,
  frames: { count: f.length, p50: q(0.5), p95: q(0.95), p99: q(0.99), over50ms: f.filter((x) => x > 50).length, over100ms: f.filter((x) => x > 100).length },
  longAnimationFrames: { count: page.loaf.length, totalMs: sum('d'), blockingMs: sum('block'), scriptMs: sum('script'), styleLayoutMs: sum('style'), renderMs: sum('render'), worst: page.loaf.sort((a, b) => b.d - a.d).slice(0, 5).map((e) => ({ ms: Math.round(e.d), script: Math.round(e.script), styleLayout: Math.round(e.style), top: e.top })) },
  chrome: { RecalcStyleCount: d('RecalcStyleCount'), RecalcStyleMs: d('RecalcStyleDuration'), LayoutCount: d('LayoutCount'), LayoutMs: d('LayoutDuration'), ScriptMs: d('ScriptDuration'), TaskMs: d('TaskDuration') },
  calls: page.calls,
  cpuTopFunctions: top(fn, 25),
  cpuByFile: top(file, 15),
};
fs.writeFileSync(out, JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await sleep(1000);
try {
  fs.rmSync(dir, { recursive: true, force: true, maxRetries: 5 });
} catch {
  // Chromium still closing: left for the scratchpad's cleanup.
}
process.exit(0);
