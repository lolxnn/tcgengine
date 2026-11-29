<script lang="ts">
  // A player: who they are, their life, their zones (buttons that show the cards; where cards fly to
  // and from, `data-zone`), their mana and what marks them (commander damage taken, poison, other
  // counters). It costs what its content needs, never a band (docs/architectures/web.md §6.4, "The
  // table's regions"): one markup, two forms, as the pane's shape says (`--ph-axis`, decided by Seat.svelte):
  // - the line (most panes): the name and a second line (the commander, the marks, what the computer
  //   is doing), the life, the zones, the mana, side by side; the name gives way first, then what
  //   doesn't fit goes to a second line (a line never scrolls: a bar under every header was clutter);
  // - the strip (a pane more than twice as wide as tall: your seat on a desktop): one column at the
  //   pane's start edge, the avatar (the name, the commander and the marks in its tooltip), the life,
  //   one zone a line, the mana, the marks as short badges; it scrolls down if the pane is shorter.
  import { m } from '#lib/paraglide/messages.js';
  import Avatar from '#lib/kit/Avatar.svelte';
  import { cssValue } from '#lib/kit/cssValue.svelte.ts';
  import ManaPool from '#lib/kit/ManaPool.svelte';
  import Scroller from '#lib/kit/Scroller.svelte';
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
    ...taken.map(([n, d]) => ({
      text: m.seat_cmd_damage({ name: n, n: d }),
      short: m.seat_cmd_damage_short({ n: d }),
      title: m.seat_cmd_damage_title({ name: n }),
      poison: false,
    })),
    ...p.counters.map(([k, n]) => ({
      text: k === 'poison' ? m.seat_poison({ n }) : `${k} ${n}`,
      short: k === 'poison' ? m.seat_poison_short({ n }) : `${k.slice(0, 3)} ${n}`,
      title: '',
      poison: k === 'poison',
    })),
    ...(p.blessed ? [{ text: m.seat_blessing(), short: m.seat_blessing_short(), title: m.seat_blessing(), poison: false }] : []),
  ]);
  const intent = $derived(computer && deciding && game.aiSeat === seat ? game.aiIntent : '');
  const second = $derived(intent || (marks.length ? '' : p.commanders.map(([, n]) => n).join(' & ') || (computer ? m.seat_computer() : '')));
  // Everything about who they are, in one tooltip (the strip shows only the avatar).
  const about = $derived(
    [name, p.lost ? m.seat_lost() : '', deciding ? m.seat_deciding() : '', second, ...marks.map((x) => x.text)].filter(Boolean).join(' · '),
  );

  // The command zone: its first commander's card and tax (903.8), or how many objects are there.
  const cmd = $derived(p.command.find((o) => p.commanders.some(([k]) => String(k) === String(o.key))) ?? p.command[0]);
  const tax = $derived(cmd ? (p.commanders.find(([k]) => String(k) === String(cmd.key))?.[2] ?? 0) : 0);
  const castable = $derived(p.command.some((o) => (game.byObj[o.id] ?? []).length > 0));

  // The form: CSS decides by the pane's shape; the scrolling follows it.
  let el = $state<HTMLElement>();
  const form = cssValue(() => el, '--ph-axis', 'x');
  const strip = $derived(form.value === 'y');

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
  bind:this={el}
  class="ph"
  class:strip
  class:deciding
  class:active={s.active === seat}
  class:lost={p.lost}
  class:aimed
  onclick={(e) => declare.aim('p' + seat) && e.stopPropagation()}
  onmouseenter={() => aimed && (ui.hoverTarget = 'p' + seat)}
  onmouseleave={() => ui.hoverTarget === 'p' + seat && (ui.hoverTarget = null)}
>
  {#if strip}
    <Scroller axis="y" class="in">{@render content()}</Scroller>
  {:else}
    <div class="in line">{@render content()}</div>
  {/if}
</header>

{#snippet content()}
    <div class="who" title={about}>
      <Avatar name={about} initial={game.remote ? '' : String(seat + 1)} size={28} />
      <span class="ident">
        <span class="n">{#if deciding}<i class="dot" title={m.seat_deciding()}></i>{/if}{name}{#if p.lost}<em>{m.seat_lost()}</em>{/if}</span>
        {#if second || marks.length}
          <span class="c">
            {#if second}{second}{:else}{#each marks as mk, i (i)}{#if i}{' · '}{/if}<span class="mk" class:poison={mk.poison} title={mk.title}>{mk.text}</span>{/each}{/if}
          </span>
        {/if}
      </span>
    </div>
    <Life {seat} />
    <div class="zones">
      <ZoneButton
        variant="bare"
        icon="library"
        label={p.top.length ? m.seat_top({ name: p.top[0].name ?? '' }) : m.zone_library()}
        count={p.library}
        zone="lib{seat}"
        onclick={(e) => p.top.length && show(e, m.zone_library(), p.top)}
      />
      <ZoneButton variant="bare" icon="hand" label={m.zone_hand()} count={p.hand.length} zone="hand{seat}" onclick={(e) => p.hand.some((o) => o.name) && show(e, m.zone_hand(), p.hand)} />
      <ZoneButton variant="bare" icon="grave" label={m.zone_graveyard()} count={p.graveyard.length} zone="gy{seat}" onclick={(e) => show(e, m.zone_graveyard(), p.graveyard)} />
      <ZoneButton variant="bare" icon="exile" label={m.zone_exile()} count={exile.length} zone="exile{seat}" onclick={(e) => show(e, m.zone_exile(), exile)} />
      {#if p.command.length}
        <ZoneButton
          variant="bare"
          icon="command"
          label={cmd ? m.zone_command_title({ name: cmd.name ?? '' }) + ' · ' + m.zone_command({ tax }) : m.zone_command({ tax })}
          count={p.commanders.length ? `+${tax}` : p.command.length}
          active={castable}
          zone="cmd{seat}"
          onclick={(e) => show(e, m.zone_command({ tax }), p.command)}
        />
      {/if}
    </div>
    <ManaPool variant="counts" pool={p.pool} restricted={p.restricted} size="1rem" />
    {#if marks.length}
      <span class="marks">
        {#each marks as mk, i (i)}<span class="badge" class:poison={mk.poison} title={mk.title || mk.text}>{mk.short}</span>{/each}
      </span>
    {/if}
{/snippet}

<style>
  /* The form is the pane's decision (`--ph-axis`, inherited from Seat.svelte, which places the header
     by it): x the line, y the strip; read by script for the scroll's axis and the class (`cssValue`).
     A shorter pane (a phone's) has the line: a strip there would scroll its zones out of sight; with
     mana, the strip may still scroll (it comes and goes). */
  .ph {
    display: grid;
    min-inline-size: 0;
    min-block-size: 0;
    flex: none;
  }
  .ph > :global(.in) {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  /* The line doesn't scroll: what doesn't fit beside the name (cut to 4.5rem first) goes to a second
     line, the mana first (it comes and goes), then the zones. */
  .ph > .line {
    flex-wrap: wrap;
    gap: 2px var(--sp-1);
  }
  .line .who {
    flex: 1 1 4.5rem;
  }
  /* In the line, the name says who (the avatar would repeat it: hidden); it keeps 4.5rem, then is cut
     short; past that the line scrolls. */
  .who {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-inline-size: 4.5rem;
    flex: 0 1 auto;
  }
  .who > :global(.avatar) {
    display: none;
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
    flex: none;
  }
  .ident {
    min-inline-size: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .n {
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
    line-height: 1.15;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .c {
    color: var(--text-muted);
    font-size: var(--fs-s);
    line-height: 1.2;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .mk {
    color: var(--text);
  }
  .poison {
    color: #6fcf6f;
  }
  em {
    font-style: normal;
    color: var(--danger);
    font-size: var(--fs-s);
  }
  .zones {
    display: flex;
    flex: none;
    gap: 2px;
  }
  .ph > :global(.in > *) {
    flex: none;
  }
  .ph .who {
    flex: 0 1 auto;
  }
  .marks {
    display: none;
  }
  /* Deciding now: a dot before the name in the line, a ring around the avatar in the strip. */
  .deciding .who > :global(.avatar) {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .lost {
    opacity: 0.55;
  }
  .lost .n {
    text-decoration: line-through;
  }
  /* A player a chosen creature can attack: ringed like any target, the pointer says so. */
  .ph.aimed {
    border-radius: var(--radius-m);
    outline: 2px solid var(--pick);
    cursor: pointer;
  }

  /* A narrow pane (a phone's): one line, about 2rem (web.md §6.4, "Phones"). The second line goes (the
     commander's name in the tooltip, what the computer does in the ask bar), the marks become short
     badges, the name is cut short; only the mana, while there is some, may take a second line. */
  @container pane (inline-size < 30rem) {
    .line .c {
      display: none;
    }
    .line .who {
      flex: 1 1 0;
      min-inline-size: 2.5rem;
    }
    .line .marks {
      display: flex;
      gap: var(--sp-1);
    }
  }

  /* The strip: one column, as narrow as its widest line (a zone's count); the name and the second
     line go to the avatar's tooltip, the marks to short badges. */
  /* 3.5rem: two kinds of mana a line (three lines for all six), the zones' longest count. */
  .ph.strip {
    min-inline-size: 3.5rem;
  }
  .strip > :global(.in) {
    flex-direction: column;
    align-items: center;
    gap: var(--sp-1);
    padding-block: var(--sp-1);
  }
  .strip .who {
    min-inline-size: 0;
  }
  .strip .who > :global(.avatar) {
    display: inline-grid;
  }
  .strip .ident {
    display: none;
  }
  .strip .zones {
    flex-direction: column;
    align-items: stretch;
  }
  /* The mana wraps within the strip's width (the zones' and the life's), never widens it. */
  .strip > :global(.in > .pool) {
    contain: inline-size;
    inline-size: 100%;
  }
  .strip .marks {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
  }
  .badge {
    font-size: var(--fs-s);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
</style>
