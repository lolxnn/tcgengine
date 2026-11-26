<script lang="ts">
  // The stack, docked at the right of your pane while it isn't empty: the top (resolving first,
  // 405.5) first, each with who controls it and what it targets; then who is answering next.
  // Priority passes in turn order from the player who holds it (117.3d); when all pass in
  // succession, the top resolves (117.4).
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

{#if s.stack.length}
  <aside class="stack">
    <h3>{m.stack_title()}</h3>
    <ol>
      {#each items as o, k (o.key)}
        <li class:top={k === 0}>
          <span class="c"><Card {o} last={last.has(o.id)} /></span>
          <span class="t"><b>{o.name}</b><span>{by(o)}</span></span>
        </li>
      {/each}
    </ol>
    {#if order}<div class="order">{m.stack_next({ order })}</div>{/if}
  </aside>
{/if}

<style>
  .stack {
    position: absolute;
    z-index: 6;
    right: 12px;
    bottom: 58px;
    width: 290px;
    max-height: calc(100% - 70px);
    overflow-y: auto;
    padding: 10px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--surface-2);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.5);
  }
  h3 {
    margin: 0 0 8px;
    font-size: var(--fs-s);
    font-weight: 600;
    color: var(--text-muted);
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  li {
    display: flex;
    gap: 10px;
    align-items: center;
  }
  .c {
    --card-w: 54px;
    --card-h: 75px;
    flex: none;
  }
  .t {
    min-width: 0;
  }
  b {
    display: block;
    font-weight: 600;
  }
  .t span {
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  .order {
    margin-top: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--line);
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
</style>
