<script lang="ts">
  // The game log, one group per action: the action in bold, what it did below, bookkeeping
  // (mana, untaps, triggers going on the stack) folded away until the group is opened. Turns
  // rewind on click; every line can show the rule it follows; hovering a line lights up the
  // objects it concerns.
  import Scroller from '#lib/kit/Scroller.svelte';
  import SymbolText from '#lib/kit/SymbolText.svelte';
  import RuleChip from './RuleChip.svelte';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import type { LogLine } from '../lib/types';

  const STEP_NAMES: Record<string, string> = {
    Untap: 'Untap', Upkeep: 'Upkeep', Draw: 'Draw', PrecombatMain: 'Main 1', BeginningOfCombat: 'Beginning of combat',
    DeclareAttackers: 'Attackers', DeclareBlockers: 'Blockers', CombatDamage: 'Damage', EndOfCombat: 'End of combat',
    PostcombatMain: 'Main 2', End: 'End', Cleanup: 'Cleanup',
  };

  interface Group {
    head: LogLine | null;
    lines: LogLine[];
    quiet: LogLine[];
    turn?: LogLine;
    step?: LogLine;
    key: number;
  }

  let box = $state<HTMLDivElement>();
  let filter = $state('');
  let open = $state<Set<number>>(new Set());
  let rules = $state(false);

  const groups = $derived.by(() => {
    const out: Group[] = [];
    let g: Group | null = null;
    let key = 0;
    for (const l of game.state?.log ?? []) {
      if (l.k === 'turn' || l.k === 'step') {
        out.push({ head: null, lines: [], quiet: [], [l.k]: l, key: key++ });
        g = null;
      } else if (l.k === 'head') {
        g = { head: l, lines: [], quiet: [], key: key++ };
        out.push(g);
      } else {
        // Details before any action (draws, untaps): a group without a head.
        if (!g) {
          g = { head: null, lines: [], quiet: [], key: key++ };
          out.push(g);
        }
        (l.k === 'quiet' ? g.quiet : g.lines).push(l);
      }
    }
    // Bookkeeping alone (untaps, mana emptying) and steps where nothing else happened are noise.
    const real = out.filter((x) => x.turn || x.step || x.head || x.lines.length);
    const kept = real.filter((x, i) => !x.step || (real[i + 1] && !real[i + 1].step && !real[i + 1].turn));
    const f = filter.trim().toLowerCase();
    if (!f) return kept;
    const has = (l: LogLine | null) => !!l && l.t.toLowerCase().includes(f);
    return kept.filter((x) => x.turn || has(x.head) || x.lines.some(has));
  });

  $effect(() => {
    void groups;
    if (box) box.scrollTop = box.scrollHeight;
  });

  function rewindTurn(text: string) {
    const turn = parseInt(text.match(/Turn (\d+)/)?.[1] ?? '0');
    const n = game.tree().nodes.find((x) => x[4] && x[2] === turn);
    if (n) game.rewindTo(n[0]);
    else game.showError('No decision of yours in that turn.');
  }
  function toggle(k: number) {
    const s = new Set(open);
    s.has(k) ? s.delete(k) : s.add(k);
    open = s;
  }
  // Folded repeats ("Forest untaps ×3").
  function fold(lines: LogLine[]): { l: LogLine; n: number }[] {
    const out: { l: LogLine; n: number }[] = [];
    for (const l of lines) {
      const last = out[out.length - 1];
      if (last && last.l.t === l.t) last.n++;
      else out.push({ l, n: 1 });
    }
    return out;
  }
</script>

<div class="logwrap">
  <div class="tools">
    <input class="filter" placeholder="Filter the log…" bind:value={filter} />
    <label title="Show the rule each line follows"><input type="checkbox" bind:checked={rules} /> §</label>
  </div>
  <Scroller class="log" bind:el={box}>
    {#each groups as g (g.key)}
      {#if g.turn}
        <button class="turn c{Math.max(0, +(/Player (\d+)/.exec(g.turn.t)?.[1] ?? 1) - 1)}" title="Rewind to the start of this turn" onclick={() => rewindTurn(g.turn!.t)}>
          {g.turn.t}
        </button>
      {:else if g.step}
        <div class="step">{STEP_NAMES[g.step.t] ?? g.step.t}</div>
      {:else}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="group" class:open={open.has(g.key)} onmouseenter={() => (ui.logHover = [...(g.head?.ids ?? []), ...g.lines.flatMap((l) => l.ids)])} onmouseleave={() => (ui.logHover = [])}>
          {#if g.head}
            <button class="head" onclick={() => toggle(g.key)} title={g.quiet.length ? 'Show the bookkeeping too' : ''}>
              <span>{g.head.t}</span>
              {#if g.quiet.length}<span class="more">{open.has(g.key) ? '−' : `+${g.quiet.length}`}</span>{/if}
            </button>
            {#if rules}<RuleChip rule={g.head.r} />{/if}
          {/if}
          {#each fold(g.lines) as { l, n }, i (i)}
            <div class="ev"><SymbolText text={l.t} />{#if n > 1} <span class="hint">×{n}</span>{/if}{#if rules}<RuleChip rule={l.r} />{/if}</div>
          {/each}
          {#if open.has(g.key)}
            {#each fold(g.quiet) as { l, n }, i (i)}
              <div class="ev quiet"><SymbolText text={l.t} />{#if n > 1} <span class="hint">×{n}</span>{/if}{#if rules}<RuleChip rule={l.r} />{/if}</div>
            {/each}
          {/if}
        </div>
      {/if}
    {/each}
  </Scroller>
</div>

<style>
  .logwrap {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
    margin-top: 8px;
    border-top: 1px solid var(--line);
  }
  .tools {
    display: flex;
    gap: 6px;
    align-items: center;
    margin: 6px 10px 2px;
    color: var(--muted);
  }
  .filter {
    flex: 1;
    min-width: 0;
    font-size: 12px;
  }
  .tools label {
    display: flex;
    align-items: center;
    gap: 2px;
    font-size: 12px;
  }
  /* Its own scroll region (kit/Scroller), under the filter, which stays. */
  .logwrap > :global(.log) {
    flex: 1;
    padding: 6px 10px;
    font-size: 12px;
    line-height: 1.4;
  }
  .turn {
    display: block;
    margin-top: 10px;
    font-weight: 800;
    background: none;
    border: none;
    padding: 0;
    text-align: left;
  }
  .turn:hover {
    text-decoration: underline;
  }
  .step {
    color: #5f6b66;
    font-size: 10px;
    margin-top: 4px;
  }
  .group {
    padding: 2px 0 2px 6px;
    border-left: 2px solid transparent;
    border-radius: 2px;
  }
  .group:hover {
    border-left-color: var(--pick);
    background: rgba(244, 208, 111, 0.04);
  }
  .head {
    display: inline-flex;
    gap: 6px;
    background: none;
    border: none;
    padding: 0;
    text-align: left;
    font-weight: 700;
    color: var(--text);
  }
  .more {
    color: var(--muted);
    font-weight: 400;
    font-size: 10px;
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 0 4px;
    align-self: center;
  }
  .ev {
    color: #b9c1bc;
    padding-left: 8px;
  }
  .ev.quiet {
    color: #6f7a75;
    font-size: 11px;
  }
</style>
