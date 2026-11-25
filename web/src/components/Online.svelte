<script lang="ts">
  // The online lobby: your name and deck, the room's link, who is here, Start.
  import { renderSVG } from 'uqr';
  import CommanderPick from './CommanderPick.svelte';
  import { game } from '../lib/game.svelte';
  import { commandersOf, decks, deckSize, parseDeck } from '../lib/decks.svelte';
  import { ui } from '../lib/ui.svelte';
  import { online } from '../net/online.svelte';

  const invited = $derived(/^#room=([\w-]+)$/.exec(location.hash)?.[1] ?? '');
  let deck = $state(ui.decks[0]);
  let copied = $state(false);
  const known = $derived(new Set(game.pool.map((c) => c.name)));
  const unknown = $derived(
    [...parseDeck(deck).keys()].filter((n) => !known.has(n) && !/^(Plains|Island|Swamp|Mountain|Forest)$/.test(n)),
  );

  // The room's link, to scan with the other player's phone.
  const qr = $derived(online.roomId ? renderSVG(online.link, { border: 3 }) : '');

  function pick(e: Event) {
    const sel = e.currentTarget as HTMLSelectElement;
    const found = decks.all().find(([k]) => k === sel.value);
    if (found) deck = found[1];
    sel.value = '';
  }
  async function copy() {
    try {
      await navigator.clipboard.writeText(online.link);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch {
      game.showError('The clipboard is blocked here: copy the address bar.');
    }
  }
  // The board takes over when the game starts.
  let was = online.stage;
  $effect(() => {
    if (online.stage === 'playing' && was !== 'playing') ui.online = false;
    was = online.stage;
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="modal" onclick={() => (ui.online = false)}>
  <div class="box" onclick={(e) => e.stopPropagation()}>
    <h2>Play online</h2>
    {#if online.stage === 'off' || online.stage === 'joining'}
      <div class="row">
        <label>Your name <input id="online-name" bind:value={online.name} maxlength="24" /></label>
        <select onchange={pick}>
          <option value="">Deck…</option>
          {#each decks.all() as [name] (name)}<option>{name}</option>{/each}
        </select>
        <button onclick={() => (deck = game.randomDeck())}>Random</button>
        <button onclick={() => (deck = game.randomDeck(true))} title="A random legal Commander deck">♛ Random</button>
      </div>
      <textarea id="online-deck" bind:value={deck}></textarea>
      <CommanderPick bind:text={deck} />
      <div class="hint">
        {deckSize(parseDeck(deck))} cards{#if unknown.length} · <span class="warn">we can't play: {unknown.join(', ')}</span>{/if}
      </div>
      {#if online.error}<div class="warn">{online.error}</div>{/if}
      <div class="row">
        <button
          id="online-go"
          class="go"
          disabled={online.stage === 'joining' || game.loading || !!unknown.length}
          onclick={() => (invited ? online.join(invited, deck) : online.create(deck))}
        >
          {online.stage === 'joining' ? 'Connecting…' : invited ? 'Join the room' : 'Create a room'}
        </button>
        <button onclick={() => (ui.online = false)}>Cancel</button>
      </div>
      <div class="hint">
        Players connect directly to each other, so they see each other's IP address. Hands are hidden by the page only.
      </div>
    {:else}
      <div class="row"><input class="link" readonly value={online.link} /><button onclick={copy}>{copied ? 'Copied' : 'Copy link'}</button></div>
      <!-- (Until someone has joined.) -->
      {#if online.members.length < 2}<div class="qr" role="img" aria-label="QR code of the room's link">{@html qr}</div>{/if}
      <ul>
        {#each online.members as [id, m] (id)}
          <li>
            <span class="dot" class:on={id === online.me || online.connected.has(id)}></span>
            <b>{m.name}</b>{id === online.me ? ' (you)' : ''} <span class="hint">{deckSize(parseDeck(m.deck))} cards{#each commandersOf(m.deck) as c (c)} · ♛ {c}{/each}</span>
          </li>
        {/each}
      </ul>
      {#if online.blocked}<div class="hint">{online.blocked}</div>{/if}
      <div class="row">
        <button id="online-start" class="go" disabled={!!online.blocked} onclick={() => online.start()}>
          {online.stage === 'playing' ? 'Start another game' : 'Start the game'}
        </button>
        <button onclick={() => (ui.online = false)}>Close</button>
        <button onclick={() => online.leave()}>Leave the room</button>
      </div>
    {/if}
  </div>
</div>

<style>
  .row {
    display: flex;
    gap: 8px;
    align-items: center;
    flex-wrap: wrap;
    margin: 8px 0;
  }
  textarea {
    width: 100%;
    height: 220px;
    font: 12px/1.45 ui-monospace, monospace;
  }
  .link {
    flex: 1;
    min-width: 200px;
  }
  .qr {
    width: min(220px, 55vh, 70vw);
    margin: 8px auto;
    border-radius: 8px;
    overflow: hidden;
  }
  .qr > :global(svg) {
    display: block;
    width: 100%;
    height: auto;
  }
  .go {
    background: #4d3c17;
    border-color: var(--p0);
    font-weight: 700;
    padding: 7px 18px;
  }
  ul {
    list-style: none;
    padding: 0;
  }
  li {
    padding: 4px 0;
  }
  .dot {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #666;
    margin-right: 6px;
  }
  .dot.on {
    background: #5fbf6a;
  }
  .warn {
    color: var(--atk);
  }
</style>
