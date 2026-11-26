<script lang="ts">
  // A saved game (docs/architectures/web.md §4.4, §5.2): opened from the game store, at its last
  // answer, in any tab (one at a time: another tab holding it is asked to give it up). A game of
  // an engine that is gone is shown, not played.
  import { untrack } from 'svelte';
  import { page } from '$app/state';
  import { resolve } from '$app/paths';
  import Button from '#lib/kit/Button.svelte';
  import Dialog from '#lib/kit/Dialog.svelte';
  import EmptyState from '#lib/kit/EmptyState.svelte';
  import Page from '#lib/kit/Page.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import App from '../../../../App.svelte';
  import { livesLine, modeLabel, statusLine } from '../../../../lib/store/describe';
  import { games } from '../../../../lib/store/games.svelte';
  import { saved } from '../../../../lib/store/saved.svelte';

  type Status = 'opening' | 'ok' | 'missing' | 'busy' | 'stale';
  let status = $state<Status>('opening');
  const id = $derived(page.params.id ?? '');

  async function open(want: string, steal = false) {
    // The game on the board already (just started, or back from another page): nothing to load.
    if (!steal && saved.id === want && !saved.lost) {
      status = saved.header && saved.header.build !== saved.build && saved.build ? 'stale' : 'ok';
      return;
    }
    status = 'opening';
    const s = await saved.open(want, steal);
    if (id === want) status = s;
  }
  // On the route's id only: a game started from this page sets `saved.id` before the page has moved
  // to the new game's URL, and this page must not reopen its own game meanwhile.
  $effect(() => {
    const want = id;
    untrack(() => void open(want));
  });

  async function exportIt() {
    const text = await games.replayText(id);
    if (!text) return;
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([text], { type: 'text/plain' }));
    a.download = `game-${id}.tcgreplay`;
    a.click();
    URL.revokeObjectURL(a.href);
  }
  const back = { href: resolve('/play'), label: m.gamepage_back() };
</script>

{#if status === 'ok'}
  <App />
  {#if saved.lost}
    {#snippet lostFooter()}
      <Button variant="primary" onclick={() => open(id, true)}>{m.gamepage_take_back()}</Button>
      <Button variant="quiet" onclick={() => (location.href = back.href)}>{back.label}</Button>
    {/snippet}
    <Dialog title={saved.lost === 'taken' ? m.gamepage_taken() : m.gamepage_changed()} size="s" align="center" dismiss={false} onclose={() => {}} footer={lostFooter}>
      <p>{m.gamepage_lost_hint()}</p>
    </Dialog>
  {/if}
{:else if status === 'opening'}
  <Page title={m.gamepage_opening()} {back}><p></p></Page>
{:else if status === 'missing'}
  <Page title={m.gamepage_missing()} {back}>
    <EmptyState title={m.gamepage_missing()} hint={m.gamepage_missing_hint()} />
  </Page>
{:else if status === 'busy'}
  <Page title={m.gamepage_busy()} {back}>
    <EmptyState title={m.gamepage_busy()} hint={m.gamepage_busy_hint()}>
      <Button variant="primary" onclick={() => open(id, true)}>{m.gamepage_take()}</Button>
    </EmptyState>
  </Page>
{:else if status === 'stale' && saved.header}
  {@const h = saved.header}
  {#snippet staleActions()}
    <Button onclick={exportIt}>{m.game_export()}</Button>
  {/snippet}
  <Page title={m.gamepage_stale_title()} {back} actions={staleActions}>
    <p class="muted">{m.gamepage_stale_hint()}</p>
    <h2>{m.game_turn({ turn: h.turn })} · {modeLabel(h)}</h2>
    <p>{[statusLine(h), livesLine(h)].filter(Boolean).join(' · ')}</p>
    <ul class="lines">{#each h.summary.lines as l, i (i)}<li>{l}</li>{/each}</ul>
    <h2>{m.gamepage_decks()}</h2>
    <div class="decks">
      {#each h.seats as seat, i (i)}
        <section>
          <h3 style:color="var(--seat-{i})">{seat.name}</h3>
          <pre>{seat.deckText}</pre>
        </section>
      {/each}
    </div>
  </Page>
{/if}

<style>
  .muted {
    color: var(--text-muted);
  }
  h2 {
    font-size: var(--fs-l);
    margin: var(--sp-5) 0 var(--sp-2);
  }
  h3 {
    font-size: var(--fs-m);
    margin: 0 0 var(--sp-1);
  }
  .lines {
    color: var(--text-muted);
    padding-left: var(--sp-4);
  }
  .decks {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 14rem), 1fr));
    gap: var(--sp-4);
  }
  pre {
    margin: 0;
    font-family: var(--font-mono);
    font-size: var(--fs-s);
    white-space: pre-wrap;
  }
</style>
