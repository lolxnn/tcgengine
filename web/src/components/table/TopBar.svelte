<script lang="ts">
  // The table's top bar: the turn and its phases on the left, the last thing that happened in the
  // middle, Undo, the log and the menu on the right. Three columns: the sides equal but never
  // narrower than their content, so the message sits at the window's center while there is room;
  // a phase that opens pushes it right; with no room left, the message is cut short.
  import SymbolText from '#lib/kit/SymbolText.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import Button from '#lib/kit/Button.svelte';
  import Icon from '#lib/kit/Icon.svelte';
  import PhaseBar from './PhaseBar.svelte';
  import OnlineBar from '../OnlineBar.svelte';
  import { outcomeText } from '../../lib/format';
  import { game } from '../../lib/game.svelte';
  import { ui } from '../../lib/ui.svelte';
  import { online } from '../../net/online.svelte';

  let { onlog, onmenu }: { onlog: () => void; onmenu: () => void } = $props();

  const s = $derived(game.state!);
  const who = (seat: number) => (game.remote ? online.nameOf(seat) : m.seat_player({ n: seat + 1 }));
  const recent = $derived(game.recent.length ? game.recent : (s.recent ?? []));
  const message = $derived(s.pending ? (recent.at(-1)?.text ?? '') : outcomeText(s.outcome));
  // Online: the room's state as a dot on its button (everyone here, or someone away); what to do about
  // trouble is the line under the bar (OnlineBar.svelte).
  const away = $derived(online.seats.filter((id) => id !== online.me && !online.connected.has(id)).length);
</script>

<div class="bar"><div class="top">
  <div class="lhs">
    <span class="turn">{m.table_turn({ turn: s.turn, player: who(s.active) })}</span>
    <PhaseBar />
  </div>
  <div class="msg" title={message}><SymbolText text={message} /></div>
  <div class="rhs">
    {#if online.stage === 'playing'}
      <Button size="s" onclick={() => (ui.online = true)} title={away ? m.online_dot_away() : m.online_dot_ok()} aria-label={away ? m.online_dot_away() : m.online_dot_ok()}>
        <i class="room" class:away></i><span class="lbl">{m.online_room()}</span>
      </Button>
    {/if}
    {#if !game.history}
      <Button size="s" onclick={() => game.undo()} disabled={!s.answers} title="Undo your last decision (Ctrl+Z)" aria-label={m.table_undo()}><Icon name="undo" size={15} /><span class="lbl">{m.table_undo()}</span></Button>
    {/if}
    <Button size="s" onclick={onlog} title="The game's log" aria-label={m.table_log()}><Icon name="log" size={15} /><span class="lbl">{m.table_log()}</span></Button>
    <Button size="s" onclick={onmenu} title="Settings, the engine, a new game" aria-label={m.table_menu()}><Icon name="menu" size={15} /><span class="lbl">{m.table_menu()}</span></Button>
  </div>
</div>
  <!-- Online: who is connected, and the room's trouble, as a line of the bar. -->
  <OnlineBar />
</div>

<style>
  /* A container (`topbar`): as it narrows, it drops what matters least, in order, each by its own
     width (arch: web.table.regions): the last event (it is in the log), then the phases other than the current
     one (PhaseBar.svelte), then the buttons' words. As tall as its buttons and its padding. */
  .bar {
    container: topbar / inline-size;
    border-bottom: 1px solid var(--line);
    background: var(--surface-0);
  }
  .top {
    display: grid;
    grid-template-columns: minmax(max-content, 1fr) minmax(0, max-content) minmax(max-content, 1fr);
    align-items: center;
    column-gap: var(--sp-4);
    padding: var(--sp-2) var(--sp-3);
  }
  .lhs {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    justify-self: start;
    min-inline-size: 0;
  }
  .rhs {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    justify-self: end;
  }
  .turn {
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-inline-size: 0;
  }
  /* A short game (a phone sideways): a slimmer bar, the board needs the height. */
  @container game (block-size < 30rem) {
    .top {
      padding-block: var(--sp-1);
    }
  }
  @container topbar (inline-size < 62rem) {
    .top {
      grid-template-columns: minmax(0, 1fr) auto;
    }
    .msg {
      display: none;
    }
  }
  @container topbar (inline-size < 34rem) {
    .top {
      column-gap: var(--sp-2);
      padding-inline: var(--sp-2);
    }
    .lhs {
      gap: var(--sp-2);
    }
    .rhs {
      gap: var(--sp-1);
    }
    .lbl {
      display: none;
    }
    .rhs > :global(.btn) {
      aspect-ratio: 1;
      padding: 0;
    }
  }
  .room {
    inline-size: 8px;
    block-size: 8px;
    border-radius: 50%;
    background: var(--ok);
  }
  .room.away {
    background: var(--pick);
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
