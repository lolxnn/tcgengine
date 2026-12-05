<script lang="ts">
  // Every kit component in every state (docs/architectures/web.md §6): where a new component, or a
  // change to one, is looked at, in the dark theme and at phone width. Development only (a built
  // server answers 404: hooks.server.ts); its labels are for developers and stay English.
  import Button from '#lib/kit/Button.svelte';
  import Checkbox from '#lib/kit/Checkbox.svelte';
  import Dialog from '#lib/kit/Dialog.svelte';
  import Field from '#lib/kit/Field.svelte';
  import IconButton from '#lib/kit/IconButton.svelte';
  import { keys, useKeys } from '#lib/kit/keys.svelte.ts';
  import NumberInput from '#lib/kit/NumberInput.svelte';
  import Panel from '#lib/kit/Panel.svelte';
  import Select from '#lib/kit/Select.svelte';
  import TextArea from '#lib/kit/TextArea.svelte';
  import TextInput from '#lib/kit/TextInput.svelte';
  import Avatar from '#lib/kit/Avatar.svelte';
  import ManaCost from '#lib/kit/ManaCost.svelte';
  import SymbolText from '#lib/kit/SymbolText.svelte';
  import ManaPool from '#lib/kit/ManaPool.svelte';
  import ManaSymbol from '#lib/kit/ManaSymbol.svelte';
  import Scroller from '#lib/kit/Scroller.svelte';
  import Split from '#lib/kit/Split.svelte';
  import Splitter from '#lib/kit/Splitter.svelte';
  import ZoneButton from '#lib/kit/ZoneButton.svelte';
  import { toast } from '#lib/kit/toast.svelte.ts';
  import CardImage from '#lib/kit/CardImage.svelte';
  import CardStack from '#lib/kit/CardStack.svelte';
  import Menu from '#lib/kit/Menu.svelte';
  import SearchBox from '#lib/kit/SearchBox.svelte';
  import SegmentedControl from '#lib/kit/SegmentedControl.svelte';

  const COLORS = [
    ['Surfaces', ['--surface-0', '--surface-1', '--surface-2', '--surface-sunken', '--control', '--control-hover']],
    ['Lines and text', ['--line', '--line-strong', '--text', '--text-muted']],
    ['Accent and states', ['--accent', '--accent-surface', '--accent-text', '--ok', '--pick', '--danger', '--danger-surface', '--block']],
    ['Seats', ['--seat-0', '--seat-1', '--seat-2', '--seat-3', '--seat-4', '--seat-5', '--seat-6', '--seat-7']],
    ['Mana', ['--mana-w', '--mana-u', '--mana-b', '--mana-r', '--mana-g', '--mana-c']],
  ] as const;

  let text = $state('');
  let search = $state('');
  let num = $state<number | null>(7);
  let area = $state('4 Shock\n20 Mountain');
  let choice = $state('ai');
  let on = $state(true);
  let box = $state(false);
  let pressed = $state(false);
  type Shown = '' | 's' | 'm' | 'l' | 'full' | 'stack' | 'blocking';
  // `?dialog=m` opens one at once (a link to a state, and screenshots without clicks).
  let dialog = $state<Shown>((new URLSearchParams(location.search).get('dialog') ?? '') as Shown);
  let inner = $state(false);
  let panel = $state(false);
  let splitX = $state<Record<string, number>>({ a: 1, b: 2, c: 1 });
  let splitY = $state<Record<string, number>>({ top: 1, bottom: 1 });
  let showC = $state(true);
  let paneTop = $state(120);
  let paneLeft = $state(260);
  let lastKey = $state('');
  let seg = $state<'stacks' | 'grid' | 'list'>('stacks');
  let fruit = $state('');
  const FRUITS = ['Apple', 'Apricot', 'Banana', 'Cherry', 'Grape', 'Lemon', 'Mango', 'Orange', 'Peach', 'Pear'];
  const IMG = (id: string) => `https://cards.scryfall.io/normal/front/${id[0]}/${id[1]}/${id}.jpg`;

  // The page's own layer: shows which key reached it (none while a dialog is open).
  useKeys({
    down: (e: KeyboardEvent) => {
      lastKey = e.key;
      return false;
    },
    help: () => [{ keys: 'any', label: 'Shown under "Keyboard" on this page' }],
  });
</script>

<svelte:head><title>Kit</title></svelte:head>

<main>
  <h1>Kit</h1>
  <p class="muted">Every component of <code>src/lib/kit/</code>, in every state. Resize to phone width (760 px) for the compact forms.</p>

  <section>
    <h2>Tokens</h2>
    {#each COLORS as [group, names] (group)}
      <h3>{group}</h3>
      <div class="swatches">
        {#each names as n (n)}<div class="swatch"><span style:background="var({n})"></span><code>{n}</code></div>{/each}
      </div>
    {/each}
    <h3>Type</h3>
    {#each ['--fs-xs', '--fs-s', '--fs-m', '--fs-l', '--fs-xl', '--fs-2xl'] as f (f)}
      <div style:font-size="var({f})">{f}: The quick brown fox casts Lightning Bolt</div>
    {/each}
    <h3>Spacing</h3>
    <div class="spaces">
      {#each ['--sp-1', '--sp-2', '--sp-3', '--sp-4', '--sp-5', '--sp-6'] as s (s)}<div><span style:width="var({s})"></span><code>{s}</code></div>{/each}
    </div>
  </section>

  <section>
    <h2>Button</h2>
    <div class="row">
      <Button variant="primary">Primary</Button>
      <Button>Secondary</Button>
      <Button variant="quiet">Quiet</Button>
      <Button variant="danger">Danger</Button>
      <Button variant="primary" kbd="Space">With a key</Button>
      <Button busy>Busy</Button>
      <Button disabled>Disabled</Button>
    </div>
    <div class="row">
      <Button size="s">Small</Button>
      <Button size="l" variant="primary">Large</Button>
    </div>
    <div class="narrow"><Button wide variant="primary">Wide</Button></div>
    <h3>IconButton</h3>
    <div class="row">
      <IconButton label="Play"><svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M7 5l12 7-12 7z" fill="currentColor" /></svg></IconButton>
      <IconButton label="Toggle" pressed={pressed} onclick={() => (pressed = !pressed)}><svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><circle cx="12" cy="12" r="6" fill="currentColor" /></svg></IconButton>
      <IconButton label="Disabled" disabled><svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" stroke="currentColor" stroke-width="2" /></svg></IconButton>
    </div>
  </section>

  <section>
    <h2>Fields</h2>
    <div class="grid">
      <Field label="TextInput" id="k-text" hint="A hint under it"><TextInput id="k-text" bind:value={text} placeholder="Type here" /></Field>
      <Field label="Search" id="k-search" hint="Escape clears it"><TextInput id="k-search" search bind:value={search} placeholder="Search cards" /></Field>
      <Field label="NumberInput" id="k-num"><NumberInput id="k-num" bind:value={num} min={0} /></Field>
      <Field label="Select" id="k-sel"><Select id="k-sel" bind:value={choice} options={[['human', 'A person'], ['ai', 'The computer'], ['random', 'Random moves']]} /></Field>
      <Field label="With an error" id="k-err" error="Not a playable card: Black Lotus"><TextInput id="k-err" value="Black Lotus" /></Field>
      <Field label="Inline" id="k-inl" inline><NumberInput id="k-inl" value={3} /></Field>
    </div>
    <Field label="TextArea (mono)" id="k-area"><TextArea id="k-area" mono rows={4} bind:value={area} /></Field>
    <div class="row">
      <Checkbox bind:checked={on} toggle label="A toggle (applies at once)" />
      <Checkbox bind:checked={box} label="A checkbox (part of a form)" />
    </div>
  </section>

  <section>
    <h2>Dialog</h2>
    <div class="row">
      <Button onclick={() => (dialog = 's')}>Small</Button>
      <Button onclick={() => (dialog = 'm')}>Medium, with a footer</Button>
      <Button onclick={() => (dialog = 'l')}>Large, centered</Button>
      <Button onclick={() => (dialog = 'full')}>Full on a phone</Button>
      <Button onclick={() => (dialog = 'stack')}>Stacked</Button>
      <Button onclick={() => (dialog = 'blocking')}>Not dismissable</Button>
    </div>
    <p class="muted">The last key the page itself received: <code>{lastKey || '—'}</code> (a dialog holds it back; {keys.blocked ? 'blocked now' : 'not blocked now'}).</p>
    <h2>Panel</h2>
    <Button onclick={() => (panel = !panel)}>{panel ? 'Close' : 'Open'} the panel</Button>
    <h2>Toast</h2>
    <div class="row">
      <Button onclick={() => toast.show('Deck saved')}>A notice</Button>
      <Button variant="danger" onclick={() => toast.error('The engine stopped: the game is kept, reload to play on.')}>An error</Button>
    </div>
  </section>

  <section>
    <h2>Mana</h2>
    <h3>ManaSymbol: every file, then a few without one (drawn)</h3>
    <div class="row wrap">
      {#each ['W', 'U', 'B', 'R', 'G', '0', '1', '2', '10', '20', 'X', 'W/U', 'U/W', '2/G', 'G/P', 'P', 'S', 'T', 'Q', '½', '∞', 'C', 'E', 'G/W/P'] as s (s)}
        <span class="sym"><ManaSymbol sym={s} size="22px" /><code>{s}</code></span>
      {/each}
    </div>
    <h3>ManaCost and ManaPool</h3>
    <div class="row">
      <ManaCost cost={'{2}{G}{G}'} /> <ManaCost cost={'{X}{U}{U}{R/P}'} size="20px" />
      <span>Pool: <ManaPool pool={[0, 0, 0, 0, 2, 0]} /> <ManaPool pool={[1, 0, 0, 5, 0, 2]} /></span>
      <span>Counts: <ManaPool variant="counts" pool={[1, 2, 0, 5, 3, 2]} size="1rem" /></span>
    </div>
    <h3>SymbolText</h3>
    <div class="row">
      <span><SymbolText text={'Tap Forest for {G}'} /></span>
      <Button size="s"><SymbolText text={'{2}{U}, {T}: Draw a card.'} /></Button>
      <span><SymbolText text={'{T}: Add {C}{C}. {Q}: Untap. Pay {W/P} or 2 life.'} /></span>
    </div>
  </section>

  <section>
    <h2>CardImage, CardStack</h2>
    <p class="muted">A card: its image; a drawn face where there's none (or it fails to load), readable at any width; children laid over it. Hover or hold one for the preview.</p>
    <div class="row cards-demo">
      {#each [9, 6, 4] as w (w)}
        <div style:inline-size="{w}rem"><CardImage name="Lightning Bolt" img={IMG('7673784e-db4b-43a1-8d55-1bb9fc1e284f')} text={'Lightning Bolt deals 3 damage to any target.'} /></div>
      {/each}
      {#each [9, 4] as w (w)}
        <div style:inline-size="{w}rem"><CardImage name="Goblin" types="Creature — Goblin" text={'Haste\n{T}: Add {R}.'} token /></div>
      {/each}
      <div style:inline-size="9rem"><CardImage name="A broken image" img="https://cards.scryfall.io/none.jpg" types="Instant" text={'Draw a card.'} /></div>
      <div style:inline-size="9rem"><CardImage name="Lightning Bolt" img={IMG('7673784e-db4b-43a1-8d55-1bb9fc1e284f')}><span class="over">×4</span></CardImage></div>
    </div>
    <h3>CardStack (the title bars showing; the hovered card lifts its neighbors off)</h3>
    <div style:inline-size="9rem">
      <CardStack>
        {#each ['4f616706-ec97-4923-bb1e-11a69fbaa1f8', '7673784e-db4b-43a1-8d55-1bb9fc1e284f', 'fc817e07-c1f3-469f-9cf7-0945dea7400f'] as id (id)}
          <CardImage name="Card {id.slice(0, 4)}" img={IMG(id)} />
        {/each}
      </CardStack>
    </div>
  </section>

  <section>
    <h2>SegmentedControl, Menu, SearchBox</h2>
    <div class="row">
      <SegmentedControl label="Layout" bind:value={seg} options={[['stacks', 'Stacks'], ['grid', 'Grid'], ['list', 'List']]} />
      <SegmentedControl label="Layout, small" size="s" bind:value={seg} options={[['stacks', 'Stacks'], ['grid', 'Grid'], ['list', 'List']]} />
      <Menu label="Import / Export" items={[{ label: 'Copy the list', onselect: () => toast.show('Copied') }, { label: 'Disabled', onselect: () => {}, disabled: true }, 'separator', { label: 'Delete', onselect: () => toast.show('Deleted'), danger: true }]} />
      <Menu label="Actions" icon items={[{ label: 'Open', onselect: () => {} }, { label: 'Duplicate', onselect: () => {} }]} />
    </div>
    <div style:max-inline-size="24rem">
      <SearchBox label="Fruit" placeholder="Search a fruit" bind:value={fruit} items={FRUITS.filter((f) => fruit && f.toLowerCase().includes(fruit.toLowerCase()))} key={(f) => f} onpick={(f) => toast.show(f)} empty="No fruit">
        {#snippet row(f, active)}<span class:muted={!active}>{f}</span>{/snippet}
      </SearchBox>
    </div>
  </section>

  <section>
    <h2>Avatar, ZoneButton</h2>
    <div class="row">
      <Avatar name="Ana" /><Avatar name="Bo" size={44} /><Avatar name="cy" size={28} />
    </div>
    <div class="row">
      <ZoneButton icon="library" label="Library" count={64} />
      <ZoneButton icon="hand" label="Hand" count={7} />
      <ZoneButton icon="grave" label="Graveyard" count={9} thumb="https://cards.scryfall.io/normal/front/7/6/7673784e-db4b-43a1-8d55-1bb9fc1e284f.jpg?1783903008" />
      <ZoneButton icon="exile" label="Exile" count={0} thumb="" />
      <ZoneButton icon="command" label="Command zone · tax 2" count="+2" thumb="https://cards.scryfall.io/normal/front/8/2/824b2d73-2151-4e5e-9f05-8f63e2bdcaa9.jpg?1783909065" />
    </div>
    <h3>Bare (a player's header)</h3>
    <div class="row">
      <ZoneButton variant="bare" icon="library" label="Library" count={64} />
      <ZoneButton variant="bare" icon="hand" label="Hand" count={7} />
      <ZoneButton variant="bare" icon="grave" label="Graveyard" count={9} />
      <ZoneButton variant="bare" icon="exile" label="Exile" count={0} />
      <ZoneButton variant="bare" icon="command" label="Command zone · tax 2" count="+2" active />
    </div>
  </section>

  <section>
    <h2>Split</h2>
    <p class="muted">
      Regions and the handles between them: drag a handle, or focus it and use the arrow keys. Each region stops at its
      floor (CSS: <code>--floor-a</code> 6rem, <code>--floor-b</code> 8rem, <code>--floor-c</code> 4rem here) and answers at once when dragged back.
    </p>
    <label class="row"><input type="checkbox" bind:checked={showC} /> Region C (a region that comes and goes, as the stack does)</label>
    <div class="splitdemo">
      <Split class="demo-x" regions={showC ? ['a', 'b', 'c'] : ['a', 'b']} shares={splitX} axis="x" label="Resize these regions" onchange={(s) => (splitX = s)}>
        {#snippet region(id)}
          {#if id === 'b'}
            <Split class="demo-y" regions={['top', 'bottom']} shares={splitY} axis="y" label="Resize top and bottom" onchange={(s) => (splitY = s)}>
              {#snippet region(r)}<div class="pane">{r} · {(splitY[r] ?? 1).toFixed(2)}</div>{/snippet}
            </Split>
          {:else}
            <div class="pane">{id} · {(splitX[id] ?? 1).toFixed(2)}</div>
          {/if}
        {/snippet}
      </Split>
    </div>
    <h3>Splitter (the handle alone)</h3>
    <div class="panes" style:--top="{paneTop}px" style:--left="{paneLeft}px">
      <div class="pane">top {Math.round(paneTop)}px</div>
      <Splitter axis="y" label="Resize the top pane" onmove={(d) => (paneTop = Math.max(40, Math.min(260, paneTop + d)))} />
      <div class="bottom">
        <div class="pane">left {Math.round(paneLeft)}px</div>
        <Splitter axis="x" label="Resize the left pane" onmove={(d) => (paneLeft = Math.max(80, Math.min(600, paneLeft + d)))} />
        <div class="pane">right</div>
      </div>
    </div>
  </section>

  <section>
    <h2>Scroller</h2>
    <p class="muted">The one way anything on the game screen scrolls: a thin bar, and the edge fading where more continues.</p>
    <div class="row">
      <Scroller class="demo-scroll-y">
        {#each { length: 24 } as _, i (i)}<p>Line {i + 1} of a list taller than its region.</p>{/each}
      </Scroller>
      <Scroller axis="x" class="demo-scroll-x">
        {#each { length: 16 } as _, i (i)}<Button size="s">Option {i + 1}</Button>{/each}
      </Scroller>
      <Scroller class="demo-scroll-y"><p>Content that fits: no fade, no bar.</p></Scroller>
    </div>
  </section>
</main>

{#snippet footer()}
  <Button variant="primary" onclick={() => (dialog = '')}>Confirm</Button>
  <Button variant="quiet" onclick={() => (dialog = '')}>Cancel</Button>
{/snippet}

{#if dialog === 's'}
  <Dialog title="A small dialog" size="s" onclose={() => (dialog = '')}><p>Escape, the backdrop or ✕ closes it.</p></Dialog>
{:else if dialog === 'm'}
  <Dialog title="With a footer" size="m" onclose={() => (dialog = '')} {footer}>
    {#each Array(12) as _, i (i)}<p>A line of content, number {i + 1}: the body scrolls, the footer stays.</p>{/each}
  </Dialog>
{:else if dialog === 'l'}
  <Dialog title="Large and centered" size="l" align="center" onclose={() => (dialog = '')}><p>For a question that stands on its own.</p></Dialog>
{:else if dialog === 'full'}
  <Dialog title="The whole screen on a phone" size="xl" full onclose={() => (dialog = '')} {footer}><p>On a large screen, an extra-large dialog.</p></Dialog>
{:else if dialog === 'stack'}
  <Dialog title="Under" size="m" onclose={() => (dialog = '')}>
    <p>Open another over it; Escape closes the top one first.</p>
    <Button onclick={() => (inner = true)}>Open another</Button>
    <Button onclick={() => toast.show('A toast over two dialogs')}>A toast over it</Button>
  </Dialog>
{:else if dialog === 'blocking'}
  <Dialog title="Not dismissable" size="s" dismiss={false} onclose={() => (dialog = '')} {footer}>
    <p>No ✕ and no backdrop: its buttons decide (Escape still calls onclose, which may put it aside).</p>
  </Dialog>
{/if}
{#if inner}
  <Dialog title="Over" size="s" align="center" onclose={() => (inner = false)}><p>The one on top.</p></Dialog>
{/if}
{#if panel}
  <!-- A panel docks where its parent puts it (the game gives it a column of its grid). -->
  <div class="dock">
    <Panel title="A panel" width="22rem" onclose={() => (panel = false)}>
      <p>The page beside it stays live: type in a field, press keys.</p>
    </Panel>
  </div>
{/if}

<style>
  .dock {
    position: fixed;
    inset-block: 0;
    inset-inline-end: 0;
    display: grid;
  }
  main {
    max-width: 980px;
    margin: 0 auto;
    padding: var(--sp-5) var(--sp-4) 120px;
    height: 100vh;
    overflow: auto;
  }
  section {
    margin: var(--sp-6) 0;
  }
  h1 {
    font-size: var(--fs-2xl);
  }
  h2 {
    font-size: var(--fs-xl);
    border-bottom: 1px solid var(--line);
    padding-bottom: var(--sp-2);
  }
  h3 {
    font-size: var(--fs-m);
    color: var(--text-muted);
    margin: var(--sp-4) 0 var(--sp-2);
  }
  .muted {
    color: var(--text-muted);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    margin: var(--sp-2) 0;
  }
  .cards-demo {
    align-items: flex-start;
  }
  .over {
    position: absolute;
    inset-block-start: 4%;
    inset-inline-end: 4%;
    padding: 0 6px;
    border-radius: var(--radius-s);
    background: var(--surface-0);
    font-weight: 700;
  }
  .narrow {
    max-width: 280px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: var(--sp-4);
    margin-bottom: var(--sp-4);
  }
  .swatches {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: var(--sp-2);
  }
  .swatch {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .swatch span {
    width: 28px;
    height: 28px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
  }
  .spaces div {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin: var(--sp-1) 0;
  }
  .spaces span {
    height: 12px;
    background: var(--accent);
  }
  .wrap {
    flex-wrap: wrap;
  }
  .sym {
    display: inline-flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    min-width: 44px;
  }
  .splitdemo {
    display: grid;
    height: 260px;
    border: 1px solid var(--line);
    background: var(--surface-1);
  }
  .splitdemo :global(.demo-x) {
    --floor-a: 6rem;
    --floor-b: 8rem;
    --floor-c: 4rem;
  }
  .splitdemo :global(.demo-y) {
    --floor-top: 3rem;
    --floor-bottom: 3rem;
  }
  :global(.demo-scroll-y) {
    width: 240px;
    height: 140px;
    border: 1px solid var(--line);
    padding: 0 var(--sp-2);
  }
  :global(.demo-scroll-x) {
    display: flex;
    gap: var(--sp-1);
    width: 260px;
    padding: var(--sp-2);
    border: 1px solid var(--line);
  }
  .panes {
    display: flex;
    flex-direction: column;
    height: 320px;
    border: 1px solid var(--line);
  }
  .panes > .pane {
    height: var(--top);
  }
  .bottom {
    flex: 1;
    display: flex;
    min-height: 0;
  }
  .bottom > .pane:first-child {
    width: var(--left);
  }
  .bottom > .pane:last-child {
    flex: 1;
  }
  .pane {
    padding: var(--sp-2);
    background: var(--surface-1);
    color: var(--text-muted);
  }
  code {
    font-family: var(--font-mono);
    font-size: var(--fs-s);
  }
</style>
