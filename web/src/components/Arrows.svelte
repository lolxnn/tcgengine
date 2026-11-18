<script lang="ts">
  // Targets (yellow), attacks (red), blocks (blue): redrawn every frame (cheap: a few paths), so
  // they follow layout changes, image loads, scrolling and animations.
  import { onMount } from 'svelte';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';

  let layer: SVGGElement;

  function centerOf(id: string) {
    const el = document.querySelector(`[data-board] [data-id="${id}"], #left [data-id="${id}"]`);
    if (!el) return null;
    const r = el.getBoundingClientRect();
    if (!r.width) return null;
    return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
  }
  const COLOR = { t: '#f4d06f', a: '#ff5a4a', b: '#5aa0ff' };
  function arrow(from: string, to: string, kind: 't' | 'a' | 'b', dashed = false) {
    const a = centerOf(from);
    const b = centerOf(to);
    if (!a || !b) return '';
    const mx = (a.x + b.x) / 2 + (b.y - a.y) * 0.15;
    const my = (a.y + b.y) / 2 - (b.x - a.x) * 0.15;
    return `<path d="M${a.x.toFixed(1)},${a.y.toFixed(1)} Q${mx.toFixed(1)},${my.toFixed(1)} ${b.x.toFixed(1)},${b.y.toFixed(1)}" stroke="${COLOR[kind]}" stroke-width="3" fill="none" opacity=".9" ${dashed ? 'stroke-dasharray="7 5"' : ''} marker-end="url(#ah-${kind})" filter="url(#glow)"/>`;
  }

  onMount(() => {
    let last = '';
    let raf = 0;
    const tick = () => {
      const s = game.state;
      const out: string[] = [];
      if (s) {
        for (const o of s.stack) for (const t of o.targets) out.push(arrow(o.id, t, 't'));
        const blocked = new Set(s.battlefield.flatMap((o) => o.blocking));
        for (const o of s.battlefield) {
          for (const a of o.blocking) out.push(arrow(o.id, a, 'b'));
          if (o.attacking && !blocked.has(o.id)) out.push(arrow(o.id, 'p' + (1 - o.controller), 'a', true));
        }
        if (ui.hoverTarget && s.pending?.type === 'target' && s.stack.length)
          out.push(arrow(s.stack[s.stack.length - 1].id, ui.hoverTarget, 't', true));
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

<svg class="arrows">
  <defs>
    <filter id="glow"><feGaussianBlur stdDeviation="2" result="b" /><feMerge><feMergeNode in="b" /><feMergeNode in="SourceGraphic" /></feMerge></filter>
    <marker id="ah-t" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0L10,5L0,10z" fill="#f4d06f" /></marker>
    <marker id="ah-a" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0L10,5L0,10z" fill="#ff5a4a" /></marker>
    <marker id="ah-b" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0L10,5L0,10z" fill="#5aa0ff" /></marker>
  </defs>
  <g bind:this={layer}></g>
</svg>

<style>
  .arrows {
    position: fixed;
    left: 0;
    top: 0;
    width: 100vw;
    height: 100vh;
    pointer-events: none;
    z-index: 25;
    overflow: visible;
  }
</style>
