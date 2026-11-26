<script lang="ts">
  // Every effect's choice as a dialog in the middle of the window: choosing cards or permanents
  // (a search, a discard, a sacrifice for a cost), yes or no, a number, a color, a name, a mode,
  // the order of cards (401.4) or of triggered abilities (603.3b). Decisions made on the board
  // (priority, targets, attackers, blockers, mana) stay in the decision box. The engine asks one
  // pick at a time; the dialog collects them and sends them in order (game.answerSequence).
  import SymbolText from '#lib/kit/SymbolText.svelte';
  import Button from '#lib/kit/Button.svelte';
  import Dialog from '#lib/kit/Dialog.svelte';
  import TextInput from '#lib/kit/TextInput.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import { zoomable } from '../lib/zoom';
  import type { Frame, Option, PickCard, State } from '../lib/types';

  const s = $derived(game.state);
  const p = $derived(s?.pending ?? null);
  const frame = $derived(p?.frame ?? null);
  const open = $derived(!!frame && !!s && !game.history && !game.locked && !game.passTurn && ui.dialogHidden !== s.answers);
  const cancel = $derived(p?.options.find((o) => o.cat === 'cancel'));
  const done = $derived(p?.options.find((o) => o.cat === 'done'));
  // Phones are tapped, not clicked.
  const device = $derived(ui.touch || ui.compact ? 'touch' : 'mouse');

  // The instruction under the source's name.
  const prompt = $derived.by(() => {
    if (!p || !frame) return '';
    switch (frame.kind) {
      case 'pick':
      case 'options':
        return frame.prompt;
      case 'modes':
        return frame.any ? m.choice_modes_any() : m.choice_modes_one();
      case 'triggers':
        return m.choice_triggers();
      case 'counters':
        return frame.one ? m.choice_counters_one({ count: frame.count }) : m.choice_counters({ count: frame.count });
      case 'amounts':
        return m.choice_amounts({ card: frame.card.name });
      case 'order':
        return frame.place === 'top'
          ? m.choice_order_top()
          : frame.place === 'bottom'
            ? frame.upto
              ? m.choice_order_bottom_upto()
              : m.choice_order_bottom()
            : m.choice_order_any();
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
      title: seat === me ? m.choice_group_yours() : seat === null ? m.choice_group_others() : m.choice_group_player({ n: seat + 1 }),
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
    if (f.place === 'top') return i === 0 ? m.choice_slot_top() : m.choice_slot_from_top({ n: i + 1 });
    if (f.place === 'bottom') return i === n - 1 ? m.choice_slot_bottom() : m.choice_slot_from_bottom({ n: n - i });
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
  // A two-way answer, as buttons in the footer; the main one is the usual answer (yes; keeping a
  // hand rather than a mulligan).
  const TWO_WAY: Record<string, boolean> = { Yes: true, No: false, 'Keep this hand': true, Mulligan: false };
  const yesNo = $derived(choices.length === 2 && choices.every((o) => o.label in TWO_WAY));

  // --- The footer's main button ----------------------------------------------------------------
  const confirm = $derived.by((): { ok: boolean; go: () => void } | null => {
    if (!frame) return null;
    switch (frame.kind) {
      case 'pick':
      case 'order':
        return {ok: seq.length >= needed && seq.length > 0, go: confirmCards };
      case 'modes':
        return frame.any ? {ok: !!maskOpt, go: () => maskOpt && game.respond(maskOpt.i) } : null;
      case 'triggers':
        return {ok: true, go: confirmTriggers };
      case 'counters':
        return {ok: taken === frame.count, go: confirmCounters };
      case 'amounts':
        return {ok: true, go: confirmAmounts };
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
  // Space confirms (not while typing in the search field); Escape puts the dialog aside (Dialog's onclose).
  function onkey(e: KeyboardEvent): boolean {
    const t = e.target as HTMLElement;
    if (t.tagName === 'INPUT' && (t as HTMLInputElement).type !== 'checkbox') return false;
    if (e.key !== ' ' || !confirm?.ok) return false;
    confirm.go();
    return true;
  }
</script>

{#snippet face(c: PickCard | null, label: string)}
  {#if c?.img}<img src={c.img} alt={c.name} draggable="false" />{:else}<span class="noimg"><b>{c?.name ?? label}</b><br />{c?.types ?? ''}</span>{/if}
{/snippet}

{#snippet head()}
  {#if frame && p}
    <div class="head">
      <div class="titles">
        {#if frame.context}<div class="ctx">{frame.context}</div>{/if}
        {#if frame.source}<div class="src">{frame.source}</div>{/if}
        <div class="prompt">{prompt}</div>
        {#if s && p.decider !== s.active}<div class="who" style:--seat="var(--seat-{p.decider})">{m.choice_decides({ n: p.decider + 1 })}</div>{/if}
      </div>
      <Button variant="quiet" onclick={hide} title={m.choice_hide_title()}>
        <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
          <path d="M1.5 12S5.5 4.5 12 4.5 22.5 12 22.5 12 18.5 19.5 12 19.5 1.5 12 1.5 12Z" fill="none" stroke="currentColor" stroke-width="2" />
          <circle cx="12" cy="12" r="3.5" fill="none" stroke="currentColor" stroke-width="2" />
        </svg>
        {m.choice_hide()}
      </Button>
    </div>
  {/if}
{/snippet}

{#snippet foot()}
  {#if frame && p}
    {#if frame.kind === 'counters'}<span class="count">{m.choice_counters_count({ taken, count: frame.count })}</span>{/if}
    {#if frame.kind === 'pick'}<span class="count">{m.choice_selected({ n: seq.length, count })}</span>{/if}
    {#if frame.kind === 'order' && seq.length}
      <Button variant="quiet" onclick={() => (seq = [])}>{m.choice_reset()}</Button>
    {/if}
    <span class="grow"></span>
    {#if cancel}<Button onclick={() => game.respond(cancel.i)}>{m.common_cancel()}</Button>{/if}
    {#if skip}<Button onclick={() => game.respond(skip.i)}>{frame.kind === 'order' ? m.choice_none() : m.choice_skip()}</Button>{/if}
    {#if frame.kind === 'options' && yesNo}
      {#each [...choices].sort((a, b) => Number(TWO_WAY[a.label]) - Number(TWO_WAY[b.label])) as o (o.i)}<Button variant={TWO_WAY[o.label] ? 'primary' : 'secondary'} onclick={() => game.respond(o.i)}><SymbolText text={o.label} /></Button>{/each}
    {/if}
    {#if confirm}
      <Button variant="primary" size="l" kbd={m.key_space()} disabled={!confirm.ok} onclick={confirm.go}>
        {frame.kind !== 'triggers' && needed && seq.length < needed ? m.choice_confirm_more({ n: needed - seq.length }) : m.choice_confirm()}
      </Button>
    {/if}
  {/if}
{/snippet}

{#if open && frame && p}
  <Dialog label={prompt} size="l" align="center" full dismiss={false} onclose={hide} {onkey} header={head} footer={hasFooter || frame.kind === 'counters' || frame.kind === 'pick' ? foot : undefined}>
        {#if frame.kind === 'pick' || frame.kind === 'order'}
          {#if frame.kind === 'order'}
            <p class="hint">
              {#if frame.place === 'top'}{m.choice_order_hint_top({ device })}
              {:else if frame.place === 'bottom'}{m.choice_order_hint_bottom({ device })}
              {:else}{m.choice_order_hint_any({ device })}{/if}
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
                    <button onclick={() => (seq = move(seq, i, -1))} disabled={i === 0} aria-label={m.choice_earlier()}>◀</button>
                    <button onclick={() => (seq = move(seq, i, 1))} disabled={i === seq.length - 1} aria-label={m.choice_later()}>▶</button>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        {:else if frame.kind === 'modes'}
          <div class="modes">
            {#if frame.img}<img class="spell" src={frame.img} alt={frame.name} use:zoomable={{ id: frame.name, name: frame.name, img: frame.img, text: '' }} />{/if}
            <div class="mlist">
              {#each frame.modes as mode, i (i)}
                {#if frame.any}
                  <label class="mode"><input type="checkbox" checked={(mask & (1 << i)) !== 0} onchange={() => (mask ^= 1 << i)} /> {mode}</label>
                {:else}
                  {@const o = singleOpt(i)}
                  <button class="mode" disabled={!o} onclick={() => o && game.respond(o.i)} title={o ? '' : m.choice_cant_choose()}>{mode}</button>
                {/if}
              {/each}
              {#if !frame.modes.length}
                {#each numbered as o (o.i)}<button class="mode" onclick={() => game.respond(o.i)}><SymbolText text={o.label} /></button>{/each}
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
                      <button onclick={() => bump(it.card.id, k, have, -1)} disabled={n === 0} aria-label={m.choice_fewer()}>−</button>
                      <span class="n">{n}</span>
                      <button onclick={() => bump(it.card.id, k, have, 1)} disabled={n >= have || off || (frame.kind === 'counters' && taken >= frame.count)} aria-label={m.choice_more()}>+</button>
                      <span>{k} <span class="hint">{m.choice_of({ have })}</span></span>
                    </div>
                  {/each}
                </div>
              </div>
            {/each}
          </div>
        {:else if frame.kind === 'triggers'}
          <p class="hint">{m.choice_triggers_hint()}</p>
          <div class="lane col">
            {#each tseq as n, i (n)}
              {@const t = itemOf(n)}
              <div class="trig">
                <span class="pos">{i === 0 ? m.choice_resolves_first() : i === tseq.length - 1 ? m.choice_resolves_last() : `${i + 1}`}</span>
                <div class="mini small" role="img" use:zoomable={t?.card ?? null}>
                  {@render face(t?.card ?? null, '')}
                </div>
                <div class="ttext"><b>{t?.card.name}</b><br /><SymbolText text={t?.text ?? ''} /></div>
                <div class="arrows">
                  <button onclick={() => (tseq = move(tseq, i, -1))} disabled={i === 0} aria-label={m.choice_earlier()}>▲</button>
                  <button onclick={() => (tseq = move(tseq, i, 1))} disabled={i === tseq.length - 1} aria-label={m.choice_later()}>▼</button>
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
            {#if choices.length > LONG}<div class="search"><TextInput search placeholder={m.choice_search({ count: choices.length })} bind:value={search} /></div>{/if}
            <div class="olist" class:wide={choices.length > 6}>
              {#each shown as o (o.i)}<button class="opt" onclick={() => game.respond(o.i)}><SymbolText text={o.label} /></button>{/each}
            </div>
            {#if choices.length > LONG && shown.length === 60}<p class="hint">{m.choice_narrow()}</p>{/if}
          {/if}
        {/if}
  </Dialog>
{/if}

<style>
  .head {
    display: flex;
    gap: var(--sp-4);
    align-items: flex-start;
  }
  .titles {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .ctx {
    color: var(--pick);
    font-size: var(--fs-s);
    font-weight: 700;
  }
  .src {
    font-size: var(--fs-2xl);
    font-weight: 700;
    line-height: 1.15;
  }
  .prompt {
    font-size: var(--fs-l);
    color: var(--text-muted);
    margin-top: var(--sp-1);
  }
  .who {
    color: var(--seat);
    font-size: var(--fs-xs);
    font-weight: 700;
    margin-top: var(--sp-1);
  }
  .grow {
    flex: 1;
  }
  .count {
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }
  .hint {
    color: var(--text-muted);
    margin: 0 0 var(--sp-3);
  }
  .group {
    font-size: 11px;
    font-weight: 800;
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
    color: var(--surface-0);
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
    color: var(--text-muted);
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
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--surface-2);
    color: var(--text);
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
    margin-bottom: var(--sp-3);
  }
  @container dialog (inline-size < 40rem) {
    .head {
      gap: var(--sp-2);
    }
    .src {
      font-size: var(--fs-xl);
    }
    .prompt {
      font-size: var(--fs-m);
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
