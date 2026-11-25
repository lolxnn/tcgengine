<script lang="ts">
  // A player in one line (phones): name and badges, life (a target when it glows), library,
  // hand, graveyard (tap to see it), mana pool and counters, and what the computer is doing.
  import { game } from '../../lib/game.svelte';
  import { settings } from '../../lib/settings.svelte';
  import { ui } from '../../lib/ui.svelte';
  import type { Seat } from '../../lib/types';

  let { seat }: { seat: Seat } = $props();
  const s = $derived(game.state!);
  const p = $derived(s.players[seat]);
  const target = $derived(game.byObj['p' + seat] ?? []);
  const computer = $derived(game.isComputer(seat));
  const pool = $derived(p.pool.map((n, c) => (n ? { n, c: 'WUBRGC'[c] } : null)).filter((x): x is { n: number; c: string } => !!x));

  // 903.10a: the combat damage each commander has dealt to this player.
  const taken = $derived(
    s.players.flatMap((o) => o.commanders.map(([, name, , d]) => [name, d.find(([to]) => to === seat)?.[1] ?? 0] as const)).filter(([, n]) => n > 0),
  );

  function graveyard() {
    ui.menu = null;
    ui.openSheet('card', null);
    ui.sheetCards = { title: `Player ${seat + 1}'s graveyard`, cards: p.graveyard };
  }
</script>

<div class="bar p{seat}" class:active={s.active === seat} class:deciding={s.pending?.decider === seat}>
  <div class="who c{seat}">
    <span class="dot"></span>{computer ? '🤖 ' : ''}P{seat + 1}
    {#if s.active === seat}<span class="tag">TURN</span>{/if}
  </div>
  <button class="life" class:pick={target.length > 0} data-life={seat} data-id="p{seat}" onclick={() => target.length === 1 && game.respond(target[0].i)}>
    {p.life}
  </button>
  <div class="counts">
    <span data-zone="lib{seat}">📚{p.library}</span>
    {#if p.top.length}<span title="Top card of the library">⤒{p.top[0].name}</span>{/if}
    {#if p.blessed}<span title="The city's blessing">⛲</span>{/if}
    <span data-zone="hand{seat}">✋{p.hand.length}</span>
    <button data-zone="gy{seat}" onclick={graveyard}>🪦{p.graveyard.length}</button>
    {#each pool as x (x.c)}<span class="mana"><span class="pip {x.c}">{x.c === 'C' ? '◇' : x.c}</span>{x.n}</span>{/each}
    {#each taken as [name, n] (name)}<span class="cmd" title="Combat damage from {name}">♛{n}/21</span>{/each}
    {#each p.counters as [k, n] (k)}<span class:poison={k === 'poison'}>{n} {k}</span>{/each}
  </div>
  {#if p.lost}<span class="lost">LOST</span>{/if}
</div>
{#if computer && game.aiIntent}
  {#key game.aiIntent}<div class="intent">🤖 {game.aiIntent}</div>{/key}
{/if}

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 10px;
    min-height: 44px;
    background: var(--panel);
    border-bottom: 1px solid var(--line);
  }
  .bar.deciding.p0 {
    background: linear-gradient(90deg, rgba(226, 180, 90, 0.16), var(--panel) 60%);
  }
  .bar.deciding.p1 {
    background: linear-gradient(90deg, rgba(127, 168, 216, 0.16), var(--panel) 60%);
  }
  .who {
    font-weight: 800;
    display: flex;
    align-items: center;
    gap: 4px;
    white-space: nowrap;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: currentColor;
  }
  .tag {
    font-size: 9px;
    letter-spacing: 0.1em;
    color: #111;
    background: currentColor;
    border-radius: 3px;
    padding: 0 4px;
  }
  .p0 .tag {
    background: var(--p0);
  }
  .p1 .tag {
    background: var(--p1);
  }
  .life {
    font-size: 24px;
    font-weight: 900;
    min-width: 48px;
    min-height: 40px;
    padding: 0 8px;
    background: none;
    border: 1px solid transparent;
    border-radius: 8px;
    color: var(--text);
  }
  .life.pick {
    border-color: var(--pick);
    background: rgba(244, 208, 111, 0.14);
    box-shadow: 0 0 14px rgba(244, 208, 111, 0.5);
  }
  .counts {
    display: flex;
    gap: 8px;
    align-items: center;
    flex-wrap: wrap;
    font-size: 13px;
    color: var(--muted);
    min-width: 0;
  }
  .counts button {
    background: none;
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 2px 8px;
    min-height: 32px;
    color: var(--muted);
  }
  .mana {
    color: var(--pick);
  }
  .cmd {
    color: var(--atk);
  }
  .poison {
    color: #9be36b;
  }
  .lost {
    color: var(--atk);
    font-weight: 800;
  }
  .intent {
    font-size: 12px;
    color: var(--p1);
    padding: 3px 10px;
    background: rgba(127, 168, 216, 0.08);
    border-bottom: 1px solid var(--line);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
