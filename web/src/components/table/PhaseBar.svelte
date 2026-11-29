<script lang="ts">
  // The turn's five phases (500.1). The current one opens to show its steps (501.1, 506.1, 512.1)
  // with the current step marked; hovering opens any phase. A main phase has no steps: the phase
  // itself is marked. A dot marks a step where auto-pass stops (click a step to set or clear it;
  // the main phases always stop for the active player). The steps auto-pass went through are
  // swept quickly instead of jumped.
  import { untrack } from 'svelte';
  import { m } from '#lib/paraglide/messages.js';
  import { game } from '../../lib/game.svelte';
  import { PRIORITY_STEPS, settings } from '../../lib/settings.svelte';

  const PHASES: { name: () => string; steps: [string, () => string][] }[] = [
    {
      name: m.phase_beginning,
      steps: [
        ['Untap', m.step_untap],
        ['Upkeep', m.step_upkeep],
        ['Draw', m.step_draw],
      ],
    },
    { name: m.phase_main1, steps: [['PrecombatMain', m.phase_main1]] },
    {
      name: m.phase_combat,
      steps: [
        ['BeginningOfCombat', m.step_begin_combat],
        ['DeclareAttackers', m.step_attackers],
        ['DeclareBlockers', m.step_blockers],
        ['CombatDamage', m.step_damage],
        ['EndOfCombat', m.step_end_combat],
      ],
    },
    { name: m.phase_main2, steps: [['PostcombatMain', m.phase_main2]] },
    {
      name: m.phase_ending,
      steps: [
        ['End', m.step_end],
        ['Cleanup', m.step_cleanup],
      ],
    },
  ];
  const ALWAYS = new Set(['PrecombatMain', 'PostcombatMain']);

  const s = $derived(game.state!);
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

  // Every step with priority is a stop when the player can act (lib/settings PRIORITY_STEPS), unless
  // clicked off; Untap and Cleanup have no priority (502.4, 514.3).
  const stop = (k: string) => ALWAYS.has(k) || settings.stops.includes(k);
  const title = (k: string) =>
    ALWAYS.has(k)
      ? m.step_always()
      : !PRIORITY_STEPS.includes(k)
        ? m.step_no_priority()
        : settings.stops.includes(k)
          ? m.step_stop_on()
          : m.step_stop_off();
  function toggle(k: string) {
    if (!ALWAYS.has(k) && PRIORITY_STEPS.includes(k)) settings.toggleStop(k);
  }
</script>

<div class="phases">
  {#each PHASES as ph, j (j)}
    {@const now = ph.steps.some(([k]) => k === shown)}
    {#if ph.steps.length === 1}
      {@const [k] = ph.steps[0]}
      <button type="button" class="phase solo" class:now title={title(k)} onclick={() => toggle(k)}>
        <span class="pn" class:stop={stop(k)}>{ph.name()}</span>
      </button>
    {:else}
      <div class="phase" class:now>
        <span class="pn">{ph.name()}</span>
        <span class="st">
          {#each ph.steps as [k, name] (k)}
            <button type="button" class:now={k === shown} class:stop={stop(k)} title={title(k)} onclick={() => toggle(k)}>{name()}</button>
          {/each}
        </span>
      </div>
    {/if}
  {/each}
</div>

<style>
  .phases {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    /* A phase's steps open to their own width, animated (interpolate-size; elsewhere they open
       at once). */
    interpolate-size: allow-keywords;
  }
  .phase {
    display: inline-flex;
    align-items: center;
    min-block-size: var(--control-h-s);
    padding: 0 var(--sp-1);
    border: none;
    border-radius: 8px;
    background: none;
    color: var(--text-muted);
    font: inherit;
    font-size: var(--fs-s);
    transition: background 0.15s;
  }
  .pn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px;
    white-space: nowrap;
  }
  .st {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    inline-size: 0;
    overflow: hidden;
    /* Closed, its steps are hidden from the keyboard too (not only clipped); the visibility flips
       with the width's transition (a discrete transition). */
    visibility: hidden;
    transition:
      inline-size var(--dur) var(--ease),
      visibility var(--dur) allow-discrete;
  }
  .st button {
    block-size: calc(var(--control-h-s) - 2 * var(--sp-1));
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 0 8px;
    border: none;
    border-radius: 5px;
    background: none;
    color: var(--text-muted);
    font: inherit;
    white-space: nowrap;
    cursor: pointer;
  }
  .st button:hover {
    color: var(--text);
  }
  .phase.now,
  .phase:hover {
    background: var(--surface-2);
  }
  .phase.now .st,
  .phase:hover .st,
  .phase:focus-within .st {
    inline-size: auto;
    visibility: visible;
    padding-right: 2px;
  }
  /* A narrow top bar (TopBar.svelte's container): the current phase alone, with its current step
     (the other phases' stops are set where there is room for them). */
  @container topbar (inline-size < 46rem) {
    .phase:not(.now),
    .st button:not(.now) {
      display: none;
    }
  }
  .phase.now .pn {
    color: var(--text);
    font-weight: 600;
  }
  .st button.now {
    background: var(--text);
    color: var(--surface-0);
    font-weight: 600;
  }
  /* A main phase: the phase itself is marked. */
  .solo {
    cursor: pointer;
  }
  .phase.now.solo {
    background: var(--text);
  }
  .phase.now.solo .pn {
    color: var(--surface-0);
  }
  .stop::before {
    content: '';
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--accent);
    flex: none;
  }
</style>
