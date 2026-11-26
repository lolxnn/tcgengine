<script lang="ts">
  // Combat damage animations (lib/combat.ts) on a mock table, one case at a time: where they are
  // looked at and tuned without waiting for a game to get there. The real `blows` and `strike` run
  // on stand-in cards and life totals with the same data attributes as the table. Development only
  // (a built server answers 404: hooks.server.ts); its labels are English.
  import Button from '#lib/kit/Button.svelte';
  import Checkbox from '#lib/kit/Checkbox.svelte';
  import Select from '#lib/kit/Select.svelte';
  import { blows, strike } from '../../../lib/combat';
  import { makeFx } from '../../../lib/fx';
  import { settings } from '../../../lib/settings.svelte';
  import type { State } from '../../../lib/types';

  const IMG = {
    dreadmaw: 'https://cards.scryfall.io/normal/front/b/e/bee08d2f-e875-473c-adc6-8dc286792ab5.jpg?1783908649',
    wurm: 'https://cards.scryfall.io/normal/front/3/8/3875f73d-6108-488b-bd34-4cf2c23ce6b3.jpg?1783942364',
    bears: 'https://cards.scryfall.io/normal/front/4/0/409f9b88-f03e-40b6-9883-68c14c37c0de.jpg?1783943001',
    giant: 'https://cards.scryfall.io/normal/front/1/4/14c2be6a-9ca6-4d3a-8dd0-db4ea40799f8.jpg?1783943018',
    elves: 'https://cards.scryfall.io/normal/front/0/1/01c6f877-6b00-4d57-8a88-36cd3b16edbc.jpg?1783941058',
    angel: 'https://cards.scryfall.io/normal/front/3/c/3c31fb9d-ec0d-4555-814d-62642d52c710.jpg?1783941100',
  };
  // Seat 1 (the opponent) across the top, seat 0 (you) below.
  const CARDS = [
    { id: 't1', key: '1', seat: 1, img: IMG.wurm, name: 'Craw Wurm 6/4' },
    { id: 't2', key: '2', seat: 1, img: IMG.bears, name: 'Grizzly Bears 2/2' },
    { id: 't3', key: '3', seat: 1, img: IMG.angel, name: 'Serra Angel 4/4' },
    { id: 'b1', key: '4', seat: 0, img: IMG.dreadmaw, name: 'Colossal Dreadmaw 6/6 trample' },
    { id: 'b2', key: '5', seat: 0, img: IMG.giant, name: 'Hill Giant 3/3' },
    { id: 'b3', key: '6', seat: 0, img: IMG.elves, name: 'Llanowar Elves 1/1' },
  ];

  type Hit = [string, string, number];
  // Each case: the combat damage events (510.2) the session would report, and who dies of them.
  const CASES: { name: string; note: string; hits: Hit[]; dead: string[]; tapped: string[] }[] = [
    { name: 'Yours, unblocked', note: 'Hill Giant hits Player 2 for 3.', hits: [['b2', 'p1', 3]], dead: [], tapped: ['b2'] },
    { name: "The opponent's, unblocked", note: 'Craw Wurm hits you for 6.', hits: [['t1', 'p0', 6]], dead: [], tapped: ['t1'] },
    {
      name: 'Yours, blocked',
      note: 'Hill Giant blocked by Grizzly Bears: 3 to the Bears (dies), 2 back.',
      hits: [['b2', 't2', 3], ['t2', 'b2', 2]],
      dead: ['t2'],
      tapped: ['b2'],
    },
    {
      name: 'Trample over the blocker',
      note: 'Colossal Dreadmaw blocked by Grizzly Bears: 2 to the Bears (lethal, 702.19b), 4 tramples over to Player 2; 2 back.',
      hits: [['b1', 't2', 2], ['b1', 'p1', 4], ['t2', 'b1', 2]],
      dead: ['t2'],
      tapped: ['b1'],
    },
    {
      name: 'Trample, not enough to get through',
      note: 'Colossal Dreadmaw blocked by Craw Wurm (toughness 4) and Serra Angel: all 6 to the blockers, nothing to the player; 10 back, it dies.',
      hits: [['b1', 't1', 4], ['b1', 't3', 2], ['t1', 'b1', 6], ['t3', 'b1', 4]],
      dead: ['t1', 'b1'],
      tapped: ['b1'],
    },
    {
      name: "The opponent's trample over yours",
      note: 'Craw Wurm (with trample) blocked by Llanowar Elves: 1 to the Elves, 5 to you; 1 back.',
      hits: [['t1', 'b3', 1], ['t1', 'p0', 5], ['b3', 't1', 1]],
      dead: ['b3'],
      tapped: ['t1'],
    },
    {
      name: 'Two attackers, one blocked',
      note: 'Hill Giant unblocked (3 to Player 2); Llanowar Elves blocked by Grizzly Bears.',
      hits: [['b2', 'p1', 3], ['b3', 't2', 1], ['t2', 'b3', 2]],
      dead: ['b3'],
      tapped: ['b2', 'b3'],
    },
  ];
  const SPEEDS: [string, string][] = [['1', 'Normal'], ['0.5', 'Half'], ['0.25', 'Quarter'], ['0.1', 'A tenth']];

  let tapped = $state(true);
  let running = $state(false);
  let current = $state(-1);
  let lives = $state([20, 20]);
  let tappedNow = $state<string[]>([]);
  let board: HTMLElement;

  const fx = makeFx(() => settings.animSpeed);

  async function play(i: number) {
    const c = CASES[i];
    current = i;
    running = true;
    lives = [20, 20];
    tappedNow = tapped ? c.tapped : [];
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    // Where the cards are before the damage, as the table's snapshot has them.
    const was = new Map<string, { r: DOMRect; html: string; tapped: boolean }>();
    for (const el of board.querySelectorAll<HTMLElement>('[data-key]'))
      was.set(el.dataset.key!, { r: el.getBoundingClientRect(), html: el.outerHTML, tapped: el.classList.contains('tapped') });
    // The dead leave the board (as the next state has them gone).
    const gone: [HTMLElement, string, string][] = [];
    for (const id of c.dead) {
      const el = board.querySelector<HTMLElement>(`[data-id="${id}"]`)!;
      gone.push([el, el.dataset.key!, id]);
      el.removeAttribute('data-key');
      el.removeAttribute('data-id');
      el.style.visibility = 'hidden';
    }
    // The attackers are the case's tapped creatures; the dead are gone after the damage.
    const before = { battlefield: CARDS.map((o) => ({ id: o.id, key: o.key, attacking: c.tapped.includes(o.id) })) } as unknown as State;
    const after = { hits: c.hits, battlefield: CARDS.filter((o) => !c.dead.includes(o.id)).map((o) => ({ id: o.id, key: o.key })) } as unknown as State;
    const list = blows(before, after);
    const speed = settings.animSpeed;
    strike(document, list, was, before, (ms) => ms / speed, (at, text) => fx.float(at, text, 'dmg'));
    // The life totals change as their blow lands.
    for (const b of list)
      if (b.target.startsWith('p')) setTimeout(() => (lives[+b.target.slice(1)] -= b.amount), b.at / speed);
    const end = Math.max(...list.map((b) => b.at)) + 2400;
    setTimeout(() => {
      for (const [el, key, id] of gone) {
        el.dataset.key = key;
        el.dataset.id = id;
        el.style.visibility = '';
      }
      running = false;
    }, end / speed);
  }
</script>

<svelte:head><title>Blows · dev</title></svelte:head>

<main>
  <aside>
    <h1>Combat damage</h1>
    <p class="muted">The real animation (lib/combat.ts) on a mock table. Seat 2 across the top, you below.</p>
    <label class="row">Speed <Select value={String(settings.animSpeed)} onchange={(e) => (settings.animSpeed = +e.currentTarget.value)} options={SPEEDS} /></label>
    <Checkbox bind:checked={tapped} label="Attackers tapped" />
    <div class="cases">
      {#each CASES as c, i (c.name)}
        <Button variant={current === i ? 'primary' : 'secondary'} disabled={running} onclick={() => play(i)}>{c.name}</Button>
      {/each}
    </div>
    {#if current >= 0}<p class="muted">{CASES[current].note}</p>{/if}
  </aside>

  <section class="table" data-board bind:this={board}>
    {#each [1, 0] as seat (seat)}
      <div class="pane" class:me={seat === 0}>
        <header>
          <span>Player {seat + 1}</span>
          <span class="life" data-life={seat} data-id="p{seat}">{lives[seat]}</span>
        </header>
        <div class="row cards">
          {#each CARDS.filter((o) => o.seat === seat) as o (o.id)}
            <div class="card" class:tapped={tappedNow.includes(o.id)} data-id={o.id} data-key={o.key} title={o.name}>
              <img src={o.img} alt={o.name} draggable="false" />
            </div>
          {/each}
        </div>
      </div>
    {/each}
  </section>
</main>

<style>
  main {
    display: grid;
    grid-template-columns: 300px 1fr;
    height: 100dvh;
    background: var(--surface-0);
    color: var(--text);
  }
  aside {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-4);
    border-right: 1px solid var(--line);
    background: var(--surface-1);
  }
  h1 {
    margin: 0;
    font-size: var(--fs-l);
  }
  .muted {
    color: var(--text-muted);
    margin: 0;
  }
  .cases {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .row {
    display: flex;
    gap: var(--sp-2);
    align-items: center;
  }
  .table {
    display: grid;
    grid-template-rows: 1fr 1fr;
    gap: 6px;
    background: var(--surface-0);
  }
  .pane {
    display: flex;
    flex-direction: column;
    padding: 12px;
    background: var(--surface-1);
    --card-w: 120px;
    --card-h: 168px;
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
    justify-content: center;
    gap: 16px;
  }
</style>
