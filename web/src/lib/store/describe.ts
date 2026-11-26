// A saved game in words, for the lists (the landing, /play).
import { getLocale } from '#lib/paraglide/runtime.js';
import { m } from '#lib/paraglide/messages.js';
import type { GameHeader } from './types';

export function modeLabel(h: GameHeader): string {
  return { hotseat: m.mode_hotseat, computer: m.mode_computer, watch: m.mode_watch, replay: m.mode_replay }[h.mode]();
}

/** Who must act, or how it ended. */
export function statusLine(h: GameHeader): string {
  if (h.result) return h.result;
  if (h.pending !== undefined) return m.game_to_act({ n: h.pending + 1 });
  return '';
}

export function livesLine(h: GameHeader): string {
  return m.game_lives({ lives: h.summary.life.join(' / ') });
}

/** "3 minutes ago", in the page's language. */
export function ago(t: number, now = Date.now()): string {
  const rtf = new Intl.RelativeTimeFormat(getLocale(), { numeric: 'auto' });
  const s = Math.round((t - now) / 1000);
  const steps: [Intl.RelativeTimeFormatUnit, number][] = [
    ['second', 60],
    ['minute', 60],
    ['hour', 24],
    ['day', 7],
    ['week', 4.35],
    ['month', 12],
    ['year', Infinity],
  ];
  let v = s;
  for (const [unit, size] of steps) {
    if (Math.abs(v) < size) return rtf.format(Math.round(v), unit);
    v /= size;
  }
  return rtf.format(Math.round(v), 'year');
}
