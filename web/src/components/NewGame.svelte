<script lang="ts">
  // A new game (docs/architectures/web.md §4.3): the seats in turn order, two to six, each with who
  // plays it and a deck from the library (yours or a preset) or a random one. Decks are built on
  // /decks; pasting a list is that page's Import, never a text area here. Folded away: the seed.
  import { resolve } from '$app/paths';
  import Button from '#lib/kit/Button.svelte';
  import Dialog from '#lib/kit/Dialog.svelte';
  import IconButton from '#lib/kit/IconButton.svelte';
  import NumberInput from '#lib/kit/NumberInput.svelte';
  import Select from '#lib/kit/Select.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import { game } from '../lib/game.svelte';
  import { MAX_SEATS, MIN_SEATS, RANDOM, RANDOM_COMMANDER, setup } from '../lib/setup.svelte';
  import { library, PRESET_DECKS, textOf } from '../lib/store/library.svelte';
  import { saved } from '../lib/store/saved.svelte';
  import { ui } from '../lib/ui.svelte';

  void library.refresh();

  let seed = $state<number | null>(Math.floor(Math.random() * 1e6));
  let busy = $state(false);

  const WHO: [string, string][] = [
    ['local', m.setup_who_local()],
    ['computer', m.setup_who_computer()],
    ['random', m.setup_who_random()],
  ];
  const decks = $derived<[string, string][]>([
    [RANDOM, m.setup_random()],
    [RANDOM_COMMANDER, m.setup_random_commander()],
    ...library.list.map((d): [string, string] => [d.id, m.setup_yours({ name: d.name })]),
    ...PRESET_DECKS.map((d): [string, string] => [d.id, m.setup_preset({ name: d.name })]),
  ]);

  async function start() {
    busy = true;
    try {
      const seats: { deck: string; who: (typeof setup.seats)[number]['who'] }[] = [];
      for (const [i, s] of setup.seats.entries()) {
        let text = '';
        if (s.deck === RANDOM) text = game.randomDeck();
        else if (s.deck === RANDOM_COMMANDER) text = game.randomDeck(true);
        else {
          const d = await library.get(s.deck);
          if (!d) return game.showError(m.setup_missing({ n: i + 1 }));
          text = textOf(d);
        }
        seats.push({ deck: text, who: s.who });
      }
      setup.save();
      saved.nextDecks = setup.seats.map((s) => (s.deck === RANDOM || s.deck === RANDOM_COMMANDER ? '' : s.deck));
      if (game.newGame(seed || 1, seats)) ui.newGame = false;
    } finally {
      busy = false;
    }
  }
</script>

<Dialog title={m.newgame_title()} size="m" onclose={() => (ui.newGame = false)}>
  <ol class="seats">
    {#each setup.seats as s, i (i)}
      <li class="seat">
        <span class="n c{i}">{m.seat_player({ n: i + 1 })}</span>
        <Select aria-label={m.setup_who({ n: i + 1 })} bind:value={s.who} onchange={() => setup.save()} options={WHO} />
        <span class="deck"><Select aria-label={m.setup_deck({ n: i + 1 })} bind:value={s.deck} onchange={() => setup.save()} options={decks} /></span>
        {#if setup.seats.length > MIN_SEATS}
          <IconButton label={m.setup_remove({ n: i + 1 })} onclick={() => setup.remove(i)}>×</IconButton>
        {/if}
      </li>
    {/each}
  </ol>
  <div class="row">
    {#if setup.seats.length < MAX_SEATS}<Button size="s" onclick={() => setup.add()}>{m.setup_add()}</Button>{/if}
    <a class="link" href={resolve('/decks')} onclick={() => (ui.newGame = false)}>{m.setup_edit_decks()} →</a>
  </div>
  <p class="hint">{m.setup_hint()}</p>
  <details>
    <summary>{m.setup_advanced()}</summary>
    <label class="seed">{m.setup_seed()} <NumberInput bind:value={seed} /></label>
  </details>

  {#snippet footer()}
    <Button variant="primary" busy={busy} disabled={game.loading} onclick={start}>{m.setup_start()}</Button>
    <Button variant="quiet" onclick={() => (ui.newGame = false)}>{m.common_cancel()}</Button>
    <span class="grow"></span>
    <Button
      variant="quiet"
      onclick={() => {
        ui.newGame = false;
        ui.online = true;
      }}>{m.setup_online()}</Button
    >
  {/snippet}
</Dialog>

<style>
  .seats {
    display: grid;
    gap: var(--sp-2);
    margin: 0 0 var(--sp-3);
    padding: 0;
    list-style: none;
  }
  /* A seat: its name, who plays it, its deck (the widest), remove. Wraps on a narrow dialog. */
  .seat {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .n {
    min-inline-size: 5.5rem;
    font-weight: 600;
  }
  .deck {
    flex: 1 1 14rem;
    min-inline-size: 0;
    display: grid;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-3);
  }
  .link {
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  .link:hover {
    color: var(--text);
  }
  .hint {
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  summary {
    cursor: pointer;
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  .seed {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    margin-block-start: var(--sp-2);
  }
  .grow {
    flex: 1;
  }
</style>
