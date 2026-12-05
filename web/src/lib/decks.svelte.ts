// Deck lists ("4 Shock" lines; "Commander: Name", or lines under a "Commander" heading, for
// the commanders: crates/tcg-play `parse_deck`). The decks themselves are the library's
// (store/library.svelte.ts).

export type DeckList = Map<string, number>;

/** The list's entries, the commanders and the sideboard apart. A "Sideboard" heading starts the
 * sideboard, which runs to the next heading (blank lines inside it don't end it); a line "SB: 2 Name"
 * is a sideboard card wherever it is. */
function entries(text: string): { main: DeckList; commanders: string[]; side: DeckList } {
  const main: DeckList = new Map();
  const side: DeckList = new Map();
  const commanders: string[] = [];
  let heading = false;
  let inSide = false;
  for (const raw of text.split('\n')) {
    let l = raw.trim();
    if (l.startsWith('#')) continue;
    if (!l) {
      heading = false;
      continue;
    }
    if (/^commanders?:?$/i.test(l)) {
      heading = true;
      inSide = false;
      continue;
    }
    if (/^(sideboard|side board):?$/i.test(l)) {
      heading = false;
      inSide = true;
      continue;
    }
    if (/^(deck|main|mainboard|maindeck|battlefield):?$/i.test(l)) {
      heading = inSide = false;
      continue;
    }
    const sb = /^sb\s*:\s*(.+)$/i.exec(l);
    if (sb) l = sb[1].trim();
    const named = /^commander\s*:\s*(.+)$/i.exec(l);
    if (named) l = named[1].trim();
    const r = /^(\d+)x?\s+(.+)$/i.exec(l);
    const [n, name] = r ? [parseInt(r[1]), r[2].trim()] : [1, l];
    if (named || (heading && !sb)) commanders.push(name);
    else if (sb || inSide) side.set(name, (side.get(name) ?? 0) + n);
    else main.set(name, (main.get(name) ?? 0) + n);
  }
  // A commander also listed with the others is one card (903.5b).
  for (const c of commanders) {
    const n = main.get(c);
    if (n === 1) main.delete(c);
    else if (n) main.set(c, n - 1);
  }
  return { main, commanders, side };
}

/** The sideboard of a list (not part of the deck a game is played with). */
export const sideboardOf = (text: string): DeckList => entries(text).side;

/** Every card of the list, the commanders too. */
export function parseDeck(text: string): DeckList {
  const { main, commanders } = entries(text);
  for (const c of commanders) main.set(c, (main.get(c) ?? 0) + 1);
  return main;
}

export const commandersOf = (text: string): string[] => entries(text).commanders;

/** The list with these commanders (none: not a Commander deck). */
export function setCommanders(text: string, names: string[]): string {
  return formatDeck(parseDeck(text), names);
}

/** `commanders` are among the list's cards; a sideboard, if any, follows under its heading. */
export function formatDeck(d: DeckList, commanders: string[] = [], side: DeckList = new Map()): string {
  const left = new Map(d);
  for (const c of commanders) left.set(c, (left.get(c) ?? 1) - 1);
  const lines = (m: DeckList) => [...m].filter(([, n]) => n > 0).map(([name, n]) => `${n} ${name}`);
  const sb = lines(side);
  return [...commanders.map((c) => `Commander: ${c}`), ...lines(left), ...(sb.length ? ['', 'Sideboard', ...sb] : [])].join('\n');
}

export const deckSize = (d: DeckList) => [...d.values()].reduce((a, b) => a + b, 0);
