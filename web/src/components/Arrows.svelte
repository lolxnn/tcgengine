<script lang="ts">
  // Arrows over the table: what a spell or ability on the stack targets, what a blocker blocks, whom
  // an attacker attacks. Each leaves its source's edge (a dot) and arcs into the middle of what it
  // points at; a dark outline keeps it readable over card art. Red for a target or an attack, blue
  // for a block; dashed while only a candidate (the target under the pointer) or not yet blocked.
  // Redrawn every frame (a few paths), so they follow layout changes, resizing and animations.
  import { onMount } from 'svelte';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import { inFx } from '../lib/fx';
  import { declare } from '../lib/declare.svelte';

  let layer: SVGGElement;

  function rectOf(id: string) {
    const el = document.querySelector(`[data-board] [data-id="${id}"]`);
    if (!el) return null;
    const r = el.getBoundingClientRect();
    return r.width ? r : null;
  }
  const COLOR = { t: '#e5484d', a: '#e5484d', b: '#5aa0ff' };
  function arrow(from: string, to: string, kind: 't' | 'a' | 'b', dashed = false) {
    const a = rectOf(from);
    const b = rectOf(to);
    if (!a || !b) return '';
    const tx = b.left + b.width / 2;
    const ty = b.top + b.height / 2;
    // From the source's edge that faces the target.
    const cx0 = a.left + a.width / 2;
    const cy0 = a.top + a.height / 2;
    const side = Math.abs(tx - cx0) / a.width > Math.abs(ty - cy0) / a.height;
    const x1 = side ? (tx < cx0 ? a.left : a.right) : cx0;
    const y1 = side ? cy0 : ty < cy0 ? a.top : a.bottom;
    // A little before the target's center, so the head lands on it.
    const len = Math.hypot(tx - x1, ty - y1) || 1;
    const x2 = tx + ((x1 - tx) / len) * 6;
    const y2 = ty + ((y1 - ty) / len) * 6;
    // Bowed upward (or sideways for a vertical arrow) by a third of its length.
    const bow = len * 0.3;
    const mx = (x1 + x2) / 2 + (Math.abs(y2 - y1) > Math.abs(x2 - x1) ? (x2 > x1 ? -bow : bow) * 0.5 : 0);
    const my = (y1 + y2) / 2 - (Math.abs(y2 - y1) > Math.abs(x2 - x1) ? 0 : bow);
    const d = `M${x1.toFixed(1)} ${y1.toFixed(1)} Q ${mx.toFixed(1)} ${my.toFixed(1)} ${x2.toFixed(1)} ${y2.toFixed(1)}`;
    const dash = dashed ? ' stroke-dasharray="9 7"' : '';
    return (
      `<path d="${d}" fill="none" stroke="#121212" stroke-width="8" stroke-linecap="round" opacity=".8"${dash}/>` +
      `<path d="${d}" fill="none" stroke="${COLOR[kind]}" stroke-width="4" stroke-linecap="round" marker-end="url(#ah-${kind})"${dash}/>` +
      `<circle cx="${x1.toFixed(1)}" cy="${y1.toFixed(1)}" r="5" fill="${COLOR[kind]}" stroke="#121212" stroke-width="2"/>`
    );
  }

  onMount(() => {
    let last = '';
    let raf = 0;
    const tick = () => {
      const s = game.state;
      const out: string[] = [];
      if (s) {
        for (const o of s.stack) for (const t of o.targets) out.push(arrow(o.id, t, 't'));
        // What just came and went (table/Played.svelte), to its targets still on the board, while it is
        // shown (an arrow needs both ends on the page).
        for (const p of game.played) for (const t of p.r.ids.slice(1)) out.push(arrow(`played${p.key}`, t, 't'));
        const blocked = new Set(s.battlefield.flatMap((o) => o.blocking));
        for (const o of s.battlefield) {
          for (const a of o.blocking) out.push(arrow(o.id, a, 'b'));
          // 508.1b: to the player or planeswalker it attacks (dashed until it is blocked or not).
          if (o.attacking && !blocked.has(o.id) && o.attacks) out.push(arrow(o.id, o.attacks, 'a', true));
        }
        if (ui.hoverTarget && s.pending?.type === 'target' && s.stack.length)
          out.push(arrow(s.stack[s.stack.length - 1].id, ui.hoverTarget, 't', true));
        // A creature chosen to attack or block (lib/declare): to the aim under the pointer.
        const d = ui.declaring;
        if (d && ui.hoverTarget && declare.targets.has(ui.hoverTarget))
          out.push(arrow(d.source, ui.hoverTarget, d.kind === 'block' ? 'b' : 'a', true));
      }
      const html = out.join('');
      if (html !== last) {
        last = html;
        layer.innerHTML = html;
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  });
</script>

<svg class="arrows" {@attach inFx}>
  <defs>
    {#each Object.entries(COLOR) as [k, c] (k)}
      <marker id="ah-{k}" viewBox="0 0 12 12" refX="6" refY="6" markerWidth="5" markerHeight="5" orient="auto" markerUnits="strokeWidth">
        <path d="M1 1L11 6L1 11L3.5 6z" fill={c} stroke="#121212" stroke-width="1" stroke-linejoin="round" />
      </marker>
    {/each}
  </defs>
  <g bind:this={layer}></g>
</svg>

<style>
  /* In the motion layer (lib/fx.ts, `inFx`), the whole of it: over the ghosts, under the rest. */
  .arrows {
    position: absolute;
    inset: 0;
    inline-size: 100%;
    block-size: 100%;
    pointer-events: none;
    z-index: 2;
    overflow: visible;
  }
</style>
