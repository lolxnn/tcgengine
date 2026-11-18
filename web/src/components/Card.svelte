<script lang="ts">
  // One card: its image (or text), status badges, and the glow of what can be done with it.
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import type { Obj } from '../lib/types';

  let { o, extra = '', label = '', last = false }: { o: Obj; extra?: string; label?: string; last?: boolean } = $props();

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
    return `${c} ${extra}`;
  });
  // P/T against the printed values (the text's "N/N" isn't available; counters and damage are).
  const ptClass = $derived(o.counters.some(([k]) => k === '+1/+1') ? 'up' : o.counters.some(([k]) => k === '-1/-1') ? 'down' : '');

  function click(ev: MouseEvent) {
    ev.stopPropagation();
    if (!opts.length) return;
    if (opts.length === 1) return game.respond(opts[0].i);
    // Several things this card can do: a small menu (non-mana actions first).
    const sorted = [...opts].sort((a, b) => Number(a.cat === 'mana') - Number(b.cat === 'mana'));
    ui.menu = { x: Math.min(ev.clientX, innerWidth - 390), y: ev.clientY, options: sorted };
  }
  function enter(ev: MouseEvent) {
    if (opts.some((x) => x.cat === 'pick')) ui.hoverTarget = o.id;
    if (!o.name) return;
    const r = (ev.currentTarget as HTMLElement).getBoundingClientRect();
    ui.zoom = { name: o.name, img: o.img, text: o.text, left: r.left + r.width / 2 > innerWidth / 2, top: r.top };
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
    onmouseenter={enter}
    onmouseleave={leave}
    oncontextmenu={inspect}
  >
    {#if o.img}
      <img draggable="false" loading="lazy" src={o.img} alt={o.name} />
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
  </div>
{/if}
