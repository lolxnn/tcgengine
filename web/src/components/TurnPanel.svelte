<script lang="ts">
  // Whose turn it is (the big signal), who holds priority (the small one), and the phase track.
  // Main phases always stop for the active player; other steps stop when marked (click).
  import { untrack } from 'svelte';
  import { game } from '../lib/game.svelte';
  import { settings } from '../lib/settings.svelte';

  const STEPS: [string, string][] = [
    ['Untap', 'Untap'],
    ['Upkeep', 'Upkeep'],
    ['Draw', 'Draw'],
    ['PrecombatMain', 'Main 1'],
    ['BeginningOfCombat', 'Beginning of combat'],
    ['DeclareAttackers', 'Attackers'],
    ['DeclareBlockers', 'Blockers'],
    ['CombatDamage', 'Damage'],
    ['EndOfCombat', 'End of combat'],
    ['PostcombatMain', 'Main 2'],
    ['End', 'End'],
    ['Cleanup', 'Cleanup'],
  ];
  const GAPS: Record<string, string> = { BeginningOfCombat: 'combat', PostcombatMain: 'main', End: 'ending' };
  const ALWAYS = new Set(['PrecombatMain', 'PostcombatMain']);

  const s = $derived(game.state!);
  // The steps auto-pass went through are swept quickly instead of jumping.
  let shown = $state<string | null>(null);
  $effect(() => {
    void game.tick;
    const final = s.step;
    const seq = untrack(() => {
      const q = game.sweep.filter((x) => x !== final);
      game.sweep = [];
      return q;
    });
    if (!seq.length || !untrack(() => settings.animations)) {
      shown = final;
      return;
    }
    let k = 0;
    const t = setInterval(() => {
      shown = k < seq.length ? seq[k] : final;
      if (k++ >= seq.length) clearInterval(t);
    }, 90);
    return () => clearInterval(t);
  });
  const cur = $derived(STEPS.findIndex((x) => x[0] === shown));
</script>

<div class="turnbox t{s.active}">
  <div class="t c{s.active}">Player {s.active + 1}'s turn</div>
  <div class="n">Turn {s.turn}</div>
</div>
{#if s.pending}
  {@const d = s.pending.decider}
  <div class="prio c{d}">● {d !== s.active ? 'Responds' : s.pending.type === 'priority' ? 'Priority' : 'Deciding'}: Player {d + 1}</div>
{:else}
  <div class="prio">Game over</div>
{/if}
<div class="phases t{s.active}">
  {#each STEPS as [k, n], j (k)}
    {#if GAPS[k]}<div class="gap">{GAPS[k]}</div>{/if}
    <button
      class="phase"
      class:on={j === cur}
      class:past={j < cur}
      class:stop={ALWAYS.has(k) || settings.stops.includes(k)}
      onclick={() => !ALWAYS.has(k) && settings.toggleStop(k)}
      title={ALWAYS.has(k) ? 'Always stops for the active player' : settings.stops.includes(k) ? 'Auto-pass stops here (click to remove)' : 'Click to make auto-pass stop here'}
      >{n}</button
    >
  {/each}
</div>

<style>
  .turnbox {
    margin: 10px;
    padding: 10px;
    border-radius: 10px;
    text-align: center;
    border: 2px solid var(--line);
    background: var(--panel2);
  }
  .turnbox.t0 {
    border-color: var(--p0);
    box-shadow: 0 0 20px rgba(226, 180, 90, 0.15);
  }
  .turnbox.t1 {
    border-color: var(--p1);
    box-shadow: 0 0 20px rgba(127, 168, 216, 0.15);
  }
  .t {
    font-size: 15px;
    font-weight: 800;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }
  .n {
    color: var(--muted);
  }
  .prio {
    margin: 0 10px 8px;
    padding: 5px;
    border-radius: 6px;
    text-align: center;
    font-weight: 800;
    font-size: 11px;
    letter-spacing: 0.14em;
    border: 1px solid currentColor;
    text-transform: uppercase;
    /* One line, always: it must not push the phases and the log down. */
    white-space: nowrap;
    overflow: hidden;
    flex: none;
  }
  .phases {
    margin: 0 10px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .phase {
    padding: 4px 8px;
    border-radius: 5px;
    color: var(--muted);
    background: #0b0f0e;
    font-size: 11px;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    text-align: center;
    position: relative;
    border: none;
    transition: background 0.12s, color 0.12s;
  }
  .phase.on {
    font-weight: 800;
    color: #111;
  }
  .t0 .phase.on {
    background: var(--p0);
  }
  .t1 .phase.on {
    background: var(--p1);
  }
  .phase.past {
    opacity: 0.45;
  }
  .phase.stop::before {
    content: '';
    position: absolute;
    left: 7px;
    top: 50%;
    width: 6px;
    height: 6px;
    margin-top: -3px;
    border-radius: 50%;
    background: var(--atk);
  }
  .phase.on.stop::before {
    background: #111;
  }
  .gap {
    font-size: 10px;
    color: var(--muted);
    text-align: center;
    font-style: italic;
    margin-top: 2px;
  }
</style>
