<script lang="ts">
  // One card: its image (or text), status badges, and the glow of what can be done with it.
  import { dropOptions, press } from '../lib/drag';
  import { game } from '../lib/game.svelte';
  import { settings, reducedMotion } from '../lib/settings.svelte';
  import { ui } from '../lib/ui.svelte';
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
    ui.menu = { x: Math.min(ev.clientX, innerWidth - 390), y: ev.clientY, options: sorted };
  }
  function enter(ev: MouseEvent) {
    if (opts.some((x) => x.cat === 'pick')) ui.hoverTarget = o.id;
    if (!o.name || ui.touch || ui.compact || ui.dragging) return;
    const el = ev.currentTarget as HTMLElement;
    const r = el.getBoundingClientRect();
    ui.zoom = { id: o.id, name: o.name, img: o.img, text: o.text, left: r.left + r.width / 2 > innerWidth / 2, top: r.top, el };
  }
  function leave() {
    if (ui.hoverTarget === o.id) ui.hoverTarget = null;
    ui.zoom = null;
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
      <div class="noimg"><b>{o.name}</b><br /><span class="hint">{o.types}</span><br />{o.text.slice(0, 160)}</div>
    {/if}
    {#if o.power !== null}<span class="badge pt {ptClass}">{o.power}/{o.toughness}</span>{/if}
    {#if o.damage}<span class="badge dmg">{o.damage}</span>{/if}
    {#if o.counters.length}<span class="badge ctr">{o.counters.map(([k, n]) => `${n} ${k}`).join(', ')}</span>{/if}
    {#if o.token}<span class="badge tok">token</span>{/if}
    {#if o.attacking}<span class="badge cbt">attacking</span>{/if}
    {#if o.blocking.length}<span class="badge cbt b">blocking</span>{/if}
    {#if o.ability}<span class="badge abl">ability</span>{/if}
    {#if label}<span class="stacklbl">{label}</span>{/if}
    {#if count > 1}<span class="badge count">×{count}</span>{/if}
  </div>
{/if}
