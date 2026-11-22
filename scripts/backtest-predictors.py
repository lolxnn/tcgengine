#!/usr/bin/env python3
"""K8 M1: score predictors of "this card needs a construct we don't have" against history.
(standard library only; docs/archive/plans/k8-corpus-analysis.md §1, §4)

    scripts/backtest-predictors.py

For each backtest set, the cards converted before it are what was known; the set's first-pass
blocked list, read from git at the commit that recorded it, is the truth. A predictor says a
card is blocked when it has a feature no known card had. Reported per predictor: recall,
precision, and, for the slot predictor, the calibration (blocked share by the number of unseen
slot values, with Wilson 95% intervals).

Predictors: `line` (normalized ability lines), `sentence`, `slot` (the slot values of
scripts/oracle-analysis.py). A new predictor is a function card -> set of features; add it to
PREDICTORS and it is scored the same way.
"""
import collections, importlib.util, math, os, re, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, 'scripts'))
_spec = importlib.util.spec_from_file_location('oracle_analysis', os.path.join(ROOT, 'scripts/oracle-analysis.py'))
oa = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(oa)

# (set, sets converted before it, commit whose gaps file is the set's first pass)
BACKTESTS = [('som', ['m12'], '445485d'), ('isd', ['m12', 'som'], 'a71a8e1')]


def set_ids(name):
    path = os.path.join(ROOT, f'cards/sets/{name}.tsv')
    return list(dict.fromkeys(l.split('\t')[1] for l in open(path) if l.strip() and not l.startswith('#')))


def first_pass_blocked(name, commit):
    text = subprocess.run(['git', 'show', f'{commit}:cards/sets/{name}-gaps.tsv'], cwd=ROOT,
                          capture_output=True, text=True, check=True).stdout
    return {l.split('\t')[0] for l in text.splitlines() if l.strip() and not l.startswith('#')}


def analysed_cards():
    """oracle_id -> {'lines': [...], 'slots': {(slot, value), ...}} for the in-scope corpus."""
    cards = [c for c in oa.scryfall_bulk.records('oracle_cards') if oa.in_scope(c)]
    subtypes = set()
    for c in cards:
        for _, _, tl in oa.faces(c):
            if '—' in tl:
                subtypes.update(w for w in tl.split('—', 1)[1].split() if w[:1].isupper())
    norm = oa.Normalizer(subtypes)
    out = {}
    for c in cards:
        kw = [k.lower() for k in c.get('keywords') or []]
        lines, slots = [], collections.defaultdict(set)
        for k in kw:
            slots['keyword'].add(k)
        for name, text, tl in oa.faces(c):
            text = norm.self_refs(re.sub(r'\s*\([^)]*\)', '', text), name)
            for line in (l.strip() for l in text.split('\n')):
                if line:
                    lines.append(norm(line))
                    oa.analyse_ability(line, tl, kw, norm, slots)
        out[c['oracle_id']] = {'lines': lines, 'slots': {(k, v) for k, vs in slots.items() for v in vs}}
    return out


PREDICTORS = {
    'line': lambda a: set(a['lines']),
    'sentence': lambda a: {s for l in a['lines'] for s in re.split(r'(?<=[.])\s+|, then ', l) if s},
    'slot': lambda a: a['slots'],
}


def wilson(k, n, z=1.96):
    if n == 0:
        return 0.0, 1.0
    p = k / n
    d = 1 + z * z / n
    c = (p + z * z / (2 * n)) / d
    h = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / d
    return c - h, c + h


def main():
    cards = analysed_cards()
    calib = collections.defaultdict(lambda: [0, 0])
    for target, prior, commit in BACKTESTS:
        known = {i for s in prior for i in set_ids(s) if i in cards}
        tgt = [i for i in set_ids(target) if i in cards and i not in known]
        truth = first_pass_blocked(target, commit) & set(tgt)
        print(f'{target}: {len(tgt)} new cards, {len(truth)} blocked in the first pass ({commit})')
        for name, feats in PREDICTORS.items():
            seen = set().union(*(feats(cards[i]) for i in known))
            pred = {i for i in tgt if not feats(cards[i]) <= seen}
            tp = len(pred & truth)
            print(f'  {name:9} predicted {len(pred):3}  recall {tp / max(len(truth), 1):4.0%}  '
                  f'precision {tp / max(len(pred), 1):4.0%}')
            if name == 'slot':
                for i in tgt:
                    u = min(len(feats(cards[i]) - seen), 3)
                    calib[u][0] += 1
                    calib[u][1] += i in truth
    print('slot calibration over all backtests: unseen slot values -> blocked share [95% interval]')
    for u in sorted(calib):
        n, k = calib[u]
        lo, hi = wilson(k, n)
        print(f'  {u}{"+" if u == 3 else " "}  n={n:3}  {k / n:4.0%}  [{lo:.0%}, {hi:.0%}]')


if __name__ == '__main__':
    main()
