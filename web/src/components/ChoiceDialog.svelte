<script lang="ts">
  // Every effect's choice as a dialog in the middle of the window: choosing cards or permanents
  // (a search, a discard, a sacrifice for a cost), yes or no, a number, a color, a name, a mode,
  // the order of cards (401.4) or of triggered abilities (603.3b). Decisions made on the board
  // (priority, targets, attackers, blockers, mana) stay in the decision box. The engine asks one
  // pick at a time; the dialog collects them and sends them in order (game.answerSequence).
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import { zoomable } from '../lib/zoom';
  import type { Frame, Option, PickCard, State } from '../lib/types';

  const s = $derived(game.state);
  const p = $derived(s?.pending ?? null);
  const frame = $derived(p?.frame ?? null);
  const open = $derived(!!frame && !!s && !game.history && !game.locked && !game.passTurn && ui.dialogHidden !== s.answers);
  $effect(() => {
    ui.choiceOpen = open;
  });
  const cancel = $derived(p?.options.find((o) => o.cat === 'cancel'));
  const done = $derived(p?.options.find((o) => o.cat === 'done'));
  // Phones are tapped, not clicked.
  const verb = $derived(ui.touch || ui.compact ? 'Tap' : 'Click');

  // The instruction under the source's name.
  const prompt = $derived.by(() => {
    if (!p || !frame) return '';
    switch (frame.kind) {
      case 'pick':
      case 'options':
        return frame.prompt;
      case 'modes':
        return frame.any ? 'Choose one or more' : 'Choose one';
      case 'triggers':
        return 'These trigger at the same time: order them';
      case 'counters':
        return `Remove ${frame.count} counter${frame.count === 1 ? '' : 's'}${frame.one ? ', all from one permanent' : ''}`;
      case 'amounts':
        return `How many of ${frame.card.name}'s counters?`;
      case 'order':
        return frame.place === 'top'
          ? 'Put the cards back on top of the library in any order'
          : frame.place === 'bottom'
            ? `Put ${frame.upto ? 'any number of the cards' : 'the cards'} on the bottom of the library in any order`
            : 'Choose the cards in order';
    }
  });

  // Selections, reset with each new decision (all triggers in the offered order: one Confirm).
  let seq = $state<string[]>([]);
  let tseq = $state<number[]>([]);
  let mask = $state(0);
  let search = $state('');
  $effect(() => {
    void s?.answers;
    seq = [];
    mask = 0;
    search = '';
    tseq = frame?.kind === 'triggers' ? frame.items.map((t) => t.num) : [];
    take = {};
  });

  // --- Counters: for a cost (118.3), or how many of each kind; one dialog for what is asked one at a time -
  let take = $state<Record<string, number>>({});
  const at = (id: string, k: string) => `${id}|${k}`;
  const taken = $derived(Object.values(take).reduce((a, b) => a + b, 0));
  const takenFrom = $derived(new Set(Object.entries(take).filter(([, n]) => n > 0).map(([key]) => key.split('|')[0])));
  function bump(id: string, k: string, have: number, d: number) {
    if (frame?.kind === 'counters') {
      if (d > 0 && taken >= frame.count) return;
      if (d > 0 && frame.one && takenFrom.size && !takenFrom.has(id)) return;
    }
    take = { ...take, [at(id, k)]: Math.max(0, Math.min(have, (take[at(id, k)] ?? 0) + d)) };
  }
  function confirmCounters() {
    if (frame?.kind !== 'counters') return;
    // Underneath: a permanent, then (if it has several kinds) which kind, for each counter.
    for (const [key, n] of Object.entries(take)) {
      const [id, kind] = key.split('|');
      for (let i = 0; i < n; i++) {
        const o = game.state?.pending?.options.find((x) => x.obj === id);
        if (!o) return;
        game.respond(o.i);
        const k = game.state?.pending?.options.find((x) => x.num !== null && x.label === kind);
        if (k && game.state?.pending?.frame?.kind === 'options') game.respond(k.i);
      }
    }
  }
  function confirmAmounts() {
    if (frame?.kind !== 'amounts') return;
    game.answerSequence(
      frame.kinds.map(([k]) => (st: State) => {
        const f = st.pending?.frame;
        if (f?.kind !== 'amounts' || f.current !== k) return undefined;
        return st.pending!.options.find((o) => o.num === (take[at(f.card.id, k)] ?? 0));
      }),
    );
  }

  // --- Cards: a pick (any order) or an arrangement (order matters) -----------------------------
  type Tile = { id: string; card: PickCard | null; label: string };
  const tiles = $derived.by((): Tile[] => {
    if (!p || !frame || (frame.kind !== 'order' && frame.kind !== 'pick')) return [];
    const known = new Map([...(frame.kind === 'pick' ? frame.cards : []), ...p.cards].map((c) => [c.id, c]));
    // Each card once (a keyed list fails on a repeated card, and the dialog would not open).
    const seen = new Set<string>();
    return p.options
      .filter((o) => o.obj && !seen.has(o.obj) && seen.add(o.obj))
      .map((o) => ({ id: o.obj!, card: known.get(o.obj!) ?? null, label: o.label }));
  });
  // Yours first, then each other player's, when the cards are more than one player's (proliferate, a sweeper).
  const groups = $derived.by((): { title: string; tiles: Tile[] }[] => {
    const seats = [...new Set(tiles.map((t) => t.card?.controller ?? null))];
    if (seats.length < 2 || !p) return [{ title: '', tiles }];
    const me = p.decider;
    const order = [...seats].sort((a, b) => (a === me ? -1 : b === me ? 1 : (a ?? 9) - (b ?? 9)));
    return order.map((seat) => ({
      title: seat === me ? 'Yours' : seat === null ? 'Others' : `Player ${seat + 1}'s`,
      tiles: tiles.filter((t) => (t.card?.controller ?? null) === seat),
    }));
  });
  const count = $derived(frame?.kind === 'pick' || frame?.kind === 'order' ? frame.count : 0);
  const upto = $derived(frame?.kind === 'pick' || frame?.kind === 'order' ? frame.upto : false);
  // Exactly `count` (or the cards there are), unless "up to".
  const needed = $derived(upto ? 0 : Math.min(count, tiles.length));
  function toggle(id: string) {
    if (seq.includes(id)) seq = seq.filter((x) => x !== id);
    else if (count === 1) seq = [id];
    else if (seq.length < count) seq = [...seq, id];
  }
  function move<T>(list: T[], i: number, d: number): T[] {
    const j = i + d;
    if (j < 0 || j >= list.length) return list;
    const out = [...list];
    [out[i], out[j]] = [out[j], out[i]];
    return out;
  }
  function slot(f: Extract<Frame, { kind: 'order' }>, i: number, n: number): string {
    const nth = (k: number) => `${k}${['', 'st', 'nd', 'rd'][k] ?? 'th'}`;
    if (f.place === 'top') return i === 0 ? 'Top' : `${nth(i + 1)} from top`;
    if (f.place === 'bottom') return i === n - 1 ? 'Bottom' : `${nth(n - i)} from bottom`;
    return `${i + 1}`;
  }
  const byObj = (id: string) => (st: State) => st.pending?.options.find((o) => o.obj === id);
  const thenDone = (st: State) => st.pending?.options.find((o) => o.cat === 'done');
  function confirmCards() {
    if (!frame || (frame.kind !== 'order' && frame.kind !== 'pick')) return;
    // An arrangement: each card is placed after the previous one, so the last pick ends
    // outermost (on top, the top card is picked last; at the bottom, the very bottom one).
    const picks = frame.kind === 'order' && frame.place === 'top' ? [...seq].reverse() : [...seq];
    const steps = picks.map(byObj);
    if (upto && seq.length < count) steps.push(thenDone);
    game.answerSequence(steps);
  }

  // --- Modes (700.2) -----------------------------------------------------------------------------
  const numbered = $derived(p ? p.options.filter((o) => o.num !== null) : []);
  const maskOpt = $derived(numbered.find((o) => o.num === mask));
  const singleOpt = (i: number): Option | undefined => numbered.find((o) => o.num === i + 1);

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

  // --- Options: yes or no, a number, a player, a color, a name ----------------------------------
  const choices = $derived(p && frame?.kind === 'options' ? p.options.filter((o) => o.cat !== 'cancel') : []);
  const LONG = 12;
  const shown = $derived.by(() => {
    if (choices.length <= LONG) return choices;
    const q = search.trim().toLowerCase();
    return (q ? choices.filter((o) => o.label.toLowerCase().includes(q)) : choices).slice(0, 60);
  });
  const yesNo = $derived(choices.length === 2 && choices.every((o) => o.label === 'Yes' || o.label === 'No'));

  // --- The footer's main button ----------------------------------------------------------------
  const confirm = $derived.by((): { label: string; ok: boolean; go: () => void } | null => {
    if (!frame) return null;
    switch (frame.kind) {
      case 'pick':
      case 'order':
        return { label: 'Confirm', ok: seq.length >= needed && seq.length > 0, go: confirmCards };
      case 'modes':
        return frame.any ? { label: 'Confirm', ok: !!maskOpt, go: () => maskOpt && game.respond(maskOpt.i) } : null;
      case 'triggers':
        return { label: 'Confirm', ok: true, go: confirmTriggers };
      case 'counters':
        return { label: 'Confirm', ok: taken === frame.count, go: confirmCounters };
      case 'amounts':
        return { label: 'Confirm', ok: true, go: confirmAmounts };
      default:
        return null;
    }
  });
  // "Up to": choosing none.
  const skip = $derived(upto && done ? done : null);
  const hasFooter = $derived(
    !!confirm || !!cancel || !!skip || (frame?.kind === 'options' && yesNo) || (frame?.kind === 'order' && seq.length > 0),
  );

  function hide() {
    if (s) ui.dialogHidden = s.answers;
  }
  function onKey(e: KeyboardEvent) {
    if (!open) return;
    const t = e.target as HTMLElement;
    if (t.tagName === 'INPUT' && (t as HTMLInputElement).type !== 'checkbox') return;
    if (e.key === ' ' && confirm?.ok) {
      e.preventDefault();
      confirm.go();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      hide();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#snippet face(c: PickCard | null, label: string)}
  {#if c?.img}<img src={c.img} alt={c.name} draggable="false" />{:else}<span class="noimg"><b>{c?.name ?? label}</b><br />{c?.types ?? ''}</span>{/if}
{/snippet}

{#if open && frame && p}
  <div class="modal choice">
    <div class="box" role="dialog" aria-label={prompt}>
      <header>
        <button class="hide" onclick={hide} title="Look at the board (Esc); the decision box brings this back">
          <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
            <path d="M1.5 12S5.5 4.5 12 4.5 22.5 12 22.5 12 18.5 19.5 12 19.5 1.5 12 1.5 12Z" fill="none" stroke="currentColor" stroke-width="2" />
            <circle cx="12" cy="12" r="3.5" fill="none" stroke="currentColor" stroke-width="2" />
          </svg>
          Hide
        </button>
        <div class="titles">
          {#if frame.context}<div class="ctx">{frame.context}</div>{/if}
          {#if frame.source}<div class="src">{frame.source}</div>{/if}
          <div class="prompt">{prompt}</div>
          {#if s && p.decider !== s.active}<div class="who c{p.decider}">Player {p.decider + 1} decides</div>{/if}
        </div>
      </header>

      <div class="body">
        {#if frame.kind === 'pick' || frame.kind === 'order'}
          {#if frame.kind === 'order'}
            <p class="hint">
              {#if frame.place === 'top'}{verb} the cards in order, <b>top card first</b>.
              {:else if frame.place === 'bottom'}{verb} the cards in order; <b>the last one goes to the very bottom</b>.
              {:else}{verb} the cards in order.{/if}
            </p>
          {/if}
          {#each groups as grp (grp.title)}
          {#if grp.title}<div class="group">{grp.title}</div>{/if}
          <div class="grid">
            {#each grp.tiles as t (t.id)}
              {@const at = seq.indexOf(t.id)}
              <button
                class="tile"
                class:sel={at >= 0}
                class:full={at < 0 && count > 1 && seq.length >= count}
                onclick={() => toggle(t.id)}
                use:zoomable={t.card}
                title={t.label}
              >
                {@render face(t.card, t.label)}
                {#if at >= 0}<span class="mark">{frame.kind === 'order' ? at + 1 : '✓'}</span>{/if}
              </button>
            {/each}
          </div>
          {/each}
          {#if frame.kind === 'order' && seq.length}
            <div class="lane">
              {#each seq as id, i (id)}
                {@const t = tiles.find((x) => x.id === id)}
                <div class="slot">
                  <span class="pos">{slot(frame, i, seq.length)}</span>
                  <div class="mini" use:zoomable={t?.card ?? null}>{@render face(t?.card ?? null, t?.label ?? '')}</div>
                  <div class="arrows">
                    <button onclick={() => (seq = move(seq, i, -1))} disabled={i === 0} aria-label="Earlier">◀</button>
                    <button onclick={() => (seq = move(seq, i, 1))} disabled={i === seq.length - 1} aria-label="Later">▶</button>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        {:else if frame.kind === 'modes'}
          <div class="modes">
            {#if frame.img}<img class="spell" src={frame.img} alt={frame.name} use:zoomable={{ id: frame.name, name: frame.name, img: frame.img, text: '' }} />{/if}
            <div class="mlist">
              {#each frame.modes as m, i (i)}
                {#if frame.any}
                  <label class="mode"><input type="checkbox" checked={(mask & (1 << i)) !== 0} onchange={() => (mask ^= 1 << i)} /> {m}</label>
                {:else}
                  {@const o = singleOpt(i)}
                  <button class="mode" disabled={!o} onclick={() => o && game.respond(o.i)} title={o ? '' : "Can't be chosen now"}>{m}</button>
                {/if}
              {/each}
              {#if !frame.modes.length}
                {#each numbered as o (o.i)}<button class="mode" onclick={() => game.respond(o.i)}>{o.label}</button>{/each}
              {/if}
            </div>
          </div>
        {:else if frame.kind === 'counters' || frame.kind === 'amounts'}
          {@const items = frame.kind === 'counters' ? frame.items : [{ card: frame.card, kinds: frame.kinds }]}
          <div class="ctrs">
            {#each items as it (it.card.id)}
              {@const off = frame.kind === 'counters' && frame.one && takenFrom.size > 0 && !takenFrom.has(it.card.id)}
              <div class="crow" class:off>
                <div class="mini" use:zoomable={it.card}>{@render face(it.card, it.card.name)}</div>
                <div class="kinds">
                  <b>{it.card.name}</b>
                  {#each it.kinds as [k, have] (k)}
                    {@const n = take[at(it.card.id, k)] ?? 0}
                    <div class="kind">
                      <button onclick={() => bump(it.card.id, k, have, -1)} disabled={n === 0} aria-label="Fewer">−</button>
                      <span class="n">{n}</span>
                      <button onclick={() => bump(it.card.id, k, have, 1)} disabled={n >= have || off || (frame.kind === 'counters' && taken >= frame.count)} aria-label="More">+</button>
                      <span>{k} <span class="hint">of {have}</span></span>
                    </div>
                  {/each}
                </div>
              </div>
            {/each}
          </div>
        {:else if frame.kind === 'triggers'}
          <p class="hint">Arrange them: <b>the first resolves first</b> (it goes on the stack last).</p>
          <div class="lane col">
            {#each tseq as n, i (n)}
              {@const t = itemOf(n)}
              <div class="trig">
                <span class="pos">{i === 0 ? 'Resolves first' : i === tseq.length - 1 ? 'Resolves last' : `${i + 1}`}</span>
                <div class="mini small" role="img" use:zoomable={t?.card ?? null}>
                  {@render face(t?.card ?? null, '')}
                </div>
                <div class="ttext"><b>{t?.card.name}</b><br />{t?.text}</div>
                <div class="arrows">
                  <button onclick={() => (tseq = move(tseq, i, -1))} disabled={i === 0} aria-label="Earlier">▲</button>
                  <button onclick={() => (tseq = move(tseq, i, 1))} disabled={i === tseq.length - 1} aria-label="Later">▼</button>
                </div>
              </div>
            {/each}
          </div>
        {:else if frame.kind === 'options'}
          {#if frame.cards.length}
            <div class="about">
              {#each frame.cards as c (c.id)}
                <div class="mini" role="img" use:zoomable={c}>{@render face(c, c.name)}</div>
              {/each}
            </div>
          {/if}
          {#if !yesNo}
            {#if choices.length > LONG}<input class="search" placeholder="Search {choices.length} choices…" bind:value={search} />{/if}
            <div class="olist" class:wide={choices.length > 6}>
              {#each shown as o (o.i)}<button class="opt" onclick={() => game.respond(o.i)}>{o.label}</button>{/each}
            </div>
            {#if choices.length > LONG && shown.length === 60}<p class="hint">Type to narrow the list.</p>{/if}
          {/if}
        {/if}
      </div>

      {#if frame.kind === 'counters'}<div class="count">{taken} / {frame.count} counters</div>{/if}
      {#if frame.kind === 'pick'}<div class="count">{seq.length} / {count} selected</div>{/if}
      {#if hasFooter}
      <footer>
        {#if frame.kind === 'order' && seq.length}
          <button class="alt" onclick={() => (seq = [])}>Reset</button>
        {/if}
        <span class="grow"></span>
        {#if cancel}<button class="alt" onclick={() => game.respond(cancel.i)}>Cancel</button>{/if}
        {#if skip}<button class="alt" onclick={() => game.respond(skip.i)}>{frame.kind === 'order' ? 'None' : 'Skip'}</button>{/if}
        {#if frame.kind === 'options' && yesNo}
          {#each choices as o (o.i)}<button class={o.label === 'Yes' ? 'go' : 'alt'} onclick={() => game.respond(o.i)}>{o.label}</button>{/each}
        {/if}
        {#if confirm}
          <button class="go" disabled={!confirm.ok} onclick={confirm.go}>
            {confirm.label}{frame.kind !== 'triggers' && needed && seq.length < needed ? ` (${needed - seq.length} more)` : ''}
            <span class="key">Space</span>
          </button>
        {/if}
      </footer>
      {/if}
    </div>
  </div>
{/if}

<style>
  .choice {
    align-items: center;
    padding: 24px 16px;
  }
  .choice .box {
    width: min(900px, 96vw);
    max-height: calc(100dvh - 48px);
    display: flex;
    flex-direction: column;
    padding: 0;
    overflow: hidden;
    border: 1px solid #6b5422;
    background: linear-gradient(180deg, #221c12, #17130c);
  }
  header {
    display: flex;
    gap: 22px;
    align-items: flex-start;
    padding: 22px 26px 16px;
    border-bottom: 1px solid #3a2f1b;
  }
  .hide {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    font-weight: 700;
    border: 1px solid #6b5422;
    background: #1a150d;
    flex: none;
  }
  .titles {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .ctx {
    color: var(--pick);
    font-size: 12px;
    font-weight: 800;
    letter-spacing: 0.32em;
    text-transform: uppercase;
  }
  .src {
    font-family: Georgia, 'Times New Roman', serif;
    font-style: italic;
    font-size: 26px;
    color: #f3e6c4;
    line-height: 1.15;
  }
  .prompt {
    font-size: 17px;
    color: #d8cdb2;
    margin-top: 4px;
  }
  .who {
    font-size: 11px;
    font-weight: 800;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    margin-top: 6px;
  }
  .body {
    padding: 16px 26px;
    overflow-y: auto;
    flex: 1;
    min-height: 0;
  }
  footer {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 14px 26px 20px;
    border-top: 1px solid #3a2f1b;
    flex-wrap: wrap;
  }
  .grow {
    flex: 1;
  }
  .count {
    font-family: ui-monospace, Menlo, monospace;
    color: #b9ad90;
    text-align: right;
    padding: 8px 26px 10px;
  }
  .alt {
    padding: 10px 18px;
    font-size: 15px;
    border: 1px solid #6b5422;
    background: #1a150d;
  }
  .go {
    padding: 10px 18px;
    font-size: 16px;
    font-weight: 800;
    color: #1a1406;
    background: var(--pick);
    border-color: var(--pick);
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .go:disabled {
    opacity: 0.45;
  }
  .key {
    font-family: ui-monospace, Menlo, monospace;
    font-size: 11px;
    font-weight: 700;
    color: #f3e6c4;
    background: #1a150d;
    border-radius: 6px;
    padding: 3px 7px;
  }
  .hint {
    color: #b9ad90;
    margin: 0 0 12px;
  }
  .group {
    font-size: 11px;
    font-weight: 800;
    letter-spacing: 0.18em;
    text-transform: uppercase;
    color: var(--muted);
    margin: 10px 0 6px;
  }
  .group:first-child {
    margin-top: 0;
  }
  .ctrs {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .crow {
    display: flex;
    gap: 14px;
    align-items: flex-start;
  }
  .crow.off {
    opacity: 0.45;
  }
  .kinds {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .kind {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .kind button {
    min-width: 34px;
    min-height: 30px;
  }
  .kind .n {
    min-width: 18px;
    text-align: center;
    font-weight: 800;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(132px, 1fr));
    gap: 12px;
  }
  .tile {
    position: relative;
    padding: 0;
    border: 2px solid transparent;
    border-radius: 10px;
    background: none;
    aspect-ratio: 63 / 88;
    overflow: hidden;
    transition: transform 0.08s;
  }
  .tile:hover {
    transform: translateY(-2px);
  }
  .tile.sel {
    border-color: var(--pick);
    box-shadow: 0 0 14px rgba(244, 208, 111, 0.55);
  }
  .tile.full {
    opacity: 0.45;
  }
  .tile img {
    width: 100%;
    height: 100%;
    display: block;
  }
  .mark {
    position: absolute;
    top: 6px;
    right: 6px;
    background: var(--pick);
    color: #1a1406;
    font-weight: 800;
    border-radius: 50%;
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
  }
  .noimg {
    display: block;
    padding: 8px;
    font-size: 12px;
    text-align: left;
  }
  .lane {
    display: flex;
    gap: 10px;
    overflow-x: auto;
    padding: 10px;
    border: 1px dashed var(--pick);
    border-radius: 10px;
    margin-top: 14px;
  }
  .lane.col {
    flex-direction: column;
    margin-top: 0;
  }
  .slot {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    width: 96px;
    flex: none;
  }
  .pos {
    font-size: 11px;
    color: #b9ad90;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    white-space: nowrap;
  }
  .trig .pos {
    white-space: normal;
  }
  .mini {
    width: 84px;
    border-radius: 6px;
    overflow: hidden;
    flex: none;
  }
  .mini img,
  .spell {
    width: 100%;
    display: block;
  }
  .mini.small {
    width: 52px;
  }
  .arrows {
    display: flex;
    gap: 4px;
  }
  .arrows button {
    padding: 2px 9px;
    min-height: 30px;
  }
  .trig {
    display: grid;
    grid-template-columns: 104px 52px 1fr auto;
    align-items: center;
    gap: 10px;
  }
  .ttext {
    font-size: 13px;
  }
  .modes {
    display: flex;
    gap: 16px;
    align-items: flex-start;
  }
  .spell {
    width: 210px;
    border-radius: 10px;
    flex: none;
  }
  .mlist,
  .olist {
    display: flex;
    flex-direction: column;
    gap: 8px;
    flex: 1;
  }
  .olist.wide {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
  }
  .mode,
  .opt {
    text-align: left;
    font-size: 15px;
    padding: 11px 13px;
    display: flex;
    gap: 9px;
    align-items: flex-start;
    border: 1px solid #4a3c22;
    border-radius: 8px;
    background: #1d1810;
  }
  .mode:not(:disabled):hover,
  .opt:hover {
    border-color: var(--pick);
  }
  .about {
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
    margin-bottom: 14px;
  }
  .about .mini {
    width: 120px;
  }
  .search {
    width: 100%;
    min-height: 36px;
    margin-bottom: 10px;
  }
  @media (max-width: 640px) {
    .choice {
      padding: 0;
      align-items: stretch;
    }
    .choice .box {
      width: 100vw;
      max-height: 100dvh;
      border-radius: 0;
    }
    header {
      padding: 14px 16px 12px;
      gap: 12px;
      flex-direction: row-reverse;
      justify-content: space-between;
    }
    .src {
      font-size: 21px;
    }
    .prompt {
      font-size: 15px;
    }
    .body {
      padding: 12px 16px;
    }
    footer {
      padding: 10px 16px calc(12px + env(safe-area-inset-bottom));
    }
    .grid {
      grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
      gap: 8px;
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
    .mini.small {
      width: 44px;
    }
    .about .mini {
      width: 84px;
    }
  }
</style>
