<script lang="ts">
  // A player in one line: avatar, name and a second line (what marks them: commander damage taken,
  // poison, other counters; else their commander), their zones, mana pool and life. The zones are
  // buttons that show the cards; they are where cards fly to and from (`data-zone`).
  import { m } from '#lib/paraglide/messages.js';
  import Avatar from '#lib/kit/Avatar.svelte';
  import ManaPool from '#lib/kit/ManaPool.svelte';
  import ZoneButton from '#lib/kit/ZoneButton.svelte';
  import Life from './Life.svelte';
  import { game } from '../../lib/game.svelte';
  import { ui } from '../../lib/ui.svelte';
  import { declare } from '../../lib/declare.svelte';
  import { online } from '../../net/online.svelte';
  import type { Obj, Seat } from '../../lib/types';

  let { seat, below = false }: { seat: Seat; below?: boolean } = $props();

  const s = $derived(game.state!);
  const p = $derived(s.players[seat]);
  const computer = $derived(game.isComputer(seat));
  const deciding = $derived(s.pending?.decider === seat);
  const name = $derived(game.remote ? online.nameOf(seat) : m.seat_player({ n: seat + 1 }));
  const exile = $derived(s.exile.filter((o) => o.controller === seat));
  const aimed = $derived(declare.targets.has('p' + seat));

  // 903.10a: the combat damage each commander has dealt to this player.
  const taken = $derived(
    s.players
      .flatMap((o) => o.commanders.map(([, n, , d]) => [n, d.find(([to]) => to === seat)?.[1] ?? 0] as const))
      .filter(([, n]) => n > 0),
  );
  const marks = $derived([
    ...taken.map(([n, d]) => ({ text: m.seat_cmd_damage({ name: n, n: d }), title: m.seat_cmd_damage_title({ name: n }), poison: false })),
    ...p.counters.map(([k, n]) => ({ text: k === 'poison' ? m.seat_poison({ n }) : `${k} ${n}`, title: '', poison: k === 'poison' })),
    ...(p.blessed ? [{ text: m.seat_blessing(), title: '', poison: false }] : []),
  ]);
  const intent = $derived(computer && deciding && game.aiSeat === seat ? game.aiIntent : '');
  const second = $derived(intent || (marks.length ? '' : p.commanders.map(([, n]) => n).join(' & ') || (computer ? m.seat_computer() : '')));

  // The command zone: its first commander's card and tax (903.8), or how many objects are there.
  const cmd = $derived(p.command.find((o) => p.commanders.some(([k]) => String(k) === String(o.key))) ?? p.command[0]);
  const tax = $derived(cmd ? (p.commanders.find(([k]) => String(k) === String(cmd.key))?.[2] ?? 0) : 0);
  const castable = $derived(p.command.some((o) => (game.byObj[o.id] ?? []).length > 0));

  function show(ev: MouseEvent, title: string, cards: Obj[]) {
    ev.stopPropagation();
    if (ui.compact || ui.touch) {
      ui.openSheet('card', null);
      ui.sheetCards = { title, cards };
      return;
    }
    const r = (ev.currentTarget as HTMLElement).getBoundingClientRect();
    ui.menu = { x: r.left, y: below ? r.top : r.bottom, above: below, title, cards };
  }
</script>

<!-- A creature chosen to attack aims at this player (lib/declare): the whole header takes the click
     (the life total is the keyboard's way to it). -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<header
  class="ph"
  class:deciding
  class:active={s.active === seat}
  class:lost={p.lost}
  class:aimed
  onclick={(e) => declare.aim('p' + seat) && e.stopPropagation()}
  onmouseenter={() => aimed && (ui.hoverTarget = 'p' + seat)}
  onmouseleave={() => ui.hoverTarget === 'p' + seat && (ui.hoverTarget = null)}
>
  <div class="who">
    <Avatar {name} initial={game.remote ? '' : String(seat + 1)} />
    <div class="ident">
      <span class="n">{name}{#if deciding}<i class="dot" title={m.seat_deciding()}></i>{/if}{#if p.lost}<em>{m.seat_lost()}</em>{/if}</span>
      <span class="c" title={second || marks.map((x) => x.title || x.text).join(', ')}>
        {#if second}{second}{:else}{#each marks as mk, i (i)}{#if i}{' · '}{/if}<span class="mk" class:poison={mk.poison} title={mk.title}>{mk.text}</span>{/each}{/if}
      </span>
    </div>
  </div>
  <ManaPool pool={p.pool} size="1.25rem" />
  <div class="zones">
    <ZoneButton
      icon="library"
      label={p.top.length ? m.seat_top({ name: p.top[0].name ?? '' }) : m.zone_library()}
      count={p.library}
      thumb={p.top.length ? p.top[0].img : undefined}
      zone="lib{seat}"
      onclick={(e) => p.top.length && show(e, m.zone_library(), p.top)}
    />
    <ZoneButton icon="hand" label={m.zone_hand()} count={p.hand.length} zone="hand{seat}" onclick={(e) => p.hand.some((o) => o.name) && show(e, m.zone_hand(), p.hand)} />
    <ZoneButton icon="grave" label={m.zone_graveyard()} count={p.graveyard.length} thumb={p.graveyard.at(-1)?.img ?? ''} zone="gy{seat}" onclick={(e) => show(e, m.zone_graveyard(), p.graveyard)} />
    <ZoneButton icon="exile" label={m.zone_exile()} count={exile.length} thumb={exile.at(-1)?.img ?? ''} zone="exile{seat}" onclick={(e) => show(e, m.zone_exile(), exile)} />
    {#if p.command.length}
      <ZoneButton
        icon="command"
        label={cmd ? m.zone_command_title({ name: cmd.name ?? '' }) + ' · ' + m.zone_command({ tax }) : m.zone_command({ tax })}
        count={p.commanders.length ? `+${tax}` : p.command.length}
        thumb={cmd?.img ?? ''}
        active={castable}
        zone="cmd{seat}"
        onclick={(e) => show(e, m.zone_command({ tax }), p.command)}
      />
    {/if}
  </div>
  <Life {seat} />
</header>

<style>
  /* The pane (Seat.svelte) is the container. Wide: one line, who they are on the left, then the
     mana, the zones and the life. A pane narrower than the line's content: who they are and their
     life on the first line, the zones under them (and wrapping, if even that is too wide). Beside
     the battlefield (a long thin pane): a column as wide as the zones in a line. */
  .ph {
    display: grid;
    grid-template: 'who pool zones life' auto / minmax(0, 1fr) auto auto auto;
    align-items: center;
    gap: var(--sp-2) var(--sp-3);
    min-inline-size: 0;
    flex: none;
  }
  .who {
    grid-area: who;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-inline-size: 0;
  }
  .ph > :global(.pool) {
    grid-area: pool;
  }
  .ph > :global(.life) {
    grid-area: life;
  }
  .ident {
    min-inline-size: 0;
    overflow: hidden;
  }
  .n {
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
    font-size: var(--fs-l);
    line-height: 1.15;
    white-space: nowrap;
  }
  /* A player a chosen creature can attack: ringed like any target, the pointer says so. */
  .ph.aimed {
    border-radius: var(--radius-m);
    box-shadow: 0 0 0 2px var(--pick);
    cursor: pointer;
  }
  .lost .n {
    color: var(--text-muted);
    text-decoration: line-through;
  }
  em {
    font-style: normal;
    color: var(--danger);
    font-size: var(--fs-s);
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
    flex: none;
  }
  .c {
    display: block;
    color: var(--text-muted);
    font-size: var(--fs-s);
    line-height: 16px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .mk {
    color: var(--text);
  }
  .mk.poison {
    color: #6fcf6f;
  }
  .zones {
    grid-area: zones;
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
  }
  /* A narrow pane (a phone): one line that wraps by itself, the name and life first, the zones after
     them and on a line of their own only when they don't fit; no avatar (the name says who). The
     battlefield keeps every row it can. */
  @container pane (inline-size < 34rem) {
    .ph {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: var(--sp-1) var(--sp-2);
    }
    .who {
      flex: 1 1 auto;
    }
    .who > :global(.avatar) {
      display: none;
    }
    .ph > :global(.life) {
      order: 1;
    }
    .ph > :global(.pool) {
      order: 2;
    }
    .zones {
      order: 3;
      gap: 2px;
    }
  }
  @container pane (aspect-ratio > 3) {
    /* Its width is the zones' (and the life's), never the name's or the second line's: what the
       computer says it is doing changes all the time, and the battlefield beside the header (its
       cards' size) must not change with it. The text is cut short instead. */
    .who {
      contain: inline-size;
    }
    .ph {
      grid-template:
        'who  life' auto
        'pool pool' auto
        'zones zones' auto / minmax(0, 1fr) auto;
      align-content: center;
      inline-size: max-content;
      max-inline-size: 45cqi;
      row-gap: var(--sp-1);
    }
  }
</style>
