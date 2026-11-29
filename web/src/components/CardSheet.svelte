<script lang="ts">
  // A card up close (phones): the image large, what's going on with it (targets, layers, why it
  // can't be played), and everything it can do now as big buttons. Or a zone's cards (a
  // graveyard, exile): tap one to see it, or hold it for the large preview (lib/zoom).
  import SymbolText from '#lib/kit/SymbolText.svelte';
  import Dialog from '#lib/kit/Dialog.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import { cardInfo, findObj } from '../lib/cardinfo';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import { zoomable } from '../lib/zoom';

  const o = $derived(game.state && ui.sheetCard ? findObj(game.state, ui.sheetCard) : undefined);
  const opts = $derived(ui.sheetCard ? (game.byObj[ui.sheetCard] ?? []) : []);
  // Real actions first, mana last.
  const sorted = $derived([...opts].sort((a, b) => Number(a.cat === 'mana') - Number(b.cat === 'mana')));
  const info = $derived(game.state && ui.sheetCard ? cardInfo(game.state, ui.sheetCard, game.pool, opts) : []);

  function close() {
    ui.openSheet(null);
  }
  function act(i: number) {
    close();
    game.respond(i);
  }
</script>

{#if ui.sheetCards && !ui.sheetCard}
  <Dialog title={ui.sheetCards.title} size="s" onclose={close}>
    <div class="grid">
      {#each ui.sheetCards.cards as c (c.key)}
        <button class="thumb" use:zoomable={c} onclick={() => { const list = ui.sheetCards; ui.sheetCard = c.id; ui.sheetCards = list; }}>
          {#if c.img}<img src={c.img} alt={c.name} loading="lazy" />{:else}<span>{c.name}</span>{/if}
        </button>
      {:else}
        <p class="hint">{m.sheet_empty()}</p>
      {/each}
    </div>
  </Dialog>
{:else if o}
  <Dialog title={o.name ?? m.sheet_hidden_card()} size="s" onclose={close}>
    <div class="card-up">
      {#if o.img}<img src={o.img} alt={o.name} />{:else}<pre><SymbolText text={o.text} /></pre>{/if}
    </div>
    {#if info.length}
      <div class="info">
        {#each info as l, i (i)}<div class="il {l.k}"><SymbolText text={l.t} />{#if l.r}<span class="r">§{l.r}</span>{/if}</div>{/each}
      </div>
    {/if}
    {#if sorted.length}
      <div class="acts">
        {#each sorted as a (a.i)}
          <button class:mana={a.cat === 'mana'} class:main={a.cat !== 'mana'} onclick={() => act(a.i)}><SymbolText text={a.label} /></button>
        {/each}
      </div>
    {/if}
    {#if ui.sheetCards}
      <button class="back" onclick={() => (ui.sheetCard = null)}>← {ui.sheetCards.title}</button>
    {/if}
  </Dialog>
{/if}

<style>
  .card-up {
    display: flex;
    justify-content: center;
  }
  .card-up img {
    width: min(300px, 76vw);
    max-height: 42dvh;
    object-fit: contain;
    border-radius: 12px;
  }
  .card-up pre {
    white-space: pre-wrap;
    font: 13px/1.4 system-ui, sans-serif;
  }
  .info {
    display: flex;
    flex-direction: column;
    gap: 3px;
    margin-top: 10px;
    font-size: 13px;
  }
  .il {
    padding: 4px 8px;
    border-radius: 6px;
    background: #0d1211;
  }
  .il.tgt {
    color: var(--pick);
  }
  .il.mod {
    color: #8ec5ff;
  }
  .il.why {
    color: #ffb4a8;
    background: #2a1512;
  }
  .il.wait {
    color: var(--muted);
  }
  .r {
    font: 11px ui-monospace, monospace;
    color: #9d8ad8;
    margin-left: 6px;
  }
  .acts {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 12px;
  }
  .acts button {
    min-height: 46px;
    text-align: left;
    padding: 8px 12px;
    font-size: 15px;
  }
  .acts .main {
    background: #4d3c17;
    border-color: var(--pick);
    font-weight: 700;
  }
  .acts .mana {
    font-size: 13px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(92px, 1fr));
    gap: 8px;
  }
  .thumb {
    padding: 0;
    border: none;
    background: none;
    aspect-ratio: 63 / 88;
  }
  .thumb img {
    width: 100%;
    height: 100%;
    border-radius: 7px;
  }
  .back {
    margin-top: 10px;
    min-height: 40px;
  }
</style>
