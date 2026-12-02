"""Draw a random sample of playable cards that no blind check and no scenario has looked at yet (master plan
step 5, the baseline audit; standard library only).

    python3 -I scripts/sample-unchecked.py SEED N OUT [--at COMMIT]
    python3 -I scripts/sample-unchecked.py SEED N OUT --batch-cards FILE

N is a count, or a percentage of the pool (`15%`, rounded up). With `--batch-cards FILE` the pool is the
batch's own cards instead (FILE: one stem per line, `#` lines skipped): phase 2's blind draw, 15% of a
batch (`python3 -I scripts/sample-unchecked.py SEED 15% OUT --batch-cards BATCH.txt`). Then
`scripts/blind-workspace.py create NAME OUT` builds the worktree without them.

The pool: every card with a gate row whose result is `pass` in the verification record (`cards/verify/`),
less every card with a `blind` or `scenario` row. The sample: N stems drawn from the sorted pool with
`random.Random(SEED).sample`, written sorted to OUT, one stem per line, after two `#` lines saying how it
was drawn.

The pool depends on the record, which grows: `--at COMMIT` reads `cards/verify/` as it was at that commit
(through `git show`) instead of the working tree. Step 5's sample (`cards/census/step5/sample.txt`):

    python3 -I scripts/sample-unchecked.py 20261202 100 OUT --at 4e35ac7c

(seed 20261202, 100 of 6,869.)
"""
import csv
import glob
import os
import random
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def record_files(at):
    """(name, text) of each record file, in name order: the working tree's, or at a commit's."""
    if at is None:
        for path in sorted(glob.glob(os.path.join(ROOT, 'cards/verify/*.tsv'))):
            with open(path, encoding='utf-8') as f:
                yield os.path.basename(path), f.read()
        return
    git = ['git', '-C', ROOT]
    names = subprocess.run(git + ['ls-tree', '--name-only', at, 'cards/verify/'], capture_output=True, text=True,
                           check=True, timeout=60).stdout.split()
    for name in sorted(n for n in names if n.endswith('.tsv')):
        text = subprocess.run(git + ['show', f'{at}:{name}'], capture_output=True, text=True, check=True,
                              timeout=60).stdout
        yield os.path.basename(name), text


def main():
    args = sys.argv[1:]
    opts = {}
    for o in ('--at', '--batch-cards'):
        if o in args:
            i = args.index(o)
            opts[o] = args[i + 1]
            del args[i:i + 2]
    at = opts.get('--at')
    if len(args) != 3 or (at and '--batch-cards' in opts):
        sys.exit(__doc__)
    seed, out = int(args[0]), args[2]
    count = lambda size: -(-size * int(args[1][:-1]) // 100) if args[1].endswith('%') else int(args[1])
    if '--batch-cards' in opts:
        with open(opts['--batch-cards'], encoding='utf-8') as f:
            pool = sorted({l.strip() for l in f if l.strip() and not l.startswith('#')})
        n = count(len(pool))
        sample = sorted(random.Random(seed).sample(pool, n))
        with open(out, 'w', encoding='utf-8') as f:
            f.write(f'# sample: seed {seed}, {n} of the {len(pool)} cards of {opts["--batch-cards"]}\n')
            f.write(f'# drawn by scripts/sample-unchecked.py ({args[1]})\n')
            f.writelines(s + '\n' for s in sample)
        print(f'pool {len(pool)} (the batch); sample {len(sample)} -> {out}')
        return
    gate, checked = set(), set()
    for _, text in record_files(at):
        rows = csv.DictReader((l for l in text.splitlines() if not l.startswith('#')), delimiter='\t')
        for r in rows:
            if r['check'] == 'gate' and r['result'] == 'pass':
                gate.add(r['card'])
            elif r['check'] in ('blind', 'scenario'):
                checked.add(r['card'])
    pool = sorted(gate - checked)
    n = count(len(pool))
    sample = sorted(random.Random(seed).sample(pool, n))
    where = f' at {at}' if at else ''
    with open(out, 'w', encoding='utf-8') as f:
        f.write(f'# sample: seed {seed}, {n} of {len(pool)} playable cards with no blind or scenario row\n')
        f.write(f'# (gate pass: {len(gate)}; with a blind or scenario row: {len(checked & gate)}); drawn by '
                f'scripts/sample-unchecked.py{where}\n')
        f.writelines(s + '\n' for s in sample)
    print(f'pool {len(pool)} (gate {len(gate)}, checked {len(checked & gate)}); sample {len(sample)} -> {out}')


if __name__ == '__main__':
    main()
