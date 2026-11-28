<script lang="ts">
  // Watch mode's bar: the computer plays both seats with random decks, one game after another.
  // Opening the report dialog pauses it, so what you saw is still there.
  import { untrack } from 'svelte';
  import { m } from '#lib/paraglide/messages.js';
  import Button from '#lib/kit/Button.svelte';
  import Icon from '#lib/kit/Icon.svelte';
  import IconButton from '#lib/kit/IconButton.svelte';
  import Scroller from '#lib/kit/Scroller.svelte';
  import Select from '#lib/kit/Select.svelte';
  import { saved } from '../lib/store/saved.svelte';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import { outcomeText } from '../lib/format';

  const SPEEDS: [string, string][] = ['0.5', '1', '2', '4', '10'].map((x) => [x, `${x}×`]);
  const w = $derived(game.watch!);
  const s = $derived(game.state);
  $effect(() => {
    if (ui.report) untrack(() => game.pauseWatch(true));
  });
</script>

<Scroller axis="x" class="watchbar {w.crash ? 'crash' : ''}">
  <IconButton label="Pause / go on (Space)" onclick={() => game.pauseWatch(!w.paused)} disabled={!!w.crash}><Icon name={w.paused ? 'play' : 'pause'} /></IconButton>
  <IconButton label="One decision (→)" onclick={() => game.stepWatch()} disabled={!s?.pending || !!w.crash}><Icon name="forward" /></IconButton>
  <span class="label">
    {#if w.crash}
      <b>The engine stopped:</b> {w.crash}
    {:else if s && !s.pending}
      <b>Game {w.games} over:</b> {outcomeText(s.outcome)}{w.paused ? '' : ' · next game soon…'}
    {:else}
      <b>Game {w.games}</b> · turn {s?.turn} · Player {(s?.pending?.decider ?? 0) + 1}: {game.aiIntent && game.aiSeat === s?.pending?.decider ? game.aiIntent : (s?.pending?.kind ?? '')}
    {/if}
  </span>
  <Select value={String(w.speed)} onchange={(e) => (w.speed = +e.currentTarget.value)} title="Speed" options={SPEEDS} />
  <IconButton label="Something looks wrong: save it with the game (R)" onclick={() => (ui.report = true)}><Icon name="report" /></IconButton>
  <IconButton label="Step back through this game (H)" onclick={() => game.enterHistory()}><Icon name="history" /></IconButton>
  <Button size="s" onclick={() => saved.keep()} disabled={!!saved.header?.kept} title={m.watch_keep_title()}>{saved.header?.kept ? m.watch_kept() : m.watch_keep()}</Button>
  <Button size="s" onclick={() => game.nextWatched()} title="Another game (N)">Next game</Button>
  <Button size="s" variant="primary" onclick={() => game.stopWatch()} title="Take over from here (Esc)">Stop watching</Button>
</Scroller>

<style>
  /* The game's bar row (Table.svelte, the `bar` container): one line, as tall as its controls.
     When the controls don't fit, it scrolls sideways (kit/Scroller, snapping control to control)
     rather than taking a second line from the board; the text goes first (the ask bar says who
     decides). */
  :global(.watchbar) {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    border-top: 1px solid var(--line);
    scroll-snap-type: x proximity;
  }
  :global(.watchbar) > :global(*) {
    flex: none;
    scroll-snap-align: start;
  }
  .label {
    flex: 1 1 0;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text-muted);
  }
  .label b {
    color: var(--text);
    font-weight: 600;
  }
  :global(.watchbar.crash) .label b {
    color: var(--danger);
  }
  @container bar (inline-size < 48rem) {
    .label {
      display: none;
    }
  }
</style>
