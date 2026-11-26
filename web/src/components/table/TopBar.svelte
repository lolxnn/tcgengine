<script lang="ts">
  // The table's top bar: the turn and its phases on the left, the last thing that happened in the
  // middle, Undo, the log and the menu on the right. Three columns: the sides equal but never
  // narrower than their content, so the message sits at the window's center while there is room;
  // a phase that opens pushes it right; with no room left, the message is cut short.
  import { m } from '#lib/paraglide/messages.js';
  import Button from '#lib/kit/Button.svelte';
  import Icon from '#lib/kit/Icon.svelte';
  import PhaseBar from './PhaseBar.svelte';
  import { outcomeText } from '../../lib/format';
  import { game } from '../../lib/game.svelte';
  import { online } from '../../net/online.svelte';

  let { onlog, onmenu }: { onlog: () => void; onmenu: () => void } = $props();

  const s = $derived(game.state!);
  const who = (seat: number) => (game.remote ? online.nameOf(seat) : m.seat_player({ n: seat + 1 }));
  const recent = $derived(game.recent.length ? game.recent : (s.recent ?? []));
  const message = $derived(s.pending ? (recent.at(-1)?.text ?? '') : outcomeText(s.outcome));
</script>

<div class="top">
  <div class="lhs">
    <span class="turn">{m.table_turn({ turn: s.turn, player: who(s.active) })}</span>
    <PhaseBar />
  </div>
  <div class="msg" title={message}>{message}</div>
  <div class="rhs">
    {#if !game.history}
      <Button size="s" onclick={() => game.undo()} disabled={!s.answers} title="Undo your last decision (Ctrl+Z)"><Icon name="undo" size={15} />{m.table_undo()}</Button>
    {/if}
    <Button size="s" onclick={onlog} title="The game's log"><Icon name="log" size={15} />{m.table_log()}</Button>
    <Button size="s" onclick={onmenu} title="Settings, the engine, a new game"><Icon name="menu" size={15} />{m.table_menu()}</Button>
  </div>
</div>

<style>
  .top {
    display: grid;
    grid-template-columns: minmax(max-content, 1fr) minmax(0, max-content) minmax(max-content, 1fr);
    align-items: center;
    column-gap: 16px;
    height: 44px;
    padding: 0 12px;
    border-bottom: 1px solid var(--line);
    background: var(--surface-0);
  }
  .lhs {
    display: flex;
    align-items: center;
    gap: 16px;
    justify-self: start;
  }
  .rhs {
    display: flex;
    align-items: center;
    gap: 8px;
    justify-self: end;
  }
  .turn {
    color: var(--text-muted);
    white-space: nowrap;
  }
  .msg {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
</style>
