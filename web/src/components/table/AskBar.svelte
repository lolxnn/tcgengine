<script lang="ts">
  // Beside the hand: what is asked now, and its answers. Cards are clicked on the table; the rest
  // is here (the main answer on Space, passing to the end of the turn, loose options, cards from
  // hidden zones, the cost still owed). The logic is lib/ask.
  import Button from '#lib/kit/Button.svelte';
  import ManaCost from '#lib/kit/ManaCost.svelte';
  import TextInput from '#lib/kit/TextInput.svelte';
  import Picker from '../Picker.svelte';
  import { Ask, LONG } from '../../lib/ask.svelte';
  import { outcomeText } from '../../lib/format';
  import { game } from '../../lib/game.svelte';
  import { ui } from '../../lib/ui.svelte';
  import { online } from '../../net/online.svelte';

  const a = new Ask();
  const s = $derived(a.s);
  const p = $derived(a.p);
  const who = (seat: number) => (game.remote ? online.nameOf(seat) : `Player ${seat + 1}`);
</script>

<div class="ask">
  {#if game.history}
    <p>Watching the game<small>Play stops while you watch. ← → step, Space plays. The game continues from where you left it.</small></p>
    <div class="btns"><Button variant="primary" kbd="Esc" onclick={() => game.exitHistory()}>Back to the game</Button></div>
  {:else if !s}
    <div class="btns"><Button variant="primary" kbd="N" onclick={() => (ui.newGame = true)}>New game</Button></div>
  {:else if !p}
    <p>Game over<small>{outcomeText(s.outcome)}</small></p>
    <div class="btns">
      <Button onclick={() => (ui.summary = true)}>Summary</Button>
      <Button variant="primary" kbd="N" onclick={() => (ui.newGame = true)}>New game</Button>
    </div>
  {:else if game.passTurn && p.decider === game.passTurn.seat}
    <p>Passing to the end of the turn…<small>Stops if anything goes on the stack or you need to decide something.</small></p>
    <div class="btns"><Button onclick={() => (game.passTurn = null)}>Stop passing</Button></div>
  {:else if game.othersDecide || game.computerDecides}
    <p class="wait">
      {who(p.decider)} is deciding<span class="dots"><i>.</i><i>.</i><i>.</i></span>
      <small>{game.computerDecides && game.aiIntent && game.aiSeat === p.decider ? game.aiIntent : p.kind}</small>
    </p>
  {:else}
    <p>
      {#if a.responding || p.for !== p.decider}<span class="for">{who(p.decider)}{p.for !== p.decider ? ` (for ${who(p.for)})` : ''}:</span>{/if}
      {a.question}<small>{a.hint}</small>
    </p>
    {#if p.frame}
      <!-- Shown in the choice dialog (ChoiceDialog.svelte). -->
      <div class="btns"><Button variant="primary" onclick={() => (ui.dialogHidden = null)}>Show the choice</Button></div>
    {:else}
      {#if s.owed}
        <div class="cost">
          <span>Still to pay <ManaCost cost={s.owed} size="18px" /></span>
          {#if a.pool}<span>In your pool <ManaCost cost={a.pool} size="18px" /></span>{/if}
          {#if a.sources}<small>{a.sources} mana source{a.sources > 1 ? 's' : ''} can still help: they are outlined.</small>{/if}
        </div>
      {/if}
      {#if p.cards?.length}
        <div class="pick"><Picker cards={p.cards} options={a.pickOpts} /></div>
      {/if}
      {#if a.loose.length > LONG}
        <TextInput placeholder="Search {a.loose.length} choices…" bind:value={a.search} />
      {/if}
      {#if a.shownLoose.length}
        <div class="opts">
          {#each a.shownLoose as o (o.i)}<Button size="s" onclick={() => game.respond(o.i)}>{o.label}</Button>{/each}
        </div>
      {:else if a.loose.length > LONG}
        <small>Nothing matches "{a.search}".</small>
      {/if}
      <div class="btns">
        {#if a.canPassTurn}
          <Button onclick={() => game.startPassTurn()} disabled={game.locked || !!game.passTurn} title="Pass until the end of the turn; stops if anything goes on the stack (hold Space)">End of turn</Button>
        {/if}
        {#if a.primary}
          <Button variant="primary" kbd="Space" onclick={() => game.respond(a.primary!.i)}>{p.type === 'priority' && s.stack.length ? 'Let it resolve' : a.primaryLabel}</Button>
        {/if}
      </div>
    {/if}
  {/if}
</div>

<style>
  .ask {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 10px;
    min-height: 0;
    max-height: 100%;
    overflow-y: auto;
    scrollbar-width: thin;
  }
  p {
    margin: 0;
    font-size: 14px;
    line-height: 1.4;
  }
  small {
    display: block;
    color: var(--text-muted);
    font-size: var(--fs-s);
    margin-top: 2px;
  }
  .for {
    color: var(--text-muted);
    margin-right: 4px;
  }
  .btns {
    display: flex;
    gap: 8px;
  }
  .btns > :global(*) {
    flex: 1;
    height: 40px;
  }
  .opts {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    max-height: 120px;
    overflow-y: auto;
  }
  .cost {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 14px;
    padding: 6px 8px;
    border: 1px dashed var(--line-strong);
    border-radius: 7px;
    font-size: var(--fs-s);
    color: var(--text-muted);
  }
  .cost small {
    width: 100%;
    margin: 0;
  }
  .pick {
    max-height: 150px;
    overflow-y: auto;
  }
  .dots i {
    font-style: normal;
    animation: blink 1.2s infinite;
  }
  .dots i:nth-child(2) {
    animation-delay: 0.2s;
  }
  .dots i:nth-child(3) {
    animation-delay: 0.4s;
  }
  @keyframes blink {
    0%,
    100% {
      opacity: 0.2;
    }
    50% {
      opacity: 1;
    }
  }
</style>
