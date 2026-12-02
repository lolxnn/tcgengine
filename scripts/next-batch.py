#!/usr/bin/env python3
"""Pick the next conversion batch of phase 2: the most-played unattempted cards (docs/MASTER_PLAN.md,
phase 2: by Commander play, Scryfall `edhrec_rank` ascending, cards with no rank last; standard
library only).

    python3 -I scripts/next-batch.py --out NAME [--count N] [--after FILE...] [--named-only]
    python3 -I scripts/next-batch.py --out NAME --missing-raw     (names of the batch with no raw file)

Writes cards/sets/NAME.tsv: `#` lines saying how it was selected, then rows `n, oracle_id, name,
edhrec_rank` (the cards/sets list format: the first three columns are what every reader takes).
Prints what was skipped between the first rank and the batch's last, and why.

A card is picked when it is in the corpus store (target/corpus/cards.jsonl: the corpus scope,
`scripts/corpus.py`; the ranks are its Scryfall snapshot) and
  - we don't play it: no `cards/oracle` file, not a vanilla or basic raw file (`corpus.ours`);
  - it isn't quarantined: a `quarantine` row of cards/gaps.tsv lists it (docs/corpus/problematic-cards.md);
  - no gap is known for it, by `gaps.card_gaps`: no certain gap (a layout, keyword, cost symbol or
    type the language lacks), no open row whose `blocked` column names it (a conversion attempt said
    so), no clean pattern row whose pattern matches its text (the rule since `edhrec-2001`).
    `--named-only` drops the last test: pattern matches don't skip a card;
  - it isn't in a FILE given with `--after` (an earlier batch not yet converted: any cards/sets list,
    by its oracle_id column).

The store is read, never rebuilt: if it is missing, build it on purpose (`scripts/corpus.py`,
which downloads Scryfall's bulk files). Then import the raw text of the batch's cards that lack one:
    python3 -I scripts/next-batch.py --out NAME --missing-raw > NAMES
    xargs -d '\\n' -a NAMES python3 -I scripts/scryfall-import.py --list NAME --cards
"""
import collections, datetime, glob, os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import corpus  # noqa: E402
import gaps  # noqa: E402

ROOT = corpus.ROOT


def usage(msg=''):
    sys.exit((msg + '\n\n' if msg else '') + __doc__)


def parse(argv):
    opts = {'count': 100, 'after': [], 'out': None, 'named_only': False, 'missing_raw': False}
    i = 0
    while i < len(argv):
        a = argv[i]
        if a == '--count':
            opts['count'] = int(argv[i + 1])
            i += 2
        elif a == '--out':
            opts['out'] = argv[i + 1]
            i += 2
        elif a == '--after':
            i += 1
            while i < len(argv) and not argv[i].startswith('--'):
                opts['after'].append(argv[i])
                i += 1
        elif a == '--named-only':
            opts['named_only'], i = True, i + 1
        elif a == '--missing-raw':
            opts['missing_raw'], i = True, i + 1
        else:
            usage(f'unknown argument {a}')
    if not opts['out']:
        usage('--out NAME is required')
    return opts


def list_ids(path):
    """The oracle ids of a cards/sets list (its second column), `#` lines skipped."""
    with open(path, encoding='utf-8') as f:
        return {l.split('\t')[1] for l in f if l.strip() and not l.startswith('#') and '\t' in l}


def rank_key(c):
    r = c.get('edhrec_rank')
    return (r is None, r or 0, c['name'])


def missing_raw(out):
    have = {os.path.basename(f)[:-4].rsplit('--', 1)[-1] for f in glob.glob(os.path.join(ROOT, 'cards/raw/*.txt'))}
    path = os.path.join(ROOT, f'cards/sets/{out}.tsv')
    with open(path, encoding='utf-8') as f:
        for l in f:
            if l.strip() and not l.startswith('#'):
                col = l.rstrip('\n').split('\t')
                if col[1] not in have:
                    print(col[2])


def main():
    o = parse(sys.argv[1:])
    if o['missing_raw']:
        return missing_raw(o['out'])
    if not os.path.exists(corpus.STORE):
        sys.exit(f'no corpus store at {os.path.relpath(corpus.STORE, ROOT)}: build it on purpose with '
                 'scripts/corpus.py (it downloads the Scryfall bulk files)')
    cards = corpus.load()
    rows = gaps.read()
    known = gaps.card_gaps(rows, cards)  # unplayed, unquarantined cards -> their known gaps
    if o['named_only']:
        clean, _ = gaps.pattern_classifiers(rows, cards)
        by_id = {c['id']: c for c in cards}
        for oid, gs in known.items():
            text = gaps.oracle_text(by_id[oid])
            known[oid] = {g for g in gs if not (g in clean and clean[g].search(text))
                          or oid in rows[g]['blocked'].split(',')}
    quarantined = {i for r in rows.values() if r['status'] == 'quarantine' for i in r['blocked'].split(',') if i}
    after = set()
    for path in o['after']:
        after |= list_ids(path)

    picked, skipped = [], collections.Counter()
    gap_counts = collections.Counter()
    for c in sorted(cards, key=rank_key):
        if len(picked) >= o['count']:
            break
        if c['ours']:
            skipped['played (a .card file, or vanilla/basic raw)'] += 1
        elif c['id'] in quarantined:
            skipped['quarantined'] += 1
        elif c['id'] in after:
            skipped['in an --after list'] += 1
        elif known.get(c['id']):
            gs = known[c['id']]
            blocked = {g for g in gs if c['id'] in rows.get(g, {}).get('blocked', '').split(',')}
            certain = {g for g in gs if g.split('/')[0] in gaps.CERTAIN_KINDS} - blocked
            why = 'blocked (named by an attempt)' if blocked else 'certain gap' if certain else 'pattern match'
            skipped[why] += 1
            gap_counts.update(gs)
        else:
            picked.append(c)
    if not picked:
        sys.exit('no card left to pick')

    store = os.path.relpath(corpus.STORE, ROOT)
    snap = sorted(os.path.basename(p) for p in glob.glob(os.path.join(ROOT, 'target/scryfall/oracle_cards-*')))
    cmd = 'python3 -I scripts/next-batch.py --out ' + o['out'] + (f' --count {o["count"]}' if o['count'] != 100 else '')
    cmd += ''.join(f' --after {p}' for p in o['after']) + (' --named-only' if o['named_only'] else '')
    first, last = picked[0].get('edhrec_rank'), picked[-1].get('edhrec_rank')
    path = os.path.join(ROOT, f'cards/sets/{o["out"]}.tsv')
    with open(path, 'w', encoding='utf-8') as f:
        f.write(f'# {o["out"]}: the {len(picked)} most-played unattempted cards (phase 2, docs/MASTER_PLAN.md), '
                f'edhrec_rank {first}-{last}\n')
        f.write(f'# selected {datetime.date.today().isoformat()} by `{cmd}` from {store} '
                f'({", ".join(snap) or "Scryfall snapshot unknown"})\n')
        f.write('# n\toracle_id\tname\tedhrec_rank\n')
        for n, c in enumerate(picked, 1):
            f.write(f'{n}\t{c["id"]}\t{c["name"]}\t{c.get("edhrec_rank") or ""}\n')
    print(f'{len(picked)} cards, edhrec_rank {first}-{last} -> {os.path.relpath(path, ROOT)}')
    print('skipped in that range: ' + ', '.join(f'{n} {why}' for why, n in skipped.most_common()))
    print('gaps of the skipped unplayed cards (most frequent): '
          + ', '.join(f'{g} {n}' for g, n in gap_counts.most_common(12)))


if __name__ == '__main__':
    main()
