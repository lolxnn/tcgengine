<script lang="ts">
  // The popover menu (several actions of one card, a graveyard or exile), the card preview, the
  // banner and errors.
  import Card from './Card.svelte';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';

  let menuEl = $state<HTMLDivElement>();
  let zoomEl = $state<HTMLDivElement>();
  const menuTop = $derived(ui.menu && menuEl ? Math.max(8, Math.min(ui.menu.y, innerHeight - menuEl.offsetHeight - 10)) : (ui.menu?.y ?? 0));
  // What the preview adds to the card image: for a spell or ability on the stack, what it
  // targets and where it came from; printed against current characteristics (the 613 layers'
  // result); and in a hand, why it can't be played now.
  const info = $derived.by(() => {
    const z = ui.zoom;
    const s = game.state;
    if (!z || !s) return null;
    const every = [...s.battlefield, ...s.stack, ...s.exile, ...s.players.flatMap((p) => [...p.hand, ...p.graveyard])];
    const o = every.find((x) => x.id === z.id);
    if (!o) return null;
    const nameOf = (id: string) => (id === 'p0' || id === 'p1' ? `Player ${+id[1] + 1}` : (every.find((x) => x.id === id)?.name ?? 'something'));
    const lines: { k: string; t: string; r?: string }[] = [];
    const onStack = s.stack.some((x) => x.id === o.id);
    if (onStack) {
      if (o.ability) lines.push({ k: 'src', t: `An ability of ${o.name?.replace(/ \(ability\)$/, '')}` });
      lines.push({ k: 'src', t: `Controlled by Player ${o.controller + 1}` });
      if (o.targets.length) lines.push({ k: 'tgt', t: `Targets: ${o.targets.map(nameOf).join(', ')}`, r: '115.1' });
      const pos = s.stack.length - 1 - s.stack.findIndex((x) => x.id === o.id);
      lines.push({ k: 'src', t: pos === 0 ? 'Resolves next (top of the stack)' : `Resolves after ${pos} other${pos > 1 ? 's' : ''} above it` });
    }
    const printed = game.pool.find((c) => c.name === o.name);
    if (printed?.pt && o.power !== null && printed.pt !== `${o.power}/${o.toughness}`)
      lines.push({ k: 'mod', t: `Printed ${printed.pt} → now ${o.power}/${o.toughness}`, r: '613' });
    if (printed && o.types && s.battlefield.includes(o)) {
      const now = o.types.split(' ').filter((w) => !`${printed.types} ${printed.subtypes}`.includes(w));
      if (now.length) lines.push({ k: 'mod', t: `Now also: ${now.join(' ')}`, r: '613' });
    }
    if (o.counters.length) lines.push({ k: 'mod', t: `Counters: ${o.counters.map(([k, n]) => `${n} ${k}`).join(', ')}`, r: '122.1' });
    if (o.damage) lines.push({ k: 'mod', t: `${o.damage} damage marked this turn`, r: '120.3' });
    const why = s.why?.[o.id];
    if (why) {
      const p = s.pending;
      const waiting = p && (p.type !== 'priority' || p.decider !== o.controller);
      lines.push({ k: 'why', t: waiting ? `Not now: ${why[0].toLowerCase()}` : why[0], r: why[1] });
    } else if (s.players.some((p) => p.hand.includes(o)) && !(game.byObj[o.id] ?? []).length && s.pending) {
      lines.push({ k: 'wait', t: 'Playable when its owner has priority' });
    }
    return lines;
  });
  const zoomTop = $derived(ui.zoom && zoomEl ? Math.max(8, Math.min(innerHeight - zoomEl.offsetHeight - 8, ui.zoom.top - 100)) : 0);
</script>

{#if ui.menu}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="menu" bind:this={menuEl} style:left="{ui.menu.x}px" style:top="{menuTop}px" onclick={(e) => e.stopPropagation()}>
    {#if ui.menu.title}<b>{ui.menu.title}</b>{/if}
    {#each ui.menu.options ?? [] as o (o.i)}
      <button
        onclick={() => {
          ui.closeMenu();
          game.respond(o.i);
        }}>{o.label}</button
      >
    {/each}
    {#if ui.menu.cards}
      <div class="cards">
        {#each ui.menu.cards as o (o.key)}<Card {o} />{:else}<span class="hint">empty</span>{/each}
      </div>
    {/if}
  </div>
{/if}

{#if ui.zoom}
  <div class="zoom" bind:this={zoomEl} style:left={ui.zoom.left ? 'auto' : 'calc(var(--left-w) + 10px)'} style:right={ui.zoom.left ? 'calc(var(--right-w) + 12px)' : 'auto'} style:top="{zoomTop}px">
    {#if ui.zoom.img}<img src={ui.zoom.img} alt={ui.zoom.name} />{:else}<b>{ui.zoom.name}</b>{/if}
    {#if info?.length}
      <div class="info">
        {#each info as l, i (i)}<div class="il {l.k}">{l.t}{#if l.r}<span class="r">§{l.r}</span>{/if}</div>{/each}
      </div>
    {/if}
    {#if ui.zoom.text}<pre>{ui.zoom.text}</pre>{/if}
  </div>
{/if}

<div id="banner"></div>

{#if game.error}
  <button class="error" onclick={() => game.showError('')}>{game.error}</button>
{/if}

<style>
  .menu {
    position: fixed;
    z-index: 40;
    display: flex;
    flex-direction: column;
    gap: 4px;
    background: var(--panel2);
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 8px;
    box-shadow: var(--shadow);
    max-width: 400px;
  }
  .menu button {
    text-align: left;
  }
  .cards {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    max-width: 380px;
    max-height: 60vh;
    overflow: auto;
    --card-w: 80px;
    --card-h: 111px;
  }
  .zoom {
    position: fixed;
    pointer-events: none;
    z-index: 30;
    width: 290px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 14px;
    padding: 6px;
    box-shadow: var(--shadow);
  }
  .zoom img {
    width: 100%;
    border-radius: 11px;
    display: block;
  }
  .info {
    margin: 6px 2px 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12px;
  }
  .il {
    padding: 2px 6px;
    border-radius: 5px;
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
    font: 10px ui-monospace, monospace;
    color: #9d8ad8;
    margin-left: 6px;
  }
  .zoom pre {
    white-space: pre-wrap;
    margin: 6px 2px 2px;
    font: 12px/1.4 system-ui, sans-serif;
  }
  :global(#banner) {
    position: fixed;
    left: var(--left-w);
    right: var(--right-w);
    top: 42%;
    z-index: 26;
    pointer-events: none;
    text-align: center;
    display: none;
    font-size: 40px;
    font-weight: 900;
    letter-spacing: 0.22em;
    text-transform: uppercase;
  }
  :global(#banner span) {
    padding: 10px 40px;
    border-radius: 12px;
    background: rgba(8, 10, 10, 0.85);
    box-shadow: 0 0 40px currentColor;
    border: 2px solid currentColor;
  }
  .error {
    position: fixed;
    left: 50%;
    top: 12px;
    transform: translateX(-50%);
    background: #5c1d17;
    border: 1px solid #c0493d;
    color: #ffd9d4;
    padding: 8px 14px;
    border-radius: 8px;
    z-index: 60;
    max-width: 80vw;
  }
</style>
