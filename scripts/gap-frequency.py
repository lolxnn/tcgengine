#!/usr/bin/env python3
"""How common is each vocabulary gap across all of Magic? (standard library only)

    scripts/gap-frequency.py [--examples]

Every `cards/sets/*-gaps.tsv` line is: oracle_id, name, gap, pattern, count, class. The pattern
is a case-insensitive regular expression over Oracle text (all faces) naming the gap's
template. This script counts the distinct Oracle cards in Scryfall's `oracle_cards` bulk file
(downloaded once, cached in target/scryfall/, git-ignored) whose text matches, and writes:

  count  the number of matching cards in scope: `game:paper (legal:vintage OR restricted:vintage)`, the
         usual definition of real Magic (no Acorn/Un cards, no Shahrazad, no tokens)
  class  general (>= 10 cards): build a construct now;
         recurring (2-9): build it when a second set needs it;
         one-off (1): leave it blocked or compose it; never engine code for it.

The count ranks work; it isn't exact (a template may be worded several ways, a phrase may
appear in unrelated text), so patterns near a threshold deserve a look (--examples prints a few
matching card names per pattern).
"""
import glob, os, re, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import scryfall_bulk  # noqa: E402
import corpus  # noqa: E402

_PAPER = None

ROOT = scryfall_bulk.ROOT


def in_scope(c):
    """The corpus scope (corpus.SCOPE)."""
    global _PAPER
    if _PAPER is None:
        _PAPER = corpus.paper_ids()
    return corpus.in_scope(c, _PAPER)


def oracle_texts():
    out = []
    for c in scryfall_bulk.records('oracle_cards'):
        if not in_scope(c):
            continue
        text = c.get('oracle_text') or '\n'.join(f.get('oracle_text', '') for f in c.get('card_faces') or [])
        out.append((c['name'], text))
    return out


def classify(n):
    return 'general' if n >= 10 else 'recurring' if n >= 2 else 'one-off'


def main():
    examples = '--examples' in sys.argv
    texts = oracle_texts()
    print(f'{len(texts)} Oracle cards', file=sys.stderr)
    for path in sorted(glob.glob(os.path.join(ROOT, 'cards/sets/*-gaps.tsv'))):
        lines = open(path).read().splitlines()
        header = '# oracle_id\tname\tvocabulary gap (arch: cards.gaps)\tOracle pattern (regex)\tcards with it (all of Magic)\tclass'
        out = [header]
        rows = []
        for l in lines:
            if l.startswith('#') or not l.strip():
                continue
            f = l.split('\t')
            f += [''] * (6 - len(f))
            pattern = f[3]
            if pattern:
                rx = re.compile(pattern, re.I)
                hits = [n for n, t in texts if rx.search(t)]
                f[4], f[5] = str(len(hits)), classify(len(hits))
                rows.append((len(hits), f[1], f[2], hits[:5]))
            else:
                f[4], f[5] = '', 'unclassified'
            out.append('\t'.join(f[:6]))
        open(path, 'w').write('\n'.join(out) + '\n')
        print(f'\n{os.path.basename(path)}')
        for n, name, gap, hits in sorted(rows, key=lambda r: -r[0]):
            print(f'  {n:5}  {classify(n):9}  {name}: {gap}')
            if examples:
                print(f'         e.g. {", ".join(hits)}')


if __name__ == '__main__':
    main()
