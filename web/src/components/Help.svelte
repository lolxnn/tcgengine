<script lang="ts">
  // How to play, and the keyboard: the shortcuts the screens in force declare (lib/kit/keys.svelte.ts).
  import Dialog from '#lib/kit/Dialog.svelte';
  import { keys } from '#lib/kit/keys.svelte.ts';
  import { m } from '#lib/paraglide/messages.js';
  import { ui } from '../lib/ui.svelte';

  const shortcuts = keys.shortcuts();
</script>

<Dialog title={m.help_title()} size="m" onclose={() => (ui.help = false)}>
  <p>{m.help_glow()}</p>
  <dl class="legend">
    <dt>{m.help_legend_glow()}</dt>
    <dd><span class="sw act"></span>{m.help_legend_action()}</dd>
    <dd><span class="sw pick"></span>{m.help_legend_target()}</dd>
    <dt>{m.help_legend_arrows()}</dt>
    <dd><span class="sw pick"></span>{m.help_legend_target()}</dd>
    <dd><span class="sw atk"></span>{m.help_legend_attack()}</dd>
    <dd><span class="sw blk"></span>{m.help_legend_block()}</dd>
  </dl>
  <p>{m.help_stops()}</p>
  <h3>{m.help_keys()}</h3>
  <table>
    <tbody>
      {#each shortcuts as s, i (i)}<tr><td><kbd>{s.keys}</kbd></td><td>{s.label}</td></tr>{/each}
    </tbody>
  </table>
</Dialog>

<style>
  p {
    margin: 0 0 var(--sp-3);
    color: var(--text-muted);
  }
  h3 {
    margin: var(--sp-4) 0 var(--sp-2);
    font-size: var(--fs-l);
  }
  .legend {
    display: grid;
    grid-template-columns: auto repeat(3, auto) 1fr;
    align-items: center;
    gap: var(--sp-1) var(--sp-4);
    margin: 0 0 var(--sp-3);
  }
  dt {
    grid-column: 1;
    color: var(--text-muted);
  }
  dd {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin: 0;
  }
  .sw {
    width: 14px;
    height: 4px;
    border-radius: 2px;
  }
  .act {
    background: var(--ok);
  }
  .pick {
    background: var(--pick);
  }
  .atk {
    background: var(--danger);
  }
  .blk {
    background: var(--block);
  }
  td {
    padding: var(--sp-1) var(--sp-2);
    vertical-align: top;
  }
  td:first-child {
    text-align: right;
    white-space: nowrap;
  }
  kbd {
    font: inherit;
    font-size: var(--fs-s);
    border: 1px solid var(--line-strong);
    border-radius: 4px;
    padding: 1px 6px;
  }
</style>
