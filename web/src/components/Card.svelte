<script lang="ts">
  // One card: its image (or text), status badges, and the glow of what can be done with it.
  import Icon from '#lib/kit/Icon.svelte';
  import SymbolText from '#lib/kit/SymbolText.svelte';
  import { dropOptions, press } from '../lib/drag';
  import { game } from '../lib/game.svelte';
  import { settings, reducedMotion } from '../lib/settings.svelte';
  import { ui } from '../lib/ui.svelte';
  import { zoomable } from '../lib/zoom';
  import type { Obj } from '../lib/types';

  let {
    o,
    extra = '',
    label = '',
    last = false,
    count = 0,
    hand = false,
    drag = false,
  }: { o: Obj; extra?: string; label?: string; last?: boolean; count?: number; hand?: boolean; drag?: boolean } = $props();
  // In a hand or the command zone: it can be dragged onto the board to play it.
  const draggable = $derived((hand || drag) && dropOptions(o).length > 0);

  let img = $state<HTMLImageElement>();
  // A transform (701.27) turns the card over: the same card, its other face's name.
  let shownName: string | null = null;
  $effect(() => {
    const n = o.name;
    if (n && shownName && n !== shownName && img && settings.animations && !reducedMotion) {
      img.animate(
        [
          { transform: 'perspective(600px) rotateY(0deg)', filter: 'brightness(1)' },
          { transform: 'perspective(600px) rotateY(90deg)', filter: 'brightness(2)', offset: 0.5 },
          { transform: 'perspective(600px) rotateY(0deg)', filter: 'brightness(1)' },
        ],
        { duration: 700, easing: 'ease-in-out' },
      );
    }
    shownName = n;
  });
  // In a hand, at its owner's priority, a card that can't be played is dimmed (hover says why).
  const dim = $derived(
    hand &&
      !!game.state?.why?.[o.id] &&
      game.state.pending?.type === 'priority' &&
      game.state.pending.decider === o.controller &&
      !game.history,
  );

  const opts = $derived(game.byObj[o.id] ?? []);
  const cls = $derived.by(() => {
    let c = 'card';
    if (o.tapped) c += ' tapped';
    if (o.attacking) c += ' attacking';
    if (o.blocking.length) c += ' blocking';
    if (opts.some((x) => x.cat === 'pick')) c += ' pick';
    else if (opts.some((x) => x.cat !== 'mana')) c += ' act';
    else if (opts.length) c += ' mana-only';
    if (last) c += ' last';
    if (dim) c += ' dim';
    if (draggable) c += ' draggable';
    if (ui.logHover.includes(o.id)) c += ' lit';
    return `${c} ${extra}`;
  });
  // P/T against the printed values (the text's "N/N" isn't available; counters and damage are).
  // Counters on the artwork: an icon for the common ones (122.1), the kind's name for the others;
  // a planeswalker's loyalty in its corner instead of a P/T.
  const ICON: Record<string, 'p1' | 'm1' | 'ch'> = { '+1/+1': 'p1', '-1/-1': 'm1', charge: 'ch' };
  const counters = $derived(o.counters.filter(([k]) => k !== 'loyalty'));
  const loyalty = $derived(o.counters.find(([k]) => k === 'loyalty')?.[1] ?? null);
  const ptClass = $derived(o.counters.some(([k]) => k === '+1/+1') ? 'up' : o.counters.some(([k]) => k === '-1/-1') ? 'down' : '');

  function click(ev: MouseEvent) {
    ev.stopPropagation();
    // Touch and small screens: a tap shows the card with its actions, except for choices made
    // on the board (a target, an attacker, a blocker), which a tap makes at once.
    if (ui.touch || ui.compact) {
      if (opts.length === 1 && ['pick', 'attack', 'block'].includes(opts[0].cat)) return game.respond(opts[0].i);
      if (o.name) ui.openSheet('card', o.id);
      return;
    }
    if (!opts.length) return;
    if (opts.length === 1) return game.respond(opts[0].i);
    // Several things this card can do: a small menu (non-mana actions first).
    const sorted = [...opts].sort((a, b) => Number(a.cat === 'mana') - Number(b.cat === 'mana'));
    ui.menu = { x: ev.clientX, y: ev.clientY, options: sorted };
  }
  function enter() {
    if (opts.some((x) => x.cat === 'pick')) ui.hoverTarget = o.id;
  }
  function leave() {
    if (ui.hoverTarget === o.id) ui.hoverTarget = null;
  }
  function inspect(ev: MouseEvent) {
    ev.preventDefault();
    ui.engineOpen = true;
    ui.inspecting = o.id;
  }
</script>

{#if !o.name}
  <div class="card back {extra}" data-key={o.key} data-id={o.id} title="hidden card"></div>
{:else}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    class={cls}
    use:zoomable={o}
    data-id={o.id}
    data-key={o.key}
    role="button"
    tabindex="-1"
    onclick={click}
    onpointerdown={hand || drag ? (e) => press(e, o) : undefined}
    onmouseenter={enter}
    onmouseleave={leave}
    oncontextmenu={inspect}
  >
    {#if o.img}
      <img bind:this={img} draggable="false" loading="lazy" src={o.img} alt={o.name} />
    {:else}
      <!-- No art (a token Scryfall has no single picture of): its face, drawn. -->
      <div class="face">
        <b class="fn">{o.name}</b>
        <span class="art"></span>
        <span class="ft">{o.token ? 'Token' : ''} {o.types}</span>
        {#if o.text}<span class="fx"><SymbolText text={o.text} /></span>{/if}
      </div>
    {/if}
    {#if counters.length}
      <span class="ctrs">
        {#each counters as [k, n] (k)}
          {@const icon = ICON[k]}
          <span class="cl {icon ?? ''}" title="{n} {k} counter{n > 1 ? 's' : ''}">
            {#if icon}<Icon name={icon === 'm1' ? 'down' : icon === 'p1' ? 'up' : 'bolt'} size={12} />{:else}<span class="kind">{k[0].toUpperCase() + k.slice(1)}</span>{/if}{n}
          </span>
        {/each}
      </span>
    {/if}
    {#if loyalty !== null}<span class="loy" title="Loyalty">{loyalty}</span>
    {:else if o.power !== null}<span class="pt {ptClass}">{o.power}/{o.toughness}</span>{/if}
    {#if o.damage}<span class="dmg" title="Damage">{o.damage}</span>{/if}
    {#if o.token}<span class="tok">Token</span>{/if}
    {#if o.ability}<span class="abl">Ability</span>{/if}
    {#if label}<span class="lbl">{label}</span>{/if}
    {#if count > 1}<span class="count" title="{count} of them">×{count}</span>{/if}
  </div>
{/if}

<style>
  /* Everything on a card is sized from it (--card-w), from a hand's thumbnail to a big pane. */
  .card {
    --fs: clamp(9px, calc(var(--card-w) * 0.105), 13px);
    font-size: var(--fs);
  }
  .ctrs {
    position: absolute;
    z-index: 2;
    left: 6%;
    top: 13%;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
    pointer-events: none;
  }
  .cl {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: max(15px, calc(var(--card-w) * 0.16));
    padding: 0 5px 0 4px;
    border-radius: 4px;
    background: rgb(13 13 13 / 0.88);
    color: #fff;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .cl :global(svg) {
    width: 1.05em;
    height: 1.05em;
  }
  .cl.p1 :global(svg) {
    color: #5fc46f;
  }
  .cl.m1 :global(svg) {
    color: #e5675f;
  }
  .cl.ch :global(svg) {
    color: #e8d36a;
  }
  .kind {
    font-weight: 600;
  }
  .loy {
    position: absolute;
    z-index: 2;
    right: 4%;
    bottom: 3%;
    min-width: 28%;
    height: 17%;
    padding: 0 4px;
    display: grid;
    place-items: center;
    background: #0d0d0d;
    border: 1.5px solid var(--text);
    border-radius: 4px 4px 45% 45%;
    color: #fff;
    font-size: calc(var(--fs) * 1.25);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    pointer-events: none;
  }
  .pt,
  .dmg,
  .tok,
  .count {
    position: absolute;
    z-index: 2;
    padding: 0 4px;
    border-radius: 3px;
    background: rgb(13 13 13 / 0.9);
    color: #fff;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    pointer-events: none;
    line-height: 1.45;
  }
  .pt {
    right: 3px;
    bottom: 3px;
    font-size: calc(var(--fs) * 1.1);
  }
  .pt.up {
    color: #7ee08a;
  }
  .pt.down {
    color: #ff8a7a;
  }
  .dmg {
    left: 3px;
    bottom: 3px;
    background: var(--danger);
  }
  .tok {
    right: 3px;
    top: 3px;
    font-weight: 600;
    color: var(--text-muted);
  }
  .count {
    right: 3px;
    top: 50%;
    translate: 0 -50%;
    font-size: calc(var(--fs) * 1.15);
  }
  .tapped .count {
    rotate: -90deg;
  }
  /* An ability on the stack: its source's art, tagged. */
  .abl {
    position: absolute;
    z-index: 2;
    left: 3px;
    bottom: 3px;
    padding: 0 5px;
    border-radius: 3px;
    background: var(--text);
    color: var(--surface-0);
    font-weight: 700;
    line-height: 1.45;
    pointer-events: none;
  }
  .face {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 4%;
    padding: 6%;
    border-radius: 4.8% / 3.45%;
    border: 1px solid var(--line-strong);
    background: var(--surface-2);
    color: var(--text);
    overflow: hidden;
  }
  .fn {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .art {
    flex: 1;
    min-height: 0;
    border-radius: 3px;
    background: var(--surface-0);
  }
  .ft {
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .fx {
    font-size: 0.9em;
    line-height: 1.25;
    max-height: 30%;
    overflow: hidden;
  }
  .lbl {
    position: absolute;
    z-index: 6;
    left: 50%;
    top: -9px;
    translate: -50% 0;
    padding: 0 5px;
    border-radius: 3px;
    background: var(--text);
    color: var(--surface-0);
    font-size: 10px;
    font-weight: 700;
    white-space: nowrap;
  }
</style>
