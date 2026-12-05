<script lang="ts">
  // What came and went from the stack since the player last answered, which they never saw there (no
  // one could respond, or they weren't asked): a Murder on their creature, a trigger, an ability (the
  // game's `played`, from the engine's recent events). Shown for a moment in the stack's place, the
  // card with who played it and what it targeted (as cards: a target destroyed is gone from the board;
  // one still there gets its arrow too, Arrows.svelte), then gone, as MTG Arena does. Under the pointer
  // it stays. Several at once stay a little longer each. Its own items' hover previews are CardImage's.
  import CardImage from '#lib/kit/CardImage.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import { game, type Played } from '../../lib/game.svelte';
  import { settings } from '../../lib/settings.svelte';
  import { online } from '../../net/online.svelte';

  let { band = false, shown = $bindable(false) }: { band?: boolean; shown?: boolean } = $props();

  /** How long one is shown (ms, at normal speed), how much longer each one after it in the same
   * answer, and how long the fade at its end takes. */
  const SHOW = 2600;
  const EACH = 800;
  const FADE = 450;

  const byName = $derived(new Map(game.pool.map((c) => [c.name, c])));
  const who = (seat: number) => (game.remote ? online.nameOf(seat) : m.seat_player({ n: seat + 1 }));

  // A clock while there is something to show; held (the pointer over it), time stands still for it.
  let now = $state(performance.now());
  let held = $state(false);
  let paused = 0;
  $effect(() => {
    if (!game.played.length) return;
    let last = performance.now();
    const t = setInterval(() => {
      const n = performance.now();
      if (held) paused += n - last;
      last = n;
      now = n;
    }, 100);
    return () => clearInterval(t);
  });

  const end = (p: Played) => {
    const order = game.played.filter((q) => q.at === p.at).indexOf(p);
    return p.at + paused + (SHOW + EACH * order) / Math.max(0.1, settings.animSpeed);
  };
  const items = $derived(game.played.filter((p) => now < end(p)).reverse());
  $effect(() => {
    shown = items.length > 0;
    // All of them gone: the list (and the time held) start again.
    if (!items.length && game.played.length && now > Math.max(...game.played.map(end))) {
      game.played = [];
      paused = 0;
    }
  });
  const opacity = (p: Played) => (settings.animations ? Math.min(1, Math.max(0, (end(p) - now) / FADE)) : 1);
  /** A player target ("pN") by the name the table uses for them; a card by its name. */
  const targetName = (id: string, name: string) => (/^p\d+$/.test(id) ? who(Number(id.slice(1))) : name);
  const line = (p: Played) => {
    const player = who(p.r.who ?? 0);
    return p.r.kind === 'cast' ? m.played_cast({ player }) : p.r.kind === 'activate' ? m.played_activated({ player }) : m.played_triggered();
  };
</script>

{#if items.length}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <section class="played" class:band aria-label={m.played_title()} onpointerenter={() => (held = true)} onpointerleave={() => (held = false)}>
    <h3>{m.played_title()}</h3>
    {#each items as p (p.key)}
      {@const c = byName.get(p.r.name ?? '')}
      <div class="item" style:opacity={opacity(p)}>
        <div class="card" data-id="played{p.key}">
          <CardImage img={c?.img} name={p.r.name ?? ''} types={c?.types} text={c?.text} />
        </div>
        <div class="t">
          <b>{p.r.name}</b>
          <span class="by">{line(p)}</span>
          {#if p.r.targets?.length}
            <ul class="to" aria-label="Targets">
              {#each p.r.targets as t, i (i)}
                {@const id = p.r.ids[i + 1] ?? ''}
                {@const tc = byName.get(t)}
                <li>
                  {#if tc}<span class="thumb"><CardImage img={tc.img} name={t} types={tc.types} text={tc.text} /></span>{/if}
                  <span class="tn">{targetName(id, t)}</span>
                </li>
              {/each}
            </ul>
          {/if}
        </div>
      </div>
    {/each}
  </section>
{/if}

<style>
  .played {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  h3 {
    margin: 0;
    font-size: var(--fs-s);
    font-weight: 600;
    color: var(--text-muted);
  }
  /* As the stack's top object is shown (StackPanel.svelte), a little smaller: the card, then what it
     is, who played it, what it targeted. */
  .item {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-1);
    text-align: center;
  }
  .card {
    inline-size: min(100%, 28cqb * 63 / 88);
  }
  .t {
    display: flex;
    flex-direction: column;
    align-items: center;
    min-inline-size: 0;
  }
  b {
    font-size: var(--fs-m);
    font-weight: 600;
  }
  .by {
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  .to {
    list-style: none;
    margin: var(--sp-1) 0 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--sp-1) var(--sp-2);
  }
  .to li {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    font-size: var(--fs-s);
  }
  .to li::before {
    content: '→';
    color: #e5484d;
    font-weight: 700;
  }
  .thumb {
    inline-size: 2rem;
  }
  .tn {
    font-weight: 600;
  }

  /* The band (a narrow board, StackPanel.svelte): one line, thumbnails. */
  .band,
  .band .item,
  .band .t {
    flex-direction: row;
    align-items: center;
    white-space: nowrap;
  }
  .band .card,
  .band .thumb {
    inline-size: 1.25rem;
  }
  .band .by {
    display: none;
  }
  .band b {
    font-size: var(--fs-s);
  }
  .band .to {
    margin: 0 0 0 var(--sp-1);
    flex-wrap: nowrap;
  }
</style>
