#!/usr/bin/env python3
"""How much of the most-played cards is playable: the milestone measure of docs/MASTER_PLAN.md, phase 2 (standard
library only).

    python3 -I scripts/rank-status.py [CUTOFF...]      (default: 5000)

For each cutoff: the corpus cards with `edhrec_rank` up to it (target/corpus/cards.jsonl, `scripts/corpus.py`),
how many we play, and why the others aren't: quarantined, a known gap (`gaps.card_gaps`), or none known.
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import corpus  # noqa: E402
import gaps  # noqa: E402


def main():
    if any(not a.isdigit() for a in sys.argv[1:]):
        sys.exit(__doc__)
    cards, rows = corpus.load(), gaps.read()
    known = gaps.card_gaps(rows, cards)
    quarantined = {i for r in rows.values() if r['status'] == 'quarantine' for i in r['blocked'].split(',') if i}
    for cutoff in [int(a) for a in sys.argv[1:]] or [5000]:
        top = [c for c in cards if c.get('edhrec_rank') and c['edhrec_rank'] <= cutoff]
        played = sum(bool(c['ours']) for c in top)
        rest = [c for c in top if not c['ours']]
        quar = sum(c['id'] in quarantined for c in rest)
        gap = sum(c['id'] not in quarantined and bool(known.get(c['id'])) for c in rest)
        print(f'top {cutoff}: {played} of {len(top)} playable ({100 * played / len(top):.1f}%); '
              f'{gap} with a known gap, {quar} quarantined, {len(rest) - gap - quar} with none known')


if __name__ == '__main__':
    main()
