#!/usr/bin/env node
// Audits the decisions the simulator page has to show: plays random games through the wasm
// session (the same JSON the page gets) and checks each pending decision:
//   - every option naming a card points at something the page can show (a permanent, a spell, a
//     visible card in hand, a player) or at a card listed in `pending.cards` (the picker);
//   - no placeholder labels ("Mode 2", "Way 1", "Pay cost part 1") or bare "Choose" prompts;
//   - long lists (more than 24 options) are reported: they need a search box, not buttons.
// It also prints every distinct prompt with a sample of its options, to read for sanity.
//
//   node scripts/choice-audit.mjs [GAMES] [DECISIONS_PER_GAME]
// Needs web/src/lib/assets/tcg_play.wasm and pool.bundle (scripts/web.sh builds them).
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const games = +(process.argv[2] ?? 120);
const perGame = +(process.argv[3] ?? 600);
const wasm = (await WebAssembly.instantiate(readFileSync(join(root, 'web/src/lib/assets/tcg_play.wasm')), {})).instance.exports;
const enc = new TextEncoder();
const dec = new TextDecoder();
const call = (text) => {
  const bytes = enc.encode(text);
  const ptr = wasm.alloc(bytes.length);
  new Uint8Array(wasm.memory.buffer, ptr, bytes.length).set(bytes);
  const out = wasm.call(ptr, bytes.length);
  wasm.dealloc(ptr, bytes.length);
  const len = new DataView(wasm.memory.buffer).getUint32(out, true);
  return JSON.parse(dec.decode(new Uint8Array(wasm.memory.buffer, out + 4, len)));
};
const init = call('init\n' + readFileSync(join(root, 'web/src/lib/assets/pool.bundle'), 'utf8'));
if (init.error) throw new Error(init.error);

const PLACEHOLDER = /^(Mode \d+|Way \d+|Alternative \d+|Pay cost part \d+|ability \d+)$/;
const problems = new Map(); // message -> count
const prompts = new Map(); // kind (numbers stripped) -> sample labels
const note = (m) => problems.set(m, (problems.get(m) ?? 0) + 1);
let decisions = 0;

for (let gi = 0; gi < games; gi++) {
  const d0 = call(`random-deck ${gi * 2 + 1}`).deck;
  const d1 = call(`random-deck ${gi * 2 + 2}`).deck;
  let s = call(`new ${gi + 1}\n${d0}\n---\n${d1}`);
  if (s.error) throw new Error(s.error);
  for (let k = 0; k < perGame && s.pending; k++) {
    s = call('state all');
    const p = s.pending;
    decisions++;
    const shown = new Set([
      ...s.battlefield.map((o) => o.id),
      ...s.stack.map((o) => o.id),
      ...s.players.flatMap((pl) => pl.hand.filter((o) => o.name).map((o) => o.id)),
      'p0',
      'p1',
    ]);
    const picker = new Set((p.cards ?? []).map((c) => c.id));
    const key = p.kind.replace(/\d+/g, 'N');
    if (!prompts.has(key)) prompts.set(key, { type: p.type, labels: new Set() });
    const entry = prompts.get(key);
    for (const o of p.options) {
      if (entry.labels.size < 6) entry.labels.add(o.label);
      if (o.obj && !shown.has(o.obj) && !picker.has(o.obj)) note(`not shown: "${p.kind}" → ${o.label} (${o.cat})`);
      if (PLACEHOLDER.test(o.label)) note(`placeholder label: "${p.kind}" → ${o.label}`);
    }
    for (const c of p.cards ?? []) if (!c.img && !c.text) note(`picker card without image or text: ${c.name}`);
    if (/^(Choose|You may|Choose for the cost)( \(\d+ left\))?$/.test(p.kind)) note(`prompt without its source: "${p.kind}"`);
    // Long lists of plain buttons need the page's search box (it shows one past 12 choices);
    // priority lists are mostly cards on the board, so they don't count.
    if (p.type !== 'priority' && p.options.filter((o) => !o.obj).length > 24) note(`long list, searched in the page (${p.options.length} options): "${p.kind}"`);
    s = call('agent 1');
  }
}

console.log(`${games} games, ${decisions} decisions\n`);
console.log('PROBLEMS' + (problems.size ? '' : ': none'));
for (const [m, n] of [...problems].sort((a, b) => b[1] - a[1])) console.log(`  ${String(n).padStart(5)}  ${m}`);
console.log('\nPROMPTS (kind, type: sample options)');
for (const [k, v] of [...prompts].sort()) console.log(`  ${k}  [${v.type}]: ${[...v.labels].join(' | ').slice(0, 220)}`);
