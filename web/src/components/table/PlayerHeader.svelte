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
  import { online } from '../../net/online.svelte';
  import type { Obj, Seat } from '../../lib/types';

  let { seat, below = false }: { seat: Seat; below?: boolean } = $props();

  const s = $derived(game.state!);
  const p = $derived(s.players[seat]);
  const computer = $derived(game.isComputer(seat));
  const deciding = $derived(s.pending?.decider === seat);
  const name = $derived(game.remote ? online.nameOf(seat) : m.seat_player({ n: seat + 1 }));
  const exile = $derived(s.exile.filter((o) => o.controller === seat));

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
    ui.menu = { x: Math.min(r.left, innerWidth - 400), y: below ? Math.max(12, r.top - 320) : r.bottom + 6, title, cards };
  }
</script>

<header class="ph" class:deciding class:active={s.active === seat} class:lost={p.lost}>
  <Avatar {name} initial={game.remote ? '' : String(seat + 1)} />
  <div class="ident">
    <span class="n">{name}{#if deciding}<i class="dot" title={m.seat_deciding()}></i>{/if}{#if p.lost}<em>{m.seat_lost()}</em>{/if}</span>
    <span class="c" title={second || marks.map((x) => x.title || x.text).join(', ')}>
      {#if second}{second}{:else}{#each marks as mk, i (i)}{#if i}{' · '}{/if}<span class="mk" class:poison={mk.poison} title={mk.title}>{mk.text}</span>{/each}{/if}
    </span>
  </div>
  <span class="grow"></span>
  <ManaPool pool={p.pool} size="20px" />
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
  .ph {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    flex: none;
    height: 36px;
  }
  .ident {
    min-width: 72px;
    flex: 0 1 auto;
    overflow: hidden;
  }
  .n {
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
    font-size: 14px;
    line-height: 18px;
    white-space: nowrap;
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
  .grow {
    flex: 1 1 0;
    min-width: 0;
  }
  .zones {
    display: flex;
    gap: 4px;
    flex: none;
  }
  /* A narrow pane: the zones on a line of their own. */
  @container (max-width: 340px) {
    .ph {
      flex-wrap: wrap;
      height: auto;
      row-gap: 6px;
    }
    .zones {
      order: 5;
      width: 100%;
    }
    .grow {
      display: none;
    }
    .ident {
      flex: 1;
    }
  }
</style>
