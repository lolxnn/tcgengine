<script lang="ts">
  // The online lobby: your name and deck, the room's link, who is here, Start. (Its deck choice
  // becomes the setup's in docs/architectures/web.md phase 5.)
  import { renderSVG } from 'uqr';
  import Button from '#lib/kit/Button.svelte';
  import Checkbox from '#lib/kit/Checkbox.svelte';
  import Dialog from '#lib/kit/Dialog.svelte';
  import Field from '#lib/kit/Field.svelte';
  import Select from '#lib/kit/Select.svelte';
  import TextArea from '#lib/kit/TextArea.svelte';
  import TextInput from '#lib/kit/TextInput.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import CommanderPick from './CommanderPick.svelte';
  import NetDebug from './NetDebug.svelte';
  import { game } from '../lib/game.svelte';
  import { commandersOf, deckSize, parseDeck } from '../lib/decks.svelte';
  import { library, PRESET_DECKS, textOf } from '../lib/store/library.svelte';
  import { ui } from '../lib/ui.svelte';
  import { online } from '../net/online.svelte';

  const invited = $derived(/^#room=([\w-]+)$/.exec(location.hash)?.[1] ?? '');
  // The deck: the library's newest of yours, else the first preset; another picked from the library
  // (docs/architectures/web.md §4.2), or random, or typed.
  let deck = $state(textOf(PRESET_DECKS[0]));
  void library.refresh().then(() => {
    if (library.list[0] && deck === textOf(PRESET_DECKS[0])) deck = textOf(library.list[0]);
  });
  const deckOptions = $derived<[string, string][]>([
    ...library.list.map((d): [string, string] => [d.id, m.setup_yours({ name: d.name })]),
    ...PRESET_DECKS.map((d): [string, string] => [d.id, m.setup_preset({ name: d.name })]),
  ]);
  let copied = $state(false);
  const known = $derived(new Set(game.pool.map((c) => c.name)));
  const unknown = $derived(
    [...parseDeck(deck).keys()].filter((n) => !known.has(n) && !/^(Plains|Island|Swamp|Mountain|Forest)$/.test(n)),
  );

  // The room's link, to scan with the other player's phone.
  const qr = $derived(online.roomId ? renderSVG(online.link, { border: 3 }) : '');

  let preset = $state('');
  $effect(() => {
    const id = preset;
    if (!id) return;
    void library.get(id).then((d) => {
      if (d) deck = textOf(d);
    });
    preset = '';
  });
  async function copy() {
    try {
      await navigator.clipboard.writeText(online.link);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch {
      game.showError(m.online_copy_blocked());
    }
  }
  // The board takes over when the game starts.
  let was = online.stage;
  $effect(() => {
    if (online.stage === 'playing' && was !== 'playing') ui.online = false;
    was = online.stage;
  });
  const close = () => (ui.online = false);
  // How a player's data reaches this page, and why someone couldn't join (net/room.ts).
  const ROUTES = { direct: m.online_route_direct, turn: m.online_route_turn };
  const choosing = $derived(online.stage === 'off' || online.stage === 'joining');
</script>

{#snippet footer()}
  {#if choosing}
    <Button
      id="online-go"
      variant="primary"
      busy={online.stage === 'joining'}
      disabled={game.loading || !!unknown.length}
      onclick={() => (invited ? online.join(invited, deck) : online.create(deck))}
    >
      {online.stage === 'joining' ? m.online_connecting() : invited ? m.online_join() : m.online_create()}
    </Button>
    <Button variant="quiet" onclick={close}>{m.common_cancel()}</Button>
  {:else}
    <!-- Only the room leader starts (multiplayer.md section 1); the others are told whom they wait for. -->
    {#if online.leader === online.me}
      <Button id="online-start" variant="primary" disabled={!!online.blocked} onclick={() => online.start()}>
        {online.stage === 'playing' ? m.online_start_another() : m.online_start()}
      </Button>
    {/if}
    <Button onclick={close}>{m.common_close()}</Button>
    <Button variant="danger" onclick={() => online.leave()}>{m.online_leave()}</Button>
  {/if}
{/snippet}

<Dialog title={m.online_title()} size="m" full onclose={close} {footer}>
  {#if choosing}
    <div class="row">
      <Field label={m.online_name()} id="online-name">
        <TextInput id="online-name" bind:value={online.name} maxlength={24} />
      </Field>
    </div>
    <div class="row">
      <Select bind:value={preset} placeholder={m.online_deck_pick()} options={deckOptions} />
      <Button size="s" onclick={() => (deck = game.randomDeck())}>{m.online_random()}</Button>
      <Button size="s" title={m.online_random_commander_title()} onclick={() => (deck = game.randomDeck(true))}>{m.online_random_commander()}</Button>
    </div>
    <Field label={m.online_deck()} id="online-deck">
      <TextArea id="online-deck" mono rows={10} bind:value={deck} />
    </Field>
    <CommanderPick bind:text={deck} />
    <p class="hint">
      {m.online_cards({ count: deckSize(parseDeck(deck)) })}{#if unknown.length} · <span class="warn">{m.online_cant_play({ cards: unknown.join(', ') })}</span>{/if}
    </p>
    {#if online.error}<p class="warn">{online.error}</p>{/if}
    {#if online.oldRoom}<Button size="s" onclick={() => void online.deleteOldRoom(deck)}>{m.online_old_room_delete()}</Button>{/if}
    <p class="hint">{m.online_privacy()}</p>
  {:else}
    <div class="row">
      <TextInput readonly value={online.link} aria-label={m.online_link()} />
      <Button onclick={copy}>{copied ? m.online_copied() : m.online_copy()}</Button>
    </div>
    <!-- (Until someone has joined.) -->
    {#if online.members.length < 2}<div class="qr" role="img" aria-label={m.online_qr()}>{@html qr}</div>{/if}
    <!-- The seats of the next game in turn order, then who watches, then who is away. -->
    <ul>
      {#each [...online.present, ...online.members.filter(([id]) => !online.present.some(([p]) => p === id))] as [id, mem] (id)}
        {@const seat = online.players.findIndex(([p]) => p === id)}
        {@const here = online.present.some(([p]) => p === id)}
        <li>
          <span class="dot" class:on={here}></span>
          <span class="seat c{Math.max(0, seat)}">{seat >= 0 ? m.online_seat({ n: seat + 1 }) : here ? m.online_watching() : m.online_away()}</span>
          <b>{id === online.me ? m.online_you({ name: mem.name }) : mem.name}</b>
          {#if id === online.leader}<span class="hint">· {m.online_leader()}</span>{/if}
          <span class="hint">{m.online_cards({ count: deckSize(parseDeck(mem.deck)) })}{#each commandersOf(mem.deck) as c (c)} · ♛ {c}{/each}</span>
          {#if here && id !== online.me}
            {@const p = online.net?.peers.find((x) => x.user === id)}
            <span class="hint route" data-route={p?.route ?? ''}>
              · {p?.route ? ROUTES[p.route]() : m.online_route_connecting()}{#if p?.rtt !== undefined}, {m.online_rtt({ ms: p.rtt })}{/if}
            </span>
          {/if}
        </li>
      {/each}
    </ul>
    {#if online.unreachable}<p class="warn" id="online-unreachable">{online.unreachableText}</p>{/if}
    {#if online.net && online.net.ice !== 'all'}
      <p class="hint">{m.online_ice_forced({ mode: online.net.ice === 'relay' ? m.online_ice_relay() : m.online_ice_host() })}</p>
    {/if}
    <!-- A development aid, to be removed: this line and the component. -->
    <NetDebug />
    <Checkbox
      checked={!!online.members.find(([id]) => id === online.me)?.[1].watch}
      onchange={(e) => online.setWatch(e.currentTarget.checked)}
      label={m.online_watch()}
    />
    <p class="hint">{m.online_seats_hint()}</p>
    {#if online.blocked}<p class="hint">{online.blocked}</p>
    {:else if online.leader !== online.me}<p class="hint">{m.online_wait_leader({ name: online.present[0]?.[1].name ?? '' })}</p>{/if}
  {/if}
</Dialog>

<style>
  .row {
    display: flex;
    gap: var(--sp-2);
    align-items: end;
    flex-wrap: wrap;
    margin: 0 0 var(--sp-3);
  }
  .row > :global(:first-child) {
    flex: 1;
    min-width: 200px;
  }
  p {
    margin: var(--sp-2) 0;
  }
  .hint {
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  .warn {
    color: var(--danger);
  }
  .qr {
    width: min(220px, 55vh, 70vw);
    margin: var(--sp-2) auto;
    border-radius: var(--radius-m);
    overflow: hidden;
  }
  .qr > :global(svg) {
    display: block;
    width: 100%;
    height: auto;
  }
  ul {
    list-style: none;
    padding: 0;
    margin: var(--sp-3) 0;
  }
  li {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) 0;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--line-strong);
  }
  .dot.on {
    background: var(--ok);
  }
  /* The seat, in its color, a fixed width so the names line up. */
  .seat {
    min-inline-size: 5.5rem;
    font-size: var(--fs-s);
    font-weight: 600;
  }
  li {
    flex-wrap: wrap;
  }
</style>
