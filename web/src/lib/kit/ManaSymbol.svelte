<script lang="ts" module>
  // The symbol files in static/icons/mana, by what is written between the braces ("G", "2/W", "G/P",
  // "T"). Hybrids are named in the order the files use; the other order is accepted too.
  const FILES = new Set(
    '0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 100 1000000 W U B R G X Y Z S T Q P half infinity CHAOS HR HW WU UB BR RG GW WB UR BG RW GU 2W 2U 2B 2R 2G WP UP BP RP GP'.split(' '),
  );
  const ALIAS: Record<string, string> = { '½': 'half', '1/2': 'half', '∞': 'infinity' };

  /** The file for a symbol, or null when there is none (it is then drawn as text). */
  export function symbolFile(sym: string): string | null {
    const s = sym.trim().toUpperCase();
    if (ALIAS[s]) return ALIAS[s];
    const flat = s.replace(/\//g, '');
    if (FILES.has(flat)) return flat;
    // A hybrid written the other way round ("U/W" for the file "WU").
    const parts = s.split('/');
    if (parts.length === 2 && FILES.has(parts[1] + parts[0])) return parts[1] + parts[0];
    return null;
  }

  const WORDS: Record<string, string> = {
    W: 'white', U: 'blue', B: 'black', R: 'red', G: 'green', C: 'colorless', S: 'snow', T: 'tap', Q: 'untap', E: 'energy', X: 'X',
  };
  export function symbolTitle(sym: string): string {
    const s = sym.toUpperCase();
    const p = /^([WUBRG])\/P$/.exec(s);
    if (p) return `{${s}}: ${WORDS[p[1]]} mana or 2 life`;
    return WORDS[s] ? `{${s}}: ${WORDS[s]}` : `{${s}}`;
  }
</script>

<script lang="ts">
  // One mana symbol (or tap, untap, snow…), as printed on cards: `<ManaSymbol sym="G" />`. Its size
  // follows the text around it unless `size` is given. A symbol without a file (colorless {C},
  // energy {E}, a Phyrexian hybrid) is drawn as its letters in a plain disc.
  import { asset } from '$app/paths';

  let { sym, size = '' }: { sym: string; size?: string } = $props();

  const file = $derived(symbolFile(sym));
  const title = $derived(symbolTitle(sym));
</script>

{#if file}
  <img class="ms" src={asset(`icons/mana/${file}.svg` as Parameters<typeof asset>[0])} alt={`{${sym}}`} {title} style:--size={size || undefined} />
{:else}
  <span class="ms text" {title} role="img" aria-label={`{${sym}}`} style:--size={size || undefined}>{sym === 'C' ? '◇' : sym}</span>
{/if}

<style>
  .ms {
    display: inline-block;
    width: var(--size, 1.05em);
    height: var(--size, 1.05em);
    vertical-align: -0.15em;
    flex: none;
  }
  .text {
    display: inline-grid;
    place-items: center;
    border-radius: 50%;
    background: var(--mana-c);
    color: var(--mana-ink);
    font-size: calc(var(--size, 1.05em) * 0.6);
    font-weight: 700;
    line-height: 1;
    overflow: hidden;
  }
</style>
