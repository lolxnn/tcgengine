<script lang="ts">
  // Both life totals over the game (one point per change), with a tick at each new turn.
  import type { LifePoint } from '../lib/game.svelte';

  let { points, width = 200, height = 70, axes = false }: { points: LifePoint[]; width?: number; height?: number; axes?: boolean } = $props();

  const seats = $derived(points[0]?.lives.map((_, i) => i) ?? []);
  const pad = $derived(axes ? 26 : 4);
  const max = $derived(Math.max(20, ...points.flatMap((p) => p.lives)));
  const min = $derived(Math.min(0, ...points.flatMap((p) => p.lives)));
  const x = (i: number) => pad + (i / Math.max(1, points.length - 1)) * (width - pad - 4);
  const y = (v: number) => 4 + (1 - (v - min) / Math.max(1, max - min)) * (height - 8 - (axes ? 14 : 0));
  const path = (seat: number) => points.map((p, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(p.lives[seat]).toFixed(1)}`).join(' ');
  const area = (seat: number) =>
    points.length > 1 ? `${path(seat)} L${x(points.length - 1).toFixed(1)},${y(min).toFixed(1)} L${x(0).toFixed(1)},${y(min).toFixed(1)} Z` : '';
  const turns = $derived(points.map((p, i) => ({ i, t: p.turn })).filter((p, i, a) => i === 0 || p.t !== a[i - 1].t));
</script>

<!-- Without axes (a sparkline) it stretches to its container's width: the drawing scales, its lines
     don't (non-scaling strokes); with no change yet it draws nothing. With axes (labels that must
     not stretch) it keeps its width. -->
{#if axes || points.length > 1}
<svg
  width={axes ? width : '100%'}
  {height}
  viewBox="0 0 {width} {height}"
  preserveAspectRatio={axes ? 'xMidYMid meet' : 'none'}
  class="chart"
  role="img"
  aria-label="Life totals over the game"
>
  {#if axes}
    {#each [0, 10, 20, max > 20 ? max : null].filter((v): v is number => v !== null) as v (v)}
      <line x1={pad} x2={width - 4} y1={y(v)} y2={y(v)} stroke="var(--line)" stroke-dasharray="3 4" />
      <text x={pad - 4} y={y(v) + 4} text-anchor="end" class="ax">{v}</text>
    {/each}
    {#each turns as t (t.i)}
      <line x1={x(t.i)} x2={x(t.i)} y1={height - 14} y2={height - 10} stroke="var(--muted)" />
      {#if t.t % (turns.length > 16 ? 4 : 2) === 0}<text x={x(t.i)} y={height - 1} text-anchor="middle" class="ax">T{t.t}</text>{/if}
    {/each}
  {/if}
  {#if points.length > 1}
    <!-- Flat fills (no gradient: arch: web.kit). -->
    <!-- Each seat in its color: the areas only with two (more would cover each other). -->
    {#each seats as i (i)}
      {#if seats.length === 2}<path d={area(i)} fill="var(--seat-{i})" fill-opacity="0.14" />{/if}
    {/each}
    {#each seats as i (i)}
      <path d={path(i)} fill="none" stroke="var(--seat-{i})" stroke-width="2" vector-effect="non-scaling-stroke" />
    {/each}
  {:else}
    <text x={width / 2} y={height / 2} text-anchor="middle" class="ax">No life changes yet</text>
  {/if}
</svg>
{/if}

<style>
  .chart {
    display: block;
    overflow: visible;
  }
  .ax {
    fill: var(--muted);
    font-size: 10px;
  }
</style>
