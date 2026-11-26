<script lang="ts">
  // Combat damage animations (lib/combat.ts) on a mock table: each scenario a board (two players or
  // more), its attackers and its combat damage steps (two with first strike), played with the real
  // `blows` and `strike`; and every timing and motion value of a blow, tuned live. Tuned values are
  // kept in this browser and apply to games on the dev server too; "Copy as code" gives the block
  // to paste into lib/combat.ts. Development only (a built server answers 404: hooks.server.ts); its
  // labels are English.
  import Button from '#lib/kit/Button.svelte';
  import Checkbox from '#lib/kit/Checkbox.svelte';
  import Select from '#lib/kit/Select.svelte';
  import { blows, saveTune, strike, tune, TUNE_DEFAULTS, type Tune } from '../../../lib/combat';
  import { makeFx } from '../../../lib/fx';
  import { settings } from '../../../lib/settings.svelte';
  import type { State } from '../../../lib/types';

  const IMG: Record<string, string> = {
    'Colossal Dreadmaw': 'https://cards.scryfall.io/normal/front/b/e/bee08d2f-e875-473c-adc6-8dc286792ab5.jpg?1783908649',
    'Craw Wurm': 'https://cards.scryfall.io/normal/front/3/8/3875f73d-6108-488b-bd34-4cf2c23ce6b3.jpg?1783942364',
    'Grizzly Bears': 'https://cards.scryfall.io/normal/front/4/0/409f9b88-f03e-40b6-9883-68c14c37c0de.jpg?1783943001',
    'Hill Giant': 'https://cards.scryfall.io/normal/front/1/4/14c2be6a-9ca6-4d3a-8dd0-db4ea40799f8.jpg?1783943018',
    'Llanowar Elves': 'https://cards.scryfall.io/normal/front/0/1/01c6f877-6b00-4d57-8a88-36cd3b16edbc.jpg?1783941058',
    'Serra Angel': 'https://cards.scryfall.io/normal/front/3/c/3c31fb9d-ec0d-4555-814d-62642d52c710.jpg?1783941100',
    'Wall of Stone': 'https://cards.scryfall.io/normal/front/7/1/718da336-ad97-41a6-86bd-4f124e2cc716.jpg?1783944691',
    'Typhoid Rats': 'https://cards.scryfall.io/normal/front/4/4/4490ce65-c73a-4809-abd1-ccc3175bd2a4.jpg?1783940948',
    'White Knight': 'https://cards.scryfall.io/normal/front/6/6/660f69ef-c04f-4f53-80e6-8190549ab12a.jpg?1783941349',
    'Shivan Dragon': 'https://cards.scryfall.io/normal/front/7/0/702c4781-670b-49ae-b511-90ed119841b0.jpg?1787562519',
    'Giant Spider': 'https://cards.scryfall.io/normal/front/4/6/460133e5-00f1-47e2-91fe-c36802ef16a8.jpg?1783941059',
    'Savannah Lions': 'https://cards.scryfall.io/normal/front/9/c/9c9ac1bc-cdf3-4fa6-8319-a7ea164e9e47.jpg?1783909083',
    'Air Elemental': 'https://cards.scryfall.io/normal/front/8/1/81ac7bdf-a722-4bed-b480-a1c2f80c5d64.jpg?1783908780',
    'Goblin Piker': 'https://cards.scryfall.io/normal/front/0/8/083ec3e7-950c-4e9d-aba5-02ed13d723f0.jpg?1783941070',
    'Gray Ogre': 'https://cards.scryfall.io/normal/front/1/1/11bf2cc0-799f-4eb8-b338-ed7543f469e7.jpg?1783947828',
    'Siege Mastodon': 'https://cards.scryfall.io/normal/front/3/9/39c340a3-0118-48d3-99ab-f4a0e7099325.jpg?1783941098',
    'Wall of Wood': 'https://cards.scryfall.io/normal/front/1/8/1864e25e-f940-47e5-9439-ab721049c690.jpg?1783942988',
  };

  type Hit = [string, string, number];
  interface Scenario {
    name: string;
    note: string;
    /** Players, you first (seat 0, below); the others across the top. */
    seats: number;
    /** id: [seat, card name]. An id never starts with "p" (that is a player: "p0"). */
    cards: Record<string, [number, string]>;
    attackers: string[];
    /** Combat damage steps (510; two with first strike, 510.4): the hits, and who died of them. */
    steps: { hits: Hit[]; dead: string[] }[];
  }

  const SCENARIOS: Scenario[] = [
    {
      name: 'Yours, unblocked',
      note: 'Hill Giant hits Player 2 for 3.',
      seats: 2,
      cards: { g: [0, 'Hill Giant'], e: [0, 'Llanowar Elves'], b: [1, 'Grizzly Bears'], w: [1, 'Craw Wurm'] },
      attackers: ['g'],
      steps: [{ hits: [['g', 'p1', 3]], dead: [] }],
    },
    {
      name: "The opponent's, unblocked",
      note: 'Craw Wurm hits you for 6.',
      seats: 2,
      cards: { g: [0, 'Hill Giant'], e: [0, 'Llanowar Elves'], b: [1, 'Grizzly Bears'], w: [1, 'Craw Wurm'] },
      attackers: ['w'],
      steps: [{ hits: [['w', 'p0', 6]], dead: [] }],
    },
    {
      name: 'Blocked: the blocker dies',
      note: 'Hill Giant blocked by Grizzly Bears: 3 to the Bears (they die), 2 back.',
      seats: 2,
      cards: { g: [0, 'Hill Giant'], b: [1, 'Grizzly Bears'], s: [1, 'Serra Angel'] },
      attackers: ['g'],
      steps: [{ hits: [['g', 'b', 3], ['b', 'g', 2]], dead: ['b'] }],
    },
    {
      name: 'Blocked: both die',
      note: 'Grizzly Bears blocked by Gray Ogre: 2 each, both die.',
      seats: 2,
      cards: { b: [0, 'Grizzly Bears'], o: [1, 'Gray Ogre'] },
      attackers: ['b'],
      steps: [{ hits: [['b', 'o', 2], ['o', 'b', 2]], dead: ['b', 'o'] }],
    },
    {
      name: 'Blocked: the attacker dies',
      note: 'Hill Giant blocked by Siege Mastodon (3/5): 3 to the Mastodon (it lives), 3 back (the Giant dies).',
      seats: 2,
      cards: { g: [0, 'Hill Giant'], m: [1, 'Siege Mastodon'] },
      attackers: ['g'],
      steps: [{ hits: [['g', 'm', 3], ['m', 'g', 3]], dead: ['g'] }],
    },
    {
      name: 'Chump block',
      note: 'Colossal Dreadmaw blocked by Llanowar Elves: 6 to the Elves (they die), 1 back.',
      seats: 2,
      cards: { d: [0, 'Colossal Dreadmaw'], e: [1, 'Llanowar Elves'], s: [1, 'Serra Angel'] },
      attackers: ['d'],
      steps: [{ hits: [['d', 'e', 6], ['e', 'd', 1]], dead: ['e'] }],
    },
    {
      name: 'Blocked by a wall',
      note: 'Hill Giant blocked by Wall of Stone (0/8): 3 to the Wall, which lives and deals nothing.',
      seats: 2,
      cards: { g: [0, 'Hill Giant'], w: [1, 'Wall of Stone'] },
      attackers: ['g'],
      steps: [{ hits: [['g', 'w', 3]], dead: [] }],
    },
    {
      name: 'Trample over the blocker',
      note: 'Colossal Dreadmaw blocked by Grizzly Bears: 2 to the Bears (lethal, 702.19b), 4 tramples over to Player 2; 2 back.',
      seats: 2,
      cards: { d: [0, 'Colossal Dreadmaw'], g: [0, 'Hill Giant'], b: [1, 'Grizzly Bears'], s: [1, 'Serra Angel'] },
      attackers: ['d'],
      steps: [{ hits: [['d', 'b', 2], ['d', 'p1', 4], ['b', 'd', 2]], dead: ['b'] }],
    },
    {
      name: 'Trample, not enough to get through',
      note: 'Colossal Dreadmaw blocked by Craw Wurm and Serra Angel: all 6 to the blockers, nothing to the player; 10 back, it dies.',
      seats: 2,
      cards: { d: [0, 'Colossal Dreadmaw'], w: [1, 'Craw Wurm'], s: [1, 'Serra Angel'] },
      attackers: ['d'],
      steps: [{ hits: [['d', 'w', 4], ['d', 's', 2], ['w', 'd', 6], ['s', 'd', 4]], dead: ['w', 'd'] }],
    },
    {
      name: "The opponent's trample over yours",
      note: 'Craw Wurm (with trample) blocked by Llanowar Elves: 1 to the Elves, 5 to you; 1 back.',
      seats: 2,
      cards: { e: [0, 'Llanowar Elves'], g: [0, 'Hill Giant'], w: [1, 'Craw Wurm'] },
      attackers: ['w'],
      steps: [{ hits: [['w', 'e', 1], ['w', 'p0', 5], ['e', 'w', 1]], dead: ['e'] }],
    },
    {
      name: 'Double block, everyone dies',
      note: 'Hill Giant blocked by Grizzly Bears and Llanowar Elves: 2 and 1 to them (both die), 3 back (it dies).',
      seats: 2,
      cards: { g: [0, 'Hill Giant'], b: [1, 'Grizzly Bears'], e: [1, 'Llanowar Elves'] },
      attackers: ['g'],
      steps: [{ hits: [['g', 'b', 2], ['g', 'e', 1], ['b', 'g', 2], ['e', 'g', 1]], dead: ['b', 'e', 'g'] }],
    },
    {
      name: 'Deathtouch',
      note: 'Craw Wurm blocked by Typhoid Rats: 6 to the Rats, 1 back, and the Wurm dies of deathtouch (702.2).',
      seats: 2,
      cards: { r: [0, 'Typhoid Rats'], w: [1, 'Craw Wurm'] },
      attackers: ['w'],
      steps: [{ hits: [['w', 'r', 6], ['r', 'w', 1]], dead: ['r', 'w'] }],
    },
    {
      name: 'First strike: two damage steps',
      note: 'White Knight (first strike) blocked by Hill Giant: 2 in the first-strike step (510.4; the Giant lives), then the Giant deals 3 (the Knight dies).',
      seats: 2,
      cards: { k: [0, 'White Knight'], g: [1, 'Hill Giant'] },
      attackers: ['k'],
      steps: [
        { hits: [['k', 'g', 2]], dead: [] },
        { hits: [['g', 'k', 3]], dead: ['k'] },
      ],
    },
    {
      name: 'First strike kills first',
      note: 'White Knight (first strike) blocked by Grizzly Bears: 2 in the first-strike step, the Bears die before they deal damage.',
      seats: 2,
      cards: { k: [0, 'White Knight'], b: [1, 'Grizzly Bears'] },
      attackers: ['k'],
      steps: [{ hits: [['k', 'b', 2]], dead: ['b'] }],
    },
    {
      name: 'Alpha strike',
      note: 'Four attackers: Dreadmaw and Lions unblocked (6 and 2), Hill Giant blocked by Bears (they die), Elves blocked by Wall of Wood (nothing dies).',
      seats: 2,
      cards: {
        d: [0, 'Colossal Dreadmaw'],
        g: [0, 'Hill Giant'],
        e: [0, 'Llanowar Elves'],
        l: [0, 'Savannah Lions'],
        b: [1, 'Grizzly Bears'],
        w: [1, 'Wall of Wood'],
        s: [1, 'Serra Angel'],
      },
      attackers: ['d', 'g', 'e', 'l'],
      steps: [
        {
          hits: [['d', 'p1', 6], ['g', 'b', 3], ['e', 'w', 1], ['l', 'p1', 2], ['b', 'g', 2]],
          dead: ['b'],
        },
      ],
    },
    {
      name: "The opponent's alpha strike",
      note: 'Craw Wurm, Air Elemental and Goblin Piker attack you: you block the Piker with Siege Mastodon (it dies), the rest hit you for 10.',
      seats: 2,
      cards: { m: [0, 'Siege Mastodon'], e: [0, 'Llanowar Elves'], w: [1, 'Craw Wurm'], a: [1, 'Air Elemental'], gp: [1, 'Goblin Piker'] },
      attackers: ['w', 'a', 'gp'],
      steps: [{ hits: [['w', 'p0', 6], ['a', 'p0', 4], ['gp', 'm', 2], ['m', 'gp', 3]], dead: ['gp'] }],
    },
    {
      name: 'Four players: one attacker each',
      note: 'You attack three opponents: Shivan Dragon hits Player 2 for 5, Hill Giant is blocked by Giant Spider (2/4, nobody dies), Savannah Lions hit Player 4 for 2.',
      seats: 4,
      cards: {
        d: [0, 'Shivan Dragon'],
        g: [0, 'Hill Giant'],
        l: [0, 'Savannah Lions'],
        b: [1, 'Grizzly Bears'],
        sp: [2, 'Giant Spider'],
        w: [3, 'Wall of Wood'],
        o: [3, 'Gray Ogre'],
      },
      attackers: ['d', 'g', 'l'],
      steps: [{ hits: [['d', 'p1', 5], ['g', 'sp', 3], ['sp', 'g', 2], ['l', 'p3', 2]], dead: [] }],
    },
    {
      name: 'Four players: attacked by one',
      note: "Player 3's Craw Wurm and Air Elemental attack you; you chump the Wurm with Llanowar Elves, the Elemental hits you for 4.",
      seats: 4,
      cards: { e: [0, 'Llanowar Elves'], g: [0, 'Hill Giant'], b: [1, 'Grizzly Bears'], w: [2, 'Craw Wurm'], a: [2, 'Air Elemental'], s: [3, 'Serra Angel'] },
      attackers: ['w', 'a'],
      steps: [{ hits: [['w', 'e', 6], ['a', 'p0', 4], ['e', 'w', 1]], dead: ['e'] }],
    },
  ];

  // The tuning panel: each value's range and step.
  const RANGES: Record<keyof Tune, [number, number, number]> = {
    windup: [0, 600, 10],
    charge: [80, 1200, 10],
    hold: [0, 400, 10],
    next: [80, 1500, 10],
    resolve: [0, 2000, 10],
    back: [80, 1500, 10],
    loop: [200, 4000, 20],
    stagger: [0, 800, 10],
    windupBack: [0, 0.6, 0.01],
    bow: [0, 0.6, 0.01],
    lift: [0, 0.4, 0.01],
    loopLift: [0, 1, 0.01],
    loopOut: [0, 0.8, 0.01],
    squash: [0, 0.5, 0.01],
    stretch: [0, 0.5, 0.01],
    bounce: [0, 5, 0.1],
    shake: [0, 30, 1],
    recoil: [0, 60, 1],
    sparks: [0, 24, 1],
  };
  const KEYS = Object.keys(TUNE_DEFAULTS) as (keyof Tune)[];
  const SPEEDS: [string, string][] = [['1', 'Normal'], ['0.5', 'Half'], ['0.25', 'Quarter'], ['0.1', 'A tenth']];

  let values = $state<Tune>({ ...tune });
  let current = $state(0);
  let tapped = $state(true);
  let running = $state(false);
  let copied = $state('');
  let lives = $state<number[]>([]);
  let gone = $state<string[]>([]);
  let board: HTMLElement;

  const sc = $derived(SCENARIOS[current]);
  const cards = $derived(Object.entries(sc.cards).map(([id, [seat, name]], i) => ({ id, key: String(i + 1), seat, name, img: IMG[name] })));
  const opponents = $derived(Array.from({ length: sc.seats - 1 }, (_, i) => i + 1));

  function set(k: keyof Tune, v: number) {
    values[k] = v;
    tune[k] = v;
    saveTune();
  }
  function reset() {
    for (const k of KEYS) set(k, TUNE_DEFAULTS[k]);
  }
  async function copy() {
    const changed = KEYS.filter((k) => values[k] !== TUNE_DEFAULTS[k]);
    const text = `export const TUNE_DEFAULTS = {\n${KEYS.map((k) => `  ${k}: ${values[k]},`).join('\n')}\n};`;
    try {
      await navigator.clipboard.writeText(text);
      copied = changed.length ? `Copied (${changed.length} changed: ${changed.join(', ')})` : 'Copied (all defaults)';
    } catch {
      copied = text;
    }
  }

  const fx = makeFx(() => settings.animSpeed);
  const frame = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));

  async function play(i = current) {
    current = i;
    running = true;
    gone = [];
    lives = Array.from({ length: SCENARIOS[i].seats }, () => 20);
    await frame();
    for (const step of SCENARIOS[i].steps) {
      await frame();
      await playStep(step);
      gone = [...gone, ...step.dead];
    }
    running = false;
  }

  async function playStep(step: Scenario['steps'][number]) {
    const speed = settings.animSpeed;
    // Where the cards are before the damage, as the table's snapshot has them.
    const was = new Map<string, { r: DOMRect; html: string; tapped: boolean }>();
    for (const el of board.querySelectorAll<HTMLElement>('[data-key]'))
      was.set(el.dataset.key!, { r: el.getBoundingClientRect(), html: el.outerHTML, tapped: el.classList.contains('tapped') });
    // The dead leave the board now (the next state has them gone); kept hidden for the step.
    const hidden: [HTMLElement, string, string][] = [];
    for (const id of step.dead) {
      const el = board.querySelector<HTMLElement>(`[data-id="${id}"]`);
      if (!el) continue;
      hidden.push([el, el.dataset.key!, id]);
      el.removeAttribute('data-key');
      el.removeAttribute('data-id');
      el.style.visibility = 'hidden';
    }
    const live = cards.filter((o) => !gone.includes(o.id));
    const before = { battlefield: live.map((o) => ({ id: o.id, key: o.key, attacking: sc.attackers.includes(o.id) })) } as unknown as State;
    const after = { hits: step.hits, battlefield: live.filter((o) => !step.dead.includes(o.id)).map((o) => ({ id: o.id, key: o.key })) } as unknown as State;
    const list = blows(before, after);
    strike(document, list, was, before, (ms) => ms / speed, (at, text) => fx.float(at, text, 'dmg'));
    for (const b of list) if (b.target.startsWith('p')) setTimeout(() => (lives[+b.target.slice(1)] -= b.amount), b.at / speed);
    // Wait for every flight and dissolve to finish.
    await frame();
    const anims = [...document.querySelectorAll('.ghost')].flatMap((g) => g.getAnimations());
    await Promise.all(anims.map((a) => a.finished.catch(() => undefined)));
    await new Promise((r) => setTimeout(r, 250));
    for (const [el, key, id] of hidden) {
      el.dataset.key = key;
      el.dataset.id = id;
      el.style.visibility = '';
    }
  }

  function keydown(e: KeyboardEvent) {
    if (e.key === 'r' && !running && !(e.target instanceof HTMLInputElement)) play();
  }
</script>

<svelte:head><title>Blows · dev</title></svelte:head>
<svelte:window onkeydown={keydown} />

<main>
  <aside class="side">
    <h1>Combat damage</h1>
    <p class="muted">lib/combat.ts on a mock table. R replays.</p>
    <div class="row">
      <label class="row">Speed <Select value={String(settings.animSpeed)} onchange={(e) => (settings.animSpeed = +e.currentTarget.value)} options={SPEEDS} /></label>
      <Checkbox bind:checked={tapped} label="Attackers tapped" />
    </div>
    <div class="cases">
      {#each SCENARIOS as s, i (s.name)}
        <Button size="s" variant={current === i ? 'primary' : 'secondary'} disabled={running} onclick={() => play(i)}>{s.name}</Button>
      {/each}
    </div>
    <p class="muted note">{sc.note}</p>
  </aside>

  <section class="table" data-board bind:this={board}>
    <div class="opps" style:grid-template-columns="repeat({opponents.length}, minmax(0, 1fr))">
      {#each opponents as seat (seat)}
        {@render pane(seat)}
      {/each}
    </div>
    {@render pane(0)}
  </section>

  <aside class="tune">
    <h2>Tuning</h2>
    {#each KEYS as k (k)}
      {@const [min, max, step] = RANGES[k]}
      <label class="knob" class:changed={values[k] !== TUNE_DEFAULTS[k]}>
        <span>{k}</span>
        <input type="range" {min} {max} {step} value={values[k]} oninput={(e) => set(k, +e.currentTarget.value)} />
        <input class="num" type="number" {min} {max} {step} value={values[k]} onchange={(e) => set(k, +e.currentTarget.value)} />
      </label>
    {/each}
    <div class="row">
      <Button size="s" onclick={reset}>Reset</Button>
      <Button size="s" variant="primary" onclick={copy}>Copy as code</Button>
    </div>
    {#if copied}<p class="muted note">{copied}</p>{/if}
  </aside>
</main>

{#snippet pane(seat: number)}
  <div class="pane" class:me={seat === 0}>
    <header>
      <span>Player {seat + 1}</span>
      <span class="life" data-life={seat} data-id="p{seat}">{lives[seat] ?? 20}</span>
    </header>
    <div class="cards">
      {#each cards.filter((o) => o.seat === seat && !gone.includes(o.id)) as o (o.id)}
        <div class="card" class:tapped={tapped && sc.attackers.includes(o.id)} data-id={o.id} data-key={o.key} title={o.name}>
          <img src={o.img} alt={o.name} draggable="false" />
        </div>
      {/each}
    </div>
  </div>
{/snippet}

<style>
  main {
    display: grid;
    grid-template-columns: 260px 1fr 280px;
    height: 100dvh;
    background: var(--surface-0);
    color: var(--text);
  }
  .side,
  .tune {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-3);
    background: var(--surface-1);
    overflow-y: auto;
    scrollbar-width: thin;
  }
  .side {
    border-right: 1px solid var(--line);
  }
  .tune {
    border-left: 1px solid var(--line);
  }
  h1,
  h2 {
    margin: 0;
    font-size: var(--fs-l);
  }
  .muted {
    color: var(--text-muted);
    margin: 0;
  }
  .note {
    font-size: var(--fs-s);
  }
  .cases {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .cases :global(button) {
    justify-content: flex-start;
  }
  .row {
    display: flex;
    gap: var(--sp-2);
    align-items: center;
    flex-wrap: wrap;
  }
  .knob {
    display: grid;
    grid-template-columns: 84px 1fr 64px;
    gap: 6px;
    align-items: center;
    font-size: var(--fs-s);
    color: var(--text-muted);
  }
  .knob.changed span {
    color: var(--accent);
    font-weight: 600;
  }
  .knob input[type='range'] {
    width: 100%;
    accent-color: var(--accent);
  }
  .num {
    width: 100%;
    height: 26px;
    padding: 0 4px;
    border: 1px solid var(--line);
    border-radius: 4px;
    background: var(--surface-sunken);
    color: var(--text);
    font: inherit;
  }
  .table {
    display: grid;
    grid-template-rows: 1fr 1fr;
    gap: 6px;
    min-width: 0;
  }
  .opps {
    display: grid;
    gap: 6px;
    min-height: 0;
  }
  .pane {
    container-type: size;
    display: flex;
    flex-direction: column;
    padding: 10px 12px;
    background: var(--surface-1);
    min-width: 0;
    min-height: 0;
  }
  .pane.me {
    flex-direction: column-reverse;
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    height: 36px;
    font-weight: 600;
  }
  .life {
    font-size: 28px;
    font-weight: 700;
  }
  .cards {
    flex: 1;
    display: flex;
    justify-content: center;
    align-items: center;
    gap: 14px;
  }
  .card {
    --card-w: min(120px, calc((100cqh - 70px) * 0.716), calc(100cqw / 4.6));
    --card-h: calc(var(--card-w) * 1.396);
  }
</style>
