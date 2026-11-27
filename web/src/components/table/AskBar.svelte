<script lang="ts">
  // Beside the hand: what is asked now, and its answers. Cards are clicked on the table; the rest
  // is here (the main answer on Space, passing to the end of the turn, loose options, cards from
  // hidden zones, the cost still owed). The logic is lib/ask.
  import SymbolText from '#lib/kit/SymbolText.svelte';
  import Button from '#lib/kit/Button.svelte';
  import ManaCost from '#lib/kit/ManaCost.svelte';
  import TextInput from '#lib/kit/TextInput.svelte';
  import Picker from '../Picker.svelte';
  import { Ask, LONG } from '../../lib/ask.svelte';
  import { outcomeText } from '../../lib/format';
  import { game } from '../../lib/game.svelte';
  import { ui } from '../../lib/ui.svelte';
  import { online } from '../../net/online.svelte';
  import { confirmTableChoice, selection, tableChoice, usualAnswer } from '../../lib/select.svelte';

  const a = new Ask();
  const s = $derived(a.s);
  const p = $derived(a.p);
  const passing = $derived(game.passTurn?.until === 'mine' ? 'Passing to your next turn' : 'Passing to the end of the turn');
  const who = (seat: number) => (game.remote ? online.nameOf(seat) : `Player ${seat + 1}`);
  // A choice of cards made on the table (lib/select, web.md §6.5).
  const choice = $derived(tableChoice());
  const chosen = $derived(selection.ids.length);
  // A yes or no about cards on the table (keep this hand): its usual answer is the main button.
  const usual = $derived(p ? usualAnswer(p.options) : undefined);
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
    <p>{passing}…<small>Stops if anything goes on the stack or you need to decide something.</small></p>
    <div class="btns"><Button onclick={() => (game.passTurn = null)}>Stop</Button></div>
  {:else if game.othersDecide || game.computerDecides}
    <p class="wait">
      {who(p.decider)} is deciding<span class="dots"><i>.</i><i>.</i><i>.</i></span>
      <small>{game.computerDecides && game.aiIntent && game.aiSeat === p.decider ? game.aiIntent : p.kind}</small>
    </p>
    {#if game.passTurn}<div class="btns"><Button size="s" onclick={() => (game.passTurn = null)}>{passing}: stop</Button></div>{/if}
  {:else}
    <p>
      {#if a.responding || p.for !== p.decider}<span class="for">{who(p.decider)}{p.for !== p.decider ? ` (for ${who(p.for)})` : ''}:</span>{/if}
      <SymbolText text={a.question} /><small><SymbolText text={a.hint} /></small>
    </p>
    {#if p.frame}
      <!-- Shown in the choice dialog (ChoiceDialog.svelte). -->
      <div class="btns"><Button variant="primary" onclick={() => (ui.dialogHidden = null)}>Show the choice</Button></div>
    {:else if choice && choice.count === 1 && !choice.upto && choice.place === null}
      <!-- One card, chosen where it is by clicking it (as a target): nothing to confirm. -->
    {:else if choice}
      <!-- Cards chosen where they are: clicked on the table, confirmed here (or Space). -->
      <p class="count">
        {chosen} of {choice.upto ? `up to ${choice.count}` : Math.min(choice.count, choice.choosable)} chosen{choice.place !== null && chosen > 1 ? ', in the order shown' : ''}
      </p>
      <div class="btns">
        {#if chosen}<Button onclick={() => selection.clear()}>Clear</Button>{/if}
        <Button variant="primary" kbd="Space" disabled={!choice.ready} onclick={confirmTableChoice}>
          {choice.upto && !chosen ? 'Choose none' : 'Confirm'}
        </Button>
      </div>
    {:else if p.about.length}
      <!-- A yes or no about cards on the table (outlined there): its answers. -->
      <div class="btns">
        {#each [...p.options].sort((x, y) => Number(x === usual) - Number(y === usual)) as o (o.i)}
          <Button variant={o === usual ? 'primary' : undefined} kbd={o === usual ? 'Space' : undefined} onclick={() => game.respond(o.i)}>
            <SymbolText text={o.label} />
          </Button>
        {/each}
      </div>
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
          {#each a.shownLoose as o (o.i)}<Button size="s" onclick={() => game.respond(o.i)}><SymbolText text={o.label} /></Button>{/each}
        </div>
      {:else if a.loose.length > LONG}
        <small>Nothing matches "{a.search}".</small>
      {/if}
      <div class="btns">
        {#if p.type === 'priority'}
          <Button onclick={() => game.startPassTurn('end')} disabled={!a.canPassTurn || game.locked} title={a.canPassTurn ? 'Pass until the end of this turn; stops if anything goes on the stack or you must decide (hold Space)' : 'Answer what is on the stack first'}>End of turn</Button>
          <Button onclick={() => game.startPassTurn('mine')} disabled={!a.canPassTurn || game.locked} title={a.canPassTurn ? 'Pass until your next turn; stops if anything goes on the stack or you must decide' : 'Answer what is on the stack first'}>My turn</Button>
        {/if}
        {#if a.primary}
          <Button variant="primary" kbd="Space" onclick={() => game.respond(a.primary!.i)}>{p.type === 'priority' && s.stack.length ? 'Let it resolve' : a.primaryLabel}</Button>
        {:else if a.mustFirst}
          <!-- Shown, not offered yet: the hint says what comes first. -->
          <Button variant="primary" disabled title={a.hint}>{a.primaryLabel}</Button>
        {/if}
      </div>
    {/if}
  {/if}
</div>

<style>
  /* It never shows a scrollbar: what doesn't fit scrolls with the wheel (a long list of options). */
  .ask {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 10px;
    min-height: 0;
    max-height: 100%;
    overflow-y: auto;
    scrollbar-width: none;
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
  /* The answers share a line while they fit, each at least its own words, and wrap when they
     don't (the main one, widest, to a line of its own first): never out of the bar. */
  .btns {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .btns > :global(*) {
    flex: 1 1 max-content;
    min-block-size: var(--control-h-l);
    white-space: nowrap;
  }
  .btns > :global(.primary) {
    flex: 2 1 max-content;
  }
  /* Lists that can be long: at most a share of the game's height (cqb: the game is the
     container), then they scroll. */
  .opts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
    max-block-size: 22cqb;
    overflow-y: auto;
    scrollbar-width: none;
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
  .count {
    font-size: var(--fs-s);
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }
  .pick {
    max-block-size: 28cqb;
    overflow-y: auto;
    scrollbar-width: none;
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
