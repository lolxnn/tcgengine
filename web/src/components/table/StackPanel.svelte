<script lang="ts">
  // The stack, while it isn't empty: at the right of the table, centered on the line between the
  // players. What resolves first (the top, 405.5) is shown large, with who controls it and what it
  // targets; what is under it in a list, top first. Then the order priority goes round: from the
  // player who holds it, in turn order (117.3d); when all pass in succession, the top resolves (117.4).
  import { m } from '#lib/paraglide/messages.js';
  import Card from '../Card.svelte';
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
</script>

{#if items.length}
  <!-- The band between the opponents' headers and yours: the panel never covers a life total. -->
  <div class="dock">
  <aside class="stack">
    <h3>{m.stack_title()} · {items.length}</h3>
    <div class="top">
      <span class="big"><Card o={items[0]} last={last.has(items[0].id)} /></span>
      <b>{items[0].name}</b>
      <span class="by">{by(items[0])}</span>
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
  </aside>
  </div>
{/if}

<style>
  /* At the board's right edge (the board is the `board` container: Table.svelte), between the
     opponents' headers and yours: its insets are a header's height (a control and the pane's
     padding), so it never covers a life total. */
  .dock {
    --clear: calc(var(--control-h) + 3 * var(--sp-2));
    position: absolute;
    z-index: 6;
    inset-inline-end: var(--sp-3);
    inset-block: var(--clear);
    display: flex;
    flex-direction: column;
    justify-content: center;
    pointer-events: none;
  }
  .stack {
    pointer-events: auto;
    inline-size: clamp(11rem, 24cqi, 17.5rem);
    max-block-size: 100%;
    overflow-y: auto;
    scrollbar-width: none;
    padding: var(--sp-3);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-m);
    background: var(--surface-2);
    box-shadow: var(--shadow-float);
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
  /* The top object: as large as the panel and the window allow. */
  .big {
    width: 100%;
    display: flex;
    justify-content: center;
    margin-bottom: 6px;
  }
  /* The top object: the panel's width, or a third of the board's height, whichever is less. */
  .big :global(.card) {
    --card-w: min(100%, 33cqb * 63 / 88);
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
  .t {
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .order {
    margin-top: 10px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
</style>
