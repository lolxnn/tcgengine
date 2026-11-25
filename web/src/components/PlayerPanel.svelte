<script lang="ts">
  // A player: life (a target when it glows), library, hand, graveyard, mana pool, counters, and
  // the turn and priority badges.
  import { untrack } from 'svelte';
  import Icon from './Icon.svelte';
  import { lifeDelay } from '../lib/combat';
  import { game } from '../lib/game.svelte';
  import { settings } from '../lib/settings.svelte';
  import { ui } from '../lib/ui.svelte';
  import type { Seat } from '../lib/types';

  let { seat, top }: { seat: Seat; top: boolean } = $props();

  const s = $derived(game.state!);
  const p = $derived(s.players[seat]);
  const targetable = $derived((game.byObj['p' + seat] ?? []).length > 0);
  const deciding = $derived(s.pending?.decider === seat);
  const computer = $derived(game.isComputer(seat));
  const pool = $derived(
    p.pool
      .map((n, c) => (n ? { n, c: 'WUBRGC'[c] } : null))
      .filter((x): x is { n: number; c: string } => !!x),
  );
  // 903.10a: the combat damage each commander has dealt to this player.
  const taken = $derived(
    s.players.flatMap((o) => o.commanders.map(([, name, , d]) => [name, d.find(([to]) => to === seat)?.[1] ?? 0] as const)).filter(([, n]) => n > 0),
  );
  // The displayed life counts toward the new total.
  let shown = $state(0);
  let raf = 0;
  $effect(() => {
    const target = p.life;
    const from = untrack(() => shown);
    if (!untrack(() => settings.animations) || from === 0) {
      shown = target;
      return;
    }
    // A blow at this player (combat.ts): the total changes as it lands.
    const t0 = performance.now() + untrack(() => (game.history ? 0 : lifeDelay(game.state, seat)));
    cancelAnimationFrame(raf);
    const step = (t: number) => {
      const k = Math.max(0, Math.min(1, (t - t0) / 500));
      shown = Math.round(from + (target - from) * k);
      if (k < 1) raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  });

  function clickLife(ev: MouseEvent) {
    ev.stopPropagation();
    const o = game.byObj['p' + seat] ?? [];
    if (o.length === 1) game.respond(o[0].i);
  }
  function showZone(ev: MouseEvent) {
    ev.stopPropagation();
    ui.menu = { x: 240, y: Math.max(20, ev.clientY - 200), title: `Player ${seat + 1}'s graveyard`, cards: p.graveyard };
  }
</script>

<div class="pinfo p{seat}" class:top class:deciding>
  <div class="name c{seat}">
    <span class="avatar"><Icon name={computer ? 'robot' : 'person'} /></span>
    Player {seat + 1}{computer ? ' · computer' : ''}
  </div>
  <!-- Rows of fixed height: what comes and goes must not move the panel. -->
  <div class="badges">
    {#if s.active === seat}<span class="badge-turn">TURN</span>{/if}
    {#if deciding}<span class="badge-prio c{seat}">● {s.pending?.type === 'priority' ? 'PRIORITY' : 'DECIDING'}</span>{/if}
    {#if p.lost}<span class="lost">LOST</span>{/if}
  </div>
  {#if computer}
    <div class="says">
      {#if game.aiIntent && game.aiSeat === seat}
        {#key game.aiIntent}<div class="intent" title={game.aiIntent}>{game.aiIntent}</div>{/key}
      {/if}
    </div>
  {/if}
  <div>
    <button class="life" class:pick={targetable} data-life={seat} data-id="p{seat}" onclick={clickLife}
      onmouseenter={() => targetable && (ui.hoverTarget = 'p' + seat)} onmouseleave={() => (ui.hoverTarget = null)}>
      {shown}<small>LIFE</small>
    </button>
  </div>
  <div class="counts">
    <span class="chip" data-zone="lib{seat}" title="Library"><Icon name="library" size={14} /> {p.library}</span>
    {#if p.top.length}<span class="chip" title="Top card of the library">⤒ {p.top[0].name}</span>{/if}
    {#if p.blessed}<span class="chip" title="The city's blessing (702.131)">city's blessing</span>{/if}
    <span class="chip" data-zone="hand{seat}" title="Hand"><Icon name="hand" size={14} /> {p.hand.length}</span>
    <button class="chip click" data-zone="gy{seat}" onclick={showZone} title="Graveyard"><Icon name="grave" size={14} /> {p.graveyard.length}</button>
  </div>
  <div class="counts extra">
    {#each pool as x (x.c)}<span class="chip mana"><span class="pip {x.c}">{x.c === 'C' ? '◇' : x.c}</span>{x.n}</span>{/each}
    {#each taken as [name, n] (name)}
      <span class="chip cmd" title="Combat damage from {name} (21 or more: the player loses, 903.10a)">♛ {n}<small>/21</small></span>
    {/each}
    {#each p.counters as [k, n] (k)}
      <span class="chip" class:poison={k === 'poison'} title="{k} counters{k === 'poison' ? ' (10 or more: the player loses, 704.5c)' : ''}">{n} {k}</span>
    {/each}
  </div>
</div>

<style>
  .pinfo {
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    border-top: 1px solid var(--line);
    transition: background 0.3s;
  }
  .pinfo.top {
    border-top: none;
    border-bottom: 1px solid var(--line);
  }
  .pinfo.deciding.p0 {
    background: linear-gradient(90deg, rgba(226, 180, 90, 0.09), transparent);
  }
  .pinfo.deciding.p1 {
    background: linear-gradient(90deg, rgba(127, 168, 216, 0.09), transparent);
  }
  .name {
    font-size: 15px;
    font-weight: 700;
    display: flex;
    gap: 6px;
    align-items: center;
    white-space: nowrap;
  }
  .badges {
    display: flex;
    gap: 6px;
    align-items: center;
    height: 17px;
    white-space: nowrap;
  }
  .says {
    height: 25px;
  }
  .avatar {
    width: 26px;
    height: 26px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: currentColor;
    color: #111;
    font-size: 14px;
  }
  .p0 .avatar {
    background: var(--p0);
  }
  .p1 .avatar {
    background: var(--p1);
  }
  .life {
    font-size: 34px;
    font-weight: 800;
    line-height: 1;
    padding: 2px 6px;
    border-radius: 8px;
    background: none;
    border: none;
    color: var(--text);
    cursor: default;
  }
  .life small {
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.15em;
    color: var(--muted);
    margin-left: 4px;
  }
  .life.pick {
    outline: 3px solid var(--pick);
    cursor: pointer;
    background: rgba(244, 208, 111, 0.12);
    animation: glow 1.2s ease-in-out infinite alternate;
  }
  @keyframes glow {
    to {
      box-shadow: 0 0 18px rgba(244, 208, 111, 0.6);
    }
  }
  .intent {
    font-size: 12px;
    color: var(--p1);
    background: rgba(127, 168, 216, 0.08);
    border: 1px solid rgba(127, 168, 216, 0.3);
    border-radius: 8px;
    padding: 3px 8px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    animation: say 0.35s ease-out;
  }
  @keyframes say {
    from {
      opacity: 0;
      translate: -8px 0;
    }
  }
  .counts {
    display: flex;
    gap: 6px;
    height: 22px;
  }
  .counts.extra {
    overflow-x: auto;
    scrollbar-width: none;
  }
  .counts .chip {
    flex: none;
  }
  .chip.mana {
    color: var(--pick);
  }
  .chip.cmd {
    color: var(--atk);
    border-color: currentColor;
  }
  .chip.poison {
    color: #9be36b;
    border-color: currentColor;
  }
  .badge-turn,
  .badge-prio {
    font-size: 10px;
    font-weight: 800;
    letter-spacing: 0.12em;
    border-radius: 4px;
    padding: 1px 6px;
  }
  .badge-turn {
    color: #111;
  }
  .p0 .badge-turn {
    background: var(--p0);
  }
  .p1 .badge-turn {
    background: var(--p1);
  }
  .badge-prio {
    border: 1px solid currentColor;
  }
  .lost {
    color: var(--atk);
    font-weight: 800;
  }
</style>
