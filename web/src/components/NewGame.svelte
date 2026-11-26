<script lang="ts">
  // A new game: two deck lists (presets, your saved decks, random, or typed), the seed, and who
  // plays Player 2.
  import Dialog from '#lib/kit/Dialog.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import CommanderPick from './CommanderPick.svelte';
  import { game } from '../lib/game.svelte';
  import { commandersOf, decks, deckSize, parseDeck } from '../lib/decks.svelte';
  import { settings } from '../lib/settings.svelte';
  import { ui } from '../lib/ui.svelte';

  let seed = $state(Math.floor(Math.random() * 1e6));
  const sizes = $derived(ui.decks.map((d) => deckSize(parseDeck(d))));
  const known = $derived(new Set(game.pool.map((c) => c.name)));
  const unknown = $derived(ui.decks.map((d) => [...parseDeck(d).keys()].filter((n) => !known.has(n) && !/^(Plains|Island|Swamp|Mountain|Forest)$/.test(n))));

  function pick(seat: 0 | 1, e: Event) {
    const sel = e.currentTarget as HTMLSelectElement;
    const found = decks.all().find(([k]) => k === sel.value);
    if (found) ui.decks[seat] = found[1];
    sel.value = '';
  }
  function start() {
    if (game.newGame(seed || 1, ui.decks[0], ui.decks[1])) ui.newGame = false;
  }
</script>

<!-- Replaced by the setup on /play (docs/architectures/web.md §4.3, phase 5); only its frame is the kit's. -->
<Dialog title={m.newgame_title()} size="xl" full onclose={() => (ui.newGame = false)}>
    <div class="cols">
      {#each [0, 1] as const as seat (seat)}
        <div>
          <div class="deckhead">
            <b class="c{seat}">Player {seat + 1}{seat === 1 && settings.opponent !== 'human' ? ' (computer)' : ''}</b>
            <select onchange={(e) => pick(seat, e)}>
              <option value="">Deck…</option>
              {#each decks.all() as [name] (name)}<option>{name}</option>{/each}
            </select>
            <button onclick={() => (ui.decks[seat] = game.randomDeck())}>Random</button>
            <button onclick={() => (ui.decks[seat] = game.randomDeck(true))} title="A random legal Commander deck">♛ Random</button>
            <button onclick={() => (ui.deckBuilder = { seat })} title="Open this deck in the deck builder">Edit…</button>
          </div>
          <textarea bind:value={ui.decks[seat]} placeholder={'4 Shock\n20 Mountain\n…'}></textarea>
          <CommanderPick bind:text={ui.decks[seat]} />
          <div class="hint">
            {sizes[seat]} cards{#if commandersOf(ui.decks[seat]).length && sizes[seat] !== 100} <span class="warn">(a Commander deck has 100)</span>{/if}{#if unknown[seat].length} · <span class="warn">not in the pool: {unknown[seat].join(', ')}</span>{/if}
          </div>
        </div>
      {/each}
    </div>
    <div class="foot">
      <button class="go" onclick={start}>Start game</button>
      <button onclick={() => (ui.newGame = false)}>Cancel</button>
      <button onclick={() => { ui.newGame = false; ui.online = true; }}>Play online…</button>
      <label class="hint">Seed <input type="number" bind:value={seed} style="width:110px" /></label>
      <label class="hint">Player 2
        <select bind:value={settings.opponent} onchange={() => settings.save()}>
          <option value="human">you (hot seat)</option>
          <option value="ai">the computer</option>
          <option value="random">random moves</option>
        </select>
      </label>
      <span class="hint">{game.pool.length} playable cards. Deck lines look like "4 Shock"; "Commander: Name" makes it a Commander deck (both players need one).</span>
    </div>
</Dialog>

<style>
  /* The two decks side by side while each has room for a deck line, one above the other when not:
     no query. */
  .cols {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 20rem), 1fr));
    gap: var(--sp-3);
  }
  textarea {
    width: 100%;
    block-size: 18lh;
    resize: vertical;
    font: 12px/1.45 ui-monospace, monospace;
  }
  .deckhead {
    display: flex;
    gap: 6px;
    align-items: center;
    margin-bottom: 4px;
    flex-wrap: wrap;
  }
  .deckhead b {
    margin-right: auto;
  }
  .foot {
    display: flex;
    gap: 10px;
    align-items: center;
    margin-top: 12px;
    flex-wrap: wrap;
  }
  .go {
    background: #4d3c17;
    border-color: var(--p0);
    font-weight: 700;
    padding: 7px 18px;
  }
  /* A narrow dialog (the decks one above the other): shorter lists, the buttons always in reach. */
  @container dialog (inline-size < 44rem) {
    textarea {
      block-size: 7lh;
    }
    .foot button {
      min-height: var(--control-h-l);
    }
    /* Start and Cancel stay in reach however tall the deck lists are. */
    .foot {
      position: sticky;
      bottom: calc(-1 * var(--sp-3));
      background: var(--surface-1);
      padding: var(--sp-2) 0;
      margin-bottom: calc(-1 * var(--sp-3));
      border-top: 1px solid var(--line);
    }
    .go {
      flex: 1;
    }
  }
  .warn {
    color: var(--atk);
  }
</style>
