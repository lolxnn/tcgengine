<script lang="ts">
  // The hand in its pane, fanned like cards held in a hand: each card turned a little about a point
  // below it and dropped toward the ends. Cards are as tall as the pane allows; side by side while
  // they fit, overlapping more as the hand grows (never wrapping). What you can play now is raised
  // and outlined; what you can't is dimmed (hover says why). Hovering a card lifts it out of the fan.
  // Choosing cards of the hand (a discard, a mulligan's bottom, a cost: arch: web.decisions), what can be
  // chosen is raised and ringed, what is chosen raised higher, the rest dimmed.
  // Cards are dragged from here onto the battlefield to play them.
  // After the hand, as ghosts (as MTG Arena shows them): cards you may play now from another zone
  // (the top of your library, exile, a graveyard), each labelled with where it is and what lets you
  // (lib/ask `ghostIds`: at most `GHOSTS`). They play like the hand's cards.
  import { m } from '#lib/paraglide/messages.js';
  import Card from '../Card.svelte';
  import { ghostIds } from '../../lib/ghosts';
  import { game } from '../../lib/game.svelte';
  import type { Obj, Seat } from '../../lib/types';

  let { seat, last }: { seat: Seat; last: Set<string> } = $props();
  const hand = $derived(game.state!.players[seat].hand);
  const pending = $derived(game.state?.pending);
  const ghosts = $derived.by(() => {
    const p = pending;
    if (!p || p.decider !== seat || game.history) return [];
    return ghostIds(p).flatMap((id) => {
      const c = p.cards.find((x) => x.id === id);
      if (!c) return [];
      const [zone, via, name] = p.from[id];
      const o: Obj = {
        id,
        key: `ghost-${id}`,
        name: name || c.name || null,
        img: c.img,
        text: c.text,
        types: c.types,
        tapped: false,
        damage: 0,
        power: c.power,
        toughness: c.toughness,
        controller: seat,
        counters: [],
        attached: null,
        token: false,
        ability: false,
        attacking: false,
        attacks: null,
        blocking: [],
        targets: [],
      };
      return [{ o, where: where(zone, via) }];
    });
  });
  const all = $derived(hand.length + ghosts.length);
  const mid = $derived((all - 1) / 2);

  /** Where a ghost is and what lets you play it: "Exile · Gonti, Canny Acquisitor". */
  function where(zone: string, via: string[]): string {
    const z =
      zone === 'library'
        ? m.hand_ghost_library()
        : zone === 'exile'
          ? m.hand_ghost_exile()
          : zone === 'graveyard'
            ? m.hand_ghost_graveyard()
            : m.hand_ghost_elsewhere();
    return via.length ? `${z} · ${via.join(', ')}` : z;
  }
</script>

<div class="handstrip" data-seat="bottom" style:--k={Math.max(1, all)}>
  {#each hand as o, i (o.key)}
    {@const d = i - mid}
    <div class="slot" style:--rot="{d * Math.min(3, 24 / all)}deg" style:--drop="{Math.abs(d) ** 1.6 * 1.6}px">
      <Card {o} hand last={last.has(o.id)} />
    </div>
  {/each}
  {#each ghosts as g, j (g.o.key)}
    {@const d = hand.length + j - mid}
    <div class="slot elsewhere" style:--rot="{d * Math.min(3, 24 / all)}deg" style:--drop="{Math.abs(d) ** 1.6 * 1.6}px" title={g.where}>
      <Card o={g.o} hand />
      <span class="where">{g.where}</span>
    </div>
  {/each}
</div>

<style>
  /* A size container: the hand's cards are as tall as most of it (the rest is room for the raise,
     the hover and the fan's droop), never wider than a readable maximum; they overlap when the
     row is full (below). */
  .handstrip {
    container-type: size;
    min-inline-size: 0;
    block-size: 100%;
    display: flex;
    justify-content: center;
    align-items: center;
  }
  .slot {
    --card-w: min(calc(78cqb * 63 / 88), 12rem);
    position: relative;
    rotate: var(--rot);
    translate: 0 var(--drop);
    transform-origin: 50% 120%;
    transition: rotate 0.15s, translate 0.15s, scale 0.15s;
  }
  /* Side by side with a small gap while they fit; then overlapping just enough. */
  /* The fan's outer cards lean out by up to a fifth of a card: room for them at both ends, counted
     in what the cards may take. */
  .slot {
    --lean: calc(var(--card-w) * 0.22);
  }
  .slot:first-child {
    margin-inline-start: var(--lean);
  }
  .slot:last-child {
    margin-inline-end: var(--lean);
  }
  .slot + .slot {
    margin-inline-start: min(var(--sp-1), calc((100cqi - 2 * var(--lean) - var(--k) * var(--card-w)) / (var(--k) - 1)));
  }
  /* What you can play now: raised (a tenth of a card), outlined in the accent. */
  .slot:has(:global(.card.act)),
  .slot:has(:global(.card.pick)) {
    translate: 0 calc(var(--drop) - var(--card-w) * 0.1);
  }
  /* Chosen for a choice of cards (lib/select): raised higher than what can be played or chosen. */
  .slot:has(:global(.card.chosen)) {
    translate: 0 calc(var(--drop) - var(--card-w) * 0.24);
  }
  .slot :global(.card.act) {
    box-shadow: none;
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  /* Only the player can pay for it (auto-pay found no plan): the same outline, dashed. */
  .slot :global(.card.act.manual) {
    outline-style: dashed;
  }
  /* A card from another zone: see-through, dashed, with where it is under it. */
  /* (Not `.ghost`: app-wide, `.ghost` is the copy a combat animation flies (lib/combat `ghostOf`),
     whose card is as wide as its box.) */
  .slot.elsewhere :global(.card) {
    opacity: 0.72;
  }
  .slot.elsewhere :global(.card.act) {
    outline-style: dashed;
  }
  .slot.elsewhere:hover :global(.card) {
    opacity: 1;
  }
  .where {
    position: absolute;
    inset-inline: 4%;
    inset-block-end: 4%;
    padding: 1px var(--sp-1);
    border-radius: var(--radius-s, 4px);
    background: color-mix(in srgb, var(--panel) 88%, transparent);
    color: var(--text);
    font-size: var(--fs-xs, 0.7rem);
    line-height: 1.25;
    text-align: center;
    pointer-events: none;
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }
  .slot:hover {
    rotate: 0deg;
    translate: 0 calc(var(--card-w) * -0.14);
    scale: 1.12;
    z-index: 5;
  }
</style>
