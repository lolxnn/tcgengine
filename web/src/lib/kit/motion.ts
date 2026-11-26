// Durations for Svelte transitions, read from the motion tokens (tokens.css), so the animation
// setting and the system's reduced motion apply to them as they do to CSS.
export function duration(token: '--dur' | '--dur-fast' = '--dur'): number {
  if (typeof document === 'undefined') return 0;
  const v = getComputedStyle(document.documentElement).getPropertyValue(token).trim();
  const ms = parseFloat(v);
  return Number.isFinite(ms) ? (v.endsWith('ms') ? ms : ms * 1000) : 0;
}
