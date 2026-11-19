<script lang="ts">
  // Decisions shown as a dialog: arranging cards in order (Ponder, scry: 401.4), choosing modes
  // (700.2), ordering triggered abilities that trigger together (603.3b). The engine asks them one
  // pick at a time; the dialog shows the whole arrangement and sends the picks in the order that
  // produces it (game.answerSequence).
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import type { Frame, Option, PickCard, State } from '../lib/types';

  const s = $derived(game.state);
  const p = $derived(s?.pending ?? null);
  const frame = $derived(p?.frame ?? null);
  const open = $derived(!!frame && !!s && !game.history && !game.computerDecides && !game.passTurn && ui.dialogHidden !== s.answers);
  const cancel = $derived(p?.options.find((o) => o.cat === 'cancel'));
  // Phones are tapped, not clicked.
  const verb = $derived(ui.touch || ui.compact ? 'Tap' : 'Click');
  // The dialog's heading: the whole arrangement, not the next single pick ("(3 left)").
  const title = $derived.by(() => {
    if (!p || !frame) return '';
    if (frame.kind === 'triggers') return 'Order your triggered abilities';
    return p.kind.replace(/\s*\(\d+ left\)$/, '');
  });

  // --- Arranging cards (401.4) -----------------------------------------------------------------
  type Tile = { id: string; card: PickCard | null; label: string };
  const tiles = $derived.by((): Tile[] => {
    if (!p || frame?.kind !== 'order') return [];
    const byId = new Map(p.cards.map((c) => [c.id, c]));
    return p.options.filter((o) => o.obj).map((o) => ({ id: o.obj!, card: byId.get(o.obj!) ?? null, label: o.label }));
  });
  // The arrangement as shown: for the top, top card first; for the bottom, the very bottom last.
  let seq = $state<string[]>([]);
  // Trigger order: what resolves first (the top of the stack) first.
  let tseq = $state<number[]>([]);
  let mask = $state(0);
  $effect(() => {
    // A new decision: start over (all triggers in the offered order, so Confirm is one click).
    void s?.answers;
    seq = [];
    mask = 0;
    tseq = frame?.kind === 'triggers' ? frame.items.map((t) => t.num) : [];
  });
  const need = $derived(frame?.kind === 'order' ? (frame.upto ? 0 : tiles.length) : 0);
  const ready = $derived(frame?.kind === 'order' && seq.length >= need);

  function toggle(id: string) {
    seq = seq.includes(id) ? seq.filter((x) => x !== id) : [...seq, id];
  }
  function move<T>(list: T[], i: number, d: number): T[] {
    const j = i + d;
    if (j < 0 || j >= list.length) return list;
    const out = [...list];
    [out[i], out[j]] = [out[j], out[i]];
    return out;
  }
  function slot(f: Extract<Frame, { kind: 'order' }>, i: number, n: number): string {
    if (f.place === 'top') return i === 0 ? 'Top' : `${i + 1}${['', 'st', 'nd', 'rd'][i + 1] ?? 'th'} from top`;
    if (f.place === 'bottom') return i === n - 1 ? 'Bottom' : `${n - i}${['', 'st', 'nd', 'rd'][n - i] ?? 'th'} from bottom`;
    return `${i + 1}`;
  }
  function confirmOrder(f: Extract<Frame, { kind: 'order' }>) {
    // Each card is placed after the previous one, so the last pick ends outermost: on top, the
    // top card is picked last; at the bottom, the very bottom card is picked last.
    const picks = f.place === 'top' ? [...seq].reverse() : [...seq];
    const byObj = (id: string) => (st: State) => st.pending?.options.find((o) => o.obj === id);
    const steps = picks.map(byObj);
    if (f.upto && seq.length < f.count) steps.push((st: State) => st.pending?.options.find((o) => o.cat === 'done'));
    game.answerSequence(steps);
  }

  // --- Modes (700.2) -----------------------------------------------------------------------------
  const modeOpts = $derived(p ? p.options.filter((o) => o.num !== null) : []);
  const maskOpt = $derived(modeOpts.find((o) => o.num === mask));
  const singleOpt = (i: number): Option | undefined => modeOpts.find((o) => o.num === i + 1);

  // --- Trigger order (603.3b) -------------------------------------------------------------------
  const itemOf = (n: number) => (frame?.kind === 'triggers' ? frame.items.find((t) => t.num === n) : undefined);
  function confirmTriggers() {
    if (frame?.kind !== 'triggers') return;
    // The first put on the stack resolves last: put them on in reverse. Each step finds the same
    // trigger (source and text) in the newest list, whose numbers change as triggers go on.
    const wanted = [...tseq].reverse().map(itemOf).filter((t) => !!t);
    game.answerSequence(
      wanted.map((t) => (st: State) => {
        const f = st.pending?.frame;
        if (f?.kind !== 'triggers') return undefined;
        const m = f.items.find((x) => x.source === t.source && x.text === t.text);
        return m ? st.pending!.options.find((o) => o.num === m.num) : undefined;
      }),
    );
  }

  function hide() {
    if (s) ui.dialogHidden = s.answers;
  }
  function zoom(ev: MouseEvent, c: PickCard | null) {
    if (!c || ui.touch || ui.compact) return;
    const r = (ev.currentTarget as HTMLElement).getBoundingClientRect();
    ui.zoom = { id: c.id, name: c.name, img: c.img, text: c.text, left: r.left + r.width / 2 > innerWidth / 2, top: r.top };
  }
</script>

{#snippet face(c: PickCard | null, label: string)}
  {#if c?.img}<img src={c.img} alt={c.name} draggable="false" />{:else}<span class="noimg"><b>{c?.name ?? label}</b><br />{c?.types ?? ''}</span>{/if}
{/snippet}

{#if open && frame && p}
  <div class="modal choice">
    <div class="box" role="dialog" aria-label={title}>
      <div class="head">
        <h2>{title}</h2>
        <button class="aside" onclick={hide} title="Look at the board; the decision box reopens this">Look at the board</button>
      </div>

      {#if frame.kind === 'order'}
        <p class="hint">
          {#if frame.place === 'top'}{verb} the cards in order, <b>top card first</b>. They go back on top of the library in that order.
          {:else if frame.place === 'bottom'}{verb} the cards {frame.upto ? 'to put on the bottom' : ''} in order; <b>the last one goes to the very bottom</b>.
          {:else}{verb} the cards in order.{/if}
          {#if frame.upto}You may choose none, some or all of them.{/if}
        </p>
        <div class="pool">
          {#each tiles as t (t.id)}
            {@const at = seq.indexOf(t.id)}
            <button class="tile" class:placed={at >= 0} onclick={() => toggle(t.id)} onmouseenter={(e) => zoom(e, t.card)} onmouseleave={() => (ui.zoom = null)}>
              {@render face(t.card, t.label)}
              {#if at >= 0}<span class="badge">{at + 1}</span>{/if}
            </button>
          {/each}
        </div>
        {#if seq.length}
          <div class="lane">
            {#each seq as id, i (id)}
              {@const t = tiles.find((x) => x.id === id)}
              <div class="slot">
                <span class="pos">{slot(frame, i, seq.length)}</span>
                <div class="mini">{@render face(t?.card ?? null, t?.label ?? '')}</div>
                <div class="arrows">
                  <button onclick={() => (seq = move(seq, i, -1))} disabled={i === 0} aria-label="Earlier">◀</button>
                  <button onclick={() => (seq = move(seq, i, 1))} disabled={i === seq.length - 1} aria-label="Later">▶</button>
                </div>
              </div>
            {/each}
          </div>
        {/if}
        <div class="foot">
          <button class="go" disabled={!ready} onclick={() => confirmOrder(frame)}>
            {frame.upto && !seq.length ? 'None' : 'Confirm'}{need && seq.length < need ? ` (${need - seq.length} more)` : ''}
          </button>
          <button onclick={() => (seq = [])} disabled={!seq.length}>Reset</button>
          {#if cancel}<button onclick={() => game.respond(cancel.i)}>Cancel</button>{/if}
        </div>
      {:else if frame.kind === 'modes'}
        <div class="modes">
          {#if frame.img}<img class="spell" src={frame.img} alt={frame.name} />{/if}
          <div class="mlist">
            {#if frame.any}
              <p class="hint">Choose one or more.</p>
              {#each frame.modes as m, i (i)}
                <label class="mode"><input type="checkbox" checked={(mask & (1 << i)) !== 0} onchange={() => (mask ^= 1 << i)} /> {m}</label>
              {/each}
              <div class="foot">
                <button class="go" disabled={!maskOpt} onclick={() => maskOpt && game.respond(maskOpt.i)}>Confirm</button>
                {#if cancel}<button onclick={() => game.respond(cancel.i)}>Cancel</button>{/if}
              </div>
            {:else}
              {#each frame.modes as m, i (i)}
                {@const o = singleOpt(i)}
                <button class="mode one" disabled={!o} onclick={() => o && game.respond(o.i)} title={o ? '' : "Can't be chosen now"}>{m}</button>
              {/each}
              {#if !frame.modes.length}
                {#each modeOpts as o (o.i)}<button class="mode one" onclick={() => game.respond(o.i)}>{o.label}</button>{/each}
              {/if}
              {#if cancel}<div class="foot"><button onclick={() => game.respond(cancel.i)}>Cancel</button></div>{/if}
            {/if}
          </div>
        </div>
      {:else if frame.kind === 'triggers'}
        <p class="hint">These trigger at the same time. Arrange them: <b>the first resolves first</b> (it goes on the stack last).</p>
        <div class="lane col">
          {#each tseq as n, i (n)}
            {@const t = itemOf(n)}
            <div class="trig">
              <span class="pos">{i === 0 ? 'Resolves first' : i === tseq.length - 1 ? 'Resolves last' : `${i + 1}`}</span>
              <div class="mini small" role="img" onmouseenter={(e) => zoom(e, t?.card ?? null)} onmouseleave={() => (ui.zoom = null)}>{@render face(t?.card ?? null, '')}</div>
              <div class="ttext"><b>{t?.card.name}</b><br />{t?.text}</div>
              <div class="arrows v">
                <button onclick={() => (tseq = move(tseq, i, -1))} disabled={i === 0} aria-label="Earlier">▲</button>
                <button onclick={() => (tseq = move(tseq, i, 1))} disabled={i === tseq.length - 1} aria-label="Later">▼</button>
              </div>
            </div>
          {/each}
        </div>
        <div class="foot"><button class="go" onclick={confirmTriggers}>Confirm</button></div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .choice .box {
    width: min(880px, 96vw);
  }
  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
  }
  .aside {
    font-size: 12px;
    white-space: nowrap;
  }
  .pool {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(110px, 1fr));
    gap: 10px;
    margin: 10px 0;
  }
  .tile {
    position: relative;
    padding: 0;
    border: 2px solid var(--pick);
    border-radius: 9px;
    background: none;
    aspect-ratio: 63 / 88;
    overflow: hidden;
  }
  .tile.placed {
    opacity: 0.55;
    border-color: var(--line);
  }
  .tile img,
  .mini img,
  .spell {
    width: 100%;
    display: block;
  }
  .tile img {
    height: 100%;
  }
  .badge {
    position: absolute;
    top: 6px;
    right: 6px;
    background: var(--pick);
    color: #1a1406;
    font-weight: 800;
    border-radius: 50%;
    width: 26px;
    height: 26px;
    display: grid;
    place-items: center;
  }
  .noimg {
    display: block;
    padding: 6px;
    font-size: 11px;
    text-align: left;
  }
  .lane {
    display: flex;
    gap: 10px;
    overflow-x: auto;
    padding: 8px;
    border: 1px dashed var(--pick);
    border-radius: 10px;
    margin-bottom: 10px;
  }
  .lane.col {
    flex-direction: column;
    overflow-x: visible;
  }
  .slot {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    width: 92px;
    flex: none;
  }
  .pos {
    font-size: 11px;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.06em;
    white-space: nowrap;
  }
  .mini {
    width: 84px;
    border-radius: 6px;
    overflow: hidden;
    border: 1px solid var(--line);
    flex: none;
  }
  .arrows {
    display: flex;
    gap: 4px;
  }
  .arrows.v {
    flex-direction: column;
  }
  .arrows button {
    padding: 2px 8px;
    min-height: 30px;
  }
  .trig {
    display: grid;
    grid-template-columns: 104px 52px 1fr auto;
    align-items: center;
    gap: 10px;
  }
  .mini.small {
    width: 52px;
  }
  .trig .arrows.v {
    flex-direction: row;
  }
  .trig .pos {
    white-space: normal;
  }
  .ttext {
    font-size: 13px;
  }
  .modes {
    display: flex;
    gap: 14px;
    align-items: flex-start;
  }
  .spell {
    width: 200px;
    border-radius: 10px;
    flex: none;
  }
  .mlist {
    display: flex;
    flex-direction: column;
    gap: 8px;
    flex: 1;
  }
  .mode {
    text-align: left;
    font-size: 14px;
    padding: 10px;
    display: flex;
    gap: 8px;
    align-items: flex-start;
    border: 1px solid var(--line);
    border-radius: 8px;
  }
  .mode.one:not(:disabled):hover {
    border-color: var(--pick);
  }
  /* Always reachable, however long the list: pinned to the bottom of the scrolling box. */
  .foot {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    position: sticky;
    bottom: -16px;
    margin: 0 -16px -16px;
    padding: 10px 16px 16px;
    background: var(--panel);
    border-top: 1px solid var(--line);
  }
  .mlist .foot {
    position: static;
    margin: 0;
    padding: 0;
    border: 0;
    background: none;
  }
  .go {
    font-weight: 800;
    background: #4d3c17;
    border-color: var(--pick);
  }
  /* Phones: smaller cards; the mode list under the card. */
  @media (max-width: 640px) {
    .pool {
      grid-template-columns: repeat(auto-fill, minmax(84px, 1fr));
    }
    .modes {
      flex-direction: column;
    }
    .spell {
      width: 150px;
      align-self: center;
    }
    .trig {
      grid-template-columns: 64px 44px 1fr auto;
    }
    .mini {
      width: 64px;
    }
    .mini.small {
      width: 44px;
    }
  }
</style>
