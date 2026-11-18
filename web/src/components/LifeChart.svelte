<script lang="ts">
  // Both life totals over the game (one point per change), with a tick at each new turn.
  import type { LifePoint } from '../lib/game.svelte';

  let { points, width = 200, height = 70, axes = false }: { points: LifePoint[]; width?: number; height?: number; axes?: boolean } = $props();

  const pad = $derived(axes ? 26 : 4);
  const max = $derived(Math.max(20, ...points.flatMap((p) => p.lives)));
  const min = $derived(Math.min(0, ...points.flatMap((p) => p.lives)));
  const x = (i: number) => pad + (i / Math.max(1, points.length - 1)) * (width - pad - 4);
  const y = (v: number) => 4 + (1 - (v - min) / Math.max(1, max - min)) * (height - 8 - (axes ? 14 : 0));
  const path = (seat: 0 | 1) => points.map((p, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(p.lives[seat]).toFixed(1)}`).join(' ');
  const area = (seat: 0 | 1) =>
    points.length > 1 ? `${path(seat)} L${x(points.length - 1).toFixed(1)},${y(min).toFixed(1)} L${x(0).toFixed(1)},${y(min).toFixed(1)} Z` : '';
  const turns = $derived(points.map((p, i) => ({ i, t: p.turn })).filter((p, i, a) => i === 0 || p.t !== a[i - 1].t));
</script>

<svg {width} {height} viewBox="0 0 {width} {height}" class="chart" role="img" aria-label="Life totals over the game">
  <defs>
    <linearGradient id="g0" x1="0" x2="0" y1="0" y2="1"><stop offset="0" stop-color="var(--p0)" stop-opacity=".35" /><stop offset="1" stop-color="var(--p0)" stop-opacity="0" /></linearGradient>
    <linearGradient id="g1" x1="0" x2="0" y1="0" y2="1"><stop offset="0" stop-color="var(--p1)" stop-opacity=".35" /><stop offset="1" stop-color="var(--p1)" stop-opacity="0" /></linearGradient>
  </defs>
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
    <path d={area(0)} fill="url(#g0)" />
    <path d={area(1)} fill="url(#g1)" />
    <path d={path(0)} fill="none" stroke="var(--p0)" stroke-width="2" />
    <path d={path(1)} fill="none" stroke="var(--p1)" stroke-width="2" />
  {:else}
    <text x={width / 2} y={height / 2} text-anchor="middle" class="ax">No life changes yet</text>
  {/if}
</svg>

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
