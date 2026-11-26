<script lang="ts">
  // One page of the app at many window sizes at once (docs/architectures/web.md §6.4): each in a
  // frame of exactly that size (its media queries answer to the frame), scaled down to fit here.
  // `?path=/play/watch` picks the page, `&sizes=390x844,844x390` the sizes; "Find overflow" lists
  // what sticks out of each frame's window. Development only (a
  // built server answers 404: hooks.server.ts); its labels are for developers and stay English.
  import { page } from '$app/state';

  const PRESETS = '360x640,390x844,844x390,768x1024,1024x768,1280x720,1366x768,1920x1080';
  const path = $derived(page.url.searchParams.get('path') ?? '/play/watch');
  const sizes = $derived(
    (page.url.searchParams.get('sizes') ?? PRESETS)
      .split(',')
      .map((x) => x.split('x').map(Number))
      .filter(([w, h]) => w > 0 && h > 0),
  );
  /** Every frame at the same scale, so sizes compare as they are (`&scale=0.75`). */
  let scale = $state(Number(page.url.searchParams.get('scale')) || 0.5);
  let key = $state(0);
  let frames = $state<HTMLIFrameElement[]>([]);
  /** What sticks out of each frame's window (the outermost such elements), after "Find overflow". */
  let over = $state<Record<string, string[]>>({});

  const name = (e: Element) => {
    const cls = [...e.classList].filter((c) => !c.startsWith('svelte-')).join('.');
    const text = (e.textContent ?? '').trim().replace(/\s+/g, ' ').slice(0, 24);
    return `${e.tagName.toLowerCase()}${cls ? '.' + cls : ''}${text ? ` "${text}"` : ''}`;
  };

  /** Three kinds of trouble, in each frame:
   * - out of the window: an element past its edges;
   * - cut off: a control (button, select, input, link) not wholly inside an ancestor that clips
   *   (overflow other than visible), unless that ancestor scrolls on purpose (overflow auto or scroll);
   * - squeezed: a control or text block whose own content is wider than it (its text cut or spilling). */
  function findOverflow() {
    const found: Record<string, string[]> = {};
    for (const f of frames) {
      const d = f?.contentDocument;
      const w = f?.contentWindow;
      if (!d || !w) continue;
      const shown = (e: Element) => {
        const r = e.getBoundingClientRect();
        const cs = w.getComputedStyle(e);
        return r.width > 0 && r.height > 0 && cs.visibility !== 'hidden' && !e.closest('[inert], [hidden]');
      };
      const all = [...d.querySelectorAll('body *')].filter(shown);
      const out: string[] = [];
      // Inside something that scrolls (a row of opponents, a list): reached by scrolling, not lost.
      const scrolled = (e: Element) => {
        for (let a = e.parentElement; a && a !== d.body; a = a.parentElement) {
          const cs = w.getComputedStyle(a);
          if (/auto|scroll/.test(cs.overflowX + cs.overflowY) && (a.scrollWidth > a.clientWidth || a.scrollHeight > a.clientHeight)) return true;
        }
        return false;
      };
      const past = all.filter((e) => {
        const r = e.getBoundingClientRect();
        return (r.right > w.innerWidth + 1 || r.left < -1 || r.bottom > w.innerHeight + 1) && !scrolled(e);
      });
      for (const e of past.filter((e) => !past.includes(e.parentElement!))) out.push(`out of the window: ${name(e)}`);
      for (const e of all.filter((e) => e.matches('button, select, input, a, [role=button]'))) {
        const r = e.getBoundingClientRect();
        for (let a = e.parentElement; a && a !== d.body; a = a.parentElement) {
          const cs = w.getComputedStyle(a);
          if (cs.overflowX === 'visible' && cs.overflowY === 'visible') continue;
          if (/auto|scroll/.test(cs.overflowX + cs.overflowY)) break;
          const b = a.getBoundingClientRect();
          if (r.left < b.left - 1 || r.right > b.right + 1 || r.top < b.top - 1 || r.bottom > b.bottom + 1) {
            out.push(`cut off by ${name(a).split(' ')[0]}: ${name(e)}`);
            break;
          }
        }
        if (e.scrollWidth > e.clientWidth + 1 && e.tagName !== 'SELECT' && e.tagName !== 'INPUT') out.push(`squeezed: ${name(e)}`);
      }
      found[f.title] = [...new Set(out)].slice(0, 12);
    }
    over = found;
  }
</script>

<svelte:head><title>Sizes · dev</title></svelte:head>

<div class="sizes">
  <header>
    <b>{path}</b>
    <label>Scale <input type="range" min="0.2" max="1" step="0.05" bind:value={scale} /> {Math.round(scale * 100)}%</label>
    <button type="button" onclick={() => key++}>Reload all</button>
    <button type="button" onclick={findOverflow}>Find overflow</button>
  </header>
  {#key key}
    <div class="grid">
      {#each sizes as [w, h], i (`${w}x${h}`)}
        {@const o = over[`${w}x${h}`]}
        <figure style:width="{w * scale}px">
          <figcaption>{w} × {h}{#if o}{o.length ? ' · sticks out:' : ' · nothing sticks out'}{/if}</figcaption>
          <div class="frame" style:width="{w * scale}px" style:height="{h * scale}px">
            <iframe bind:this={frames[i]} title="{w}x{h}" src={path} style:width="{w}px" style:height="{h}px" style:scale={scale}></iframe>
          </div>
          {#if o?.length}<ul>{#each o as x, j (j)}<li>{x}</li>{/each}</ul>{/if}
        </figure>
      {/each}
    </div>
  {/key}
</div>

<style>
  .sizes {
    height: 100dvh;
    overflow: auto;
    padding: var(--sp-3);
  }
  header {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
    margin-bottom: var(--sp-3);
  }
  .grid {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: var(--sp-4);
  }
  figure {
    margin: 0;
    flex: none;
  }
  figcaption {
    height: 20px;
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  ul {
    margin: var(--sp-1) 0 0;
    padding: 0;
    list-style: none;
    color: var(--danger);
    font: var(--fs-xs) / 1.4 ui-monospace, monospace;
    overflow-wrap: anywhere;
  }
  .frame {
    overflow: hidden;
    outline: 1px solid var(--line-strong);
  }
  iframe {
    border: 0;
    transform-origin: 0 0;
  }
</style>
