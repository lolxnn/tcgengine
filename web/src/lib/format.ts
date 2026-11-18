// Engine values in words.

/** "Win(PlayerId(1))" → "Player 2 wins"; "Draw" → "Draw". */
export function outcomeText(o: string | null): string {
  if (!o) return '';
  const w = /Win\(PlayerId\((\d+)\)\)/.exec(o);
  if (w) return `Player ${+w[1] + 1} wins`;
  return o.replace(/\(.*\)$/, '');
}
