<script lang="ts">
  // The stack: a region of the board (Table.svelte), always there (empty, it says so: a spell cast never
  // moves the battlefields), never over it, resizable like every region. What resolves first (the top,
  // 405.5) is shown large, with who controls it and what it
  // targets; what is under it in a list, top first. Then the order priority goes round: from the player
  // who holds it, in turn order (117.3d); when all pass in succession, the top resolves (117.4).
  //
  // Two forms, as the board says (`--stack-axis`, set by its container query): a column beside the
  // players, scrolling down; on a narrow board a band under them, one line of small cards scrolling
  // sideways. It fills the region it is given and has no surface of its own.
  import { m } from '#lib/paraglide/messages.js';
  import { cssValue } from '#lib/kit/cssValue.svelte.ts';
  import Scroller from '#lib/kit/Scroller.svelte';
  import Card from '../Card.svelte';
  import Played from './Played.svelte';
  import { game } from '../../lib/game.svelte';
  import { online } from '../../net/online.svelte';
  import type { Obj } from '../../lib/types';

  let { last }: { last: Set<string> } = $props();
  const s = $derived(game.state!);
  const items = $derived([...s.stack].reverse());
  const who = (seat: number) => (game.remote ? online.nameOf(seat) : m.seat_player({ n: seat + 1 }));
  const nameOf = (id: string) => {
    if (/^p\d+$/.test(id)) return who(Number(id.slice(1)));
    return [...s.battlefield, ...s.stack, ...s.exile, ...s.players.flatMap((p) => [...p.graveyard, ...p.hand])].find((o) => o.id === id)?.name ?? '?';
  };
  const by = (o: Obj) =>
    o.targets.length ? m.stack_by({ player: who(o.controller), targets: o.targets.map(nameOf).join(', ') }) : m.stack_by_untargeted({ player: who(o.controller) });
  const order = $derived.by(() => {
    const d = s.pending?.type === 'priority' ? s.pending.decider : null;
    if (d === null) return '';
    const n = s.players.length;
    return Array.from({ length: n }, (_, k) => (d + k) % n)
      .filter((i) => !s.players[i].lost)
      .map(who)
      .join(', ');
  });

  let played = $state(false);
  let el = $state<HTMLElement>();
  const axis = cssValue(() => el, '--stack-axis', 'y');
  const band = $derived(axis.value === 'x');
</script>

<aside class="stack" class:band bind:this={el} aria-label={m.stack_title()}>
  <Scroller axis={band ? 'x' : 'y'} class="in">
    {#if !items.length}
      <!-- What just came and went, in the empty stack's place for a moment (Played.svelte). -->
      <Played {band} bind:shown={played} />
      {#if !played}
        <h3>{m.stack_title()}</h3>
        <p class="empty">{m.stack_empty()}</p>
      {/if}
    {:else}
      <h3>{m.stack_title()} · {items.length}</h3>
      <div class="top">
        <span class="big"><Card o={items[0]} last={last.has(items[0].id)} /></span>
        <span class="t"><b>{items[0].name}</b><span class="by">{by(items[0])}</span></span>
      </div>
      {#if items.length > 1}
        <ol>
          {#each items.slice(1) as o (o.key)}
            <li>
              <span class="small"><Card {o} last={last.has(o.id)} /></span>
              <span class="t"><b>{o.name}</b><span class="by">{by(o)}</span></span>
            </li>
          {/each}
        </ol>
      {/if}
      {#if order}<div class="order">{m.stack_next({ order })}</div>{/if}
      <div class="after"><Played {band} /></div>
    {/if}
  </Scroller>
</aside>

<style>
  /* A block, its scroller the whole height (a grid of `auto` tracks would measure the stack's cards on
     every layout: web.md §6.4, "What layout must never measure"). */
  .stack {
    display: block;
    min-inline-size: 0;
    min-block-size: 0;
  }
  .stack > :global(.in) {
    box-sizing: border-box;
    block-size: 100%;
    padding: var(--sp-3);
  }
  .empty {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  h3 {
    margin: 0 0 10px;
    font-size: var(--fs-s);
    font-weight: 600;
    color: var(--text-muted);
  }
  .top {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    text-align: center;
  }
  /* The top object: the region's width, or a third of the board's height, whichever is less. */
  .big {
    width: 100%;
    display: flex;
    justify-content: center;
    margin-bottom: 6px;
  }
  .big :global(.card) {
    --card-w: min(100%, 33cqb * 63 / 88);
  }
  .t {
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .top b {
    font-size: 15px;
    font-weight: 600;
  }
  .by {
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  ol {
    list-style: none;
    margin: 12px 0 0;
    padding: 10px 0 0;
    border-top: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  li {
    display: flex;
    gap: 10px;
    align-items: center;
  }
  .small {
    --card-w: 2.75rem;
    flex: none;
  }
  .after:has(:global(.played)) {
    margin-top: 12px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
  }
  .band .after:has(:global(.played)) {
    margin: 0;
    padding: 0 0 0 var(--sp-3);
    border-top: none;
    border-inline-start: 1px solid var(--line);
  }
  .order {
    margin-top: 10px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
    color: var(--text-muted);
    font-size: var(--fs-s);
  }

  /* The band: one line, 2.25rem with its padding (web.md §6.4, "Phones"): thumbnails, top first (a long
     press shows one large), then the order; it scrolls sideways. */
  .band > :global(.in) {
    --small-w: 1.25rem;
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-1) var(--sp-3);
    white-space: nowrap;
  }
  .band > :global(.in > *) {
    flex: none;
  }
  .band h3 {
    margin: 0;
  }
  .band .top {
    flex-direction: row;
    text-align: start;
    gap: var(--sp-2);
  }
  .band .big {
    width: auto;
    margin: 0;
  }
  .band .big :global(.card),
  .band .small {
    --card-w: var(--small-w);
  }
  .band .top b {
    font-size: var(--fs-s);
  }
  .band .t {
    flex-direction: row;
    align-items: baseline;
    gap: var(--sp-2);
  }
  .band li .t {
    display: none;
  }
  .band ol {
    flex-direction: row;
    gap: var(--sp-3);
    margin: 0;
    padding: 0 0 0 var(--sp-3);
    border-top: none;
    border-inline-start: 1px solid var(--line);
  }
  .band .order {
    margin: 0;
    padding: 0;
    border: none;
  }
</style>
