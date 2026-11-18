<script lang="ts">
  // Keyboard shortcuts and a short how-to.
  import { ui } from '../lib/ui.svelte';

  const KEYS: [string, string][] = [
    ['Space', 'Pass priority / confirm (the big button)'],
    ['Ctrl+Z / Ctrl+Shift+Z', 'Undo / redo your last decision (when rewinds are on)'],
    ['H', 'History mode: watch the game so far'],
    ['← →  Home End', 'In history: step, start, now'],
    ['Space', 'In history: play / pause'],
    ['D', 'Engine panel (timeline, continuation stack, trace, inspector)'],
    ['N', 'New game'],
    ['B', 'Deck builder'],
    ['S', 'Game statistics'],
    ['?', 'This help'],
    ['Esc', 'Close a dialog, leave history'],
  ];
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && (ui.help = false)} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="modal" onclick={() => (ui.help = false)}>
  <div class="box help" onclick={(e) => e.stopPropagation()}>
    <h2>How to play</h2>
    <p>Glowing cards can be played: <span class="g">green</span> for actions, <span class="y">yellow</span> for targets and choices. Click one; if it can do several things a menu opens. Right-click any card to inspect its printed and projected (613 layers) definition.</p>
    <p>Arrows: <span class="y">yellow</span> targets, <span class="r">red</span> attacks, <span class="b">blue</span> blocks. Click a step on the phase track to make auto-pass stop there.</p>
    <table>
      <tbody>
        {#each KEYS as [k, d], i (i)}<tr><td><span class="key">{k}</span></td><td>{d}</td></tr>{/each}
      </tbody>
    </table>
  </div>
</div>

<style>
  .help {
    width: min(620px, 95vw);
  }
  p {
    color: var(--muted);
  }
  td {
    padding: 4px 8px;
  }
  td:first-child {
    text-align: right;
    white-space: nowrap;
  }
  .key {
    font-size: 12px;
    padding: 2px 6px;
  }
  .g {
    color: var(--act);
  }
  .y {
    color: var(--pick);
  }
  .r {
    color: var(--atk);
  }
  .b {
    color: var(--blk);
  }
</style>
