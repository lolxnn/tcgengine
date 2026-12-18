#!/usr/bin/env python3
"""Source files over the size limit (the code-structure draft's P5, owner's decision 4, 2026-12-13).

Size is a symptom: the gate warns about a non-test source file over LIMIT lines and lists it, unless
`scripts/file-sizes-exceptions.tsv` names it with a reason. It never fails the gate. An exception for a file
that is gone or back under the limit is listed too, so the list doesn't go stale.

  python3 -I scripts/file-sizes.py        the warnings (exit 0 always)
"""
import os, re, subprocess, sys

LIMIT = 1200
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXCEPTIONS = os.path.join(ROOT, 'scripts', 'file-sizes-exceptions.tsv')
SOURCE = re.compile(r'^(crates/.*\.rs|web/src/.*\.(ts|svelte)|scripts/.*\.py|fragarach/(src|app|harness|tracker|grammar)/.*\.(hs|py|gf))$')
TEST = re.compile(r'(^|/)tests?/|(^|/)tests?\.rs$|_tests?\.rs$|\.test\.ts$|\.spec\.ts$')


def exceptions():
    out = {}
    if not os.path.exists(EXCEPTIONS):
        return out
    for n, line in enumerate(open(EXCEPTIONS, encoding='utf-8'), 1):
        line = line.rstrip('\n')
        if not line or line.startswith('#'):
            continue
        path, _, reason = line.partition('\t')
        if not reason.strip():
            print(f'file-sizes-exceptions.tsv:{n}: {path} has no reason (path<TAB>reason)')
            continue
        out[path] = reason.strip()
    return out


def main():
    files = subprocess.run(['git', 'ls-files'], cwd=ROOT, capture_output=True, text=True, check=True).stdout.split()
    excused = exceptions()
    over = []
    for f in files:
        if not SOURCE.match(f) or TEST.search(f):
            continue
        p = os.path.join(ROOT, f)
        if not os.path.exists(p):
            continue
        n = sum(1 for _ in open(p, encoding='utf-8', errors='replace'))
        if n > LIMIT and f not in excused:
            over.append((n, f))
    for f in sorted(excused):
        p = os.path.join(ROOT, f)
        if not os.path.exists(p):
            print(f'  exception for {f}: the file is gone (drop the line)')
        elif sum(1 for _ in open(p, encoding='utf-8', errors='replace')) <= LIMIT:
            print(f'  exception for {f}: back under {LIMIT} lines (drop the line)')
    if over:
        print(f'  {len(over)} source files over {LIMIT} lines (a warning; excused with a reason in '
              f'scripts/file-sizes-exceptions.tsv):')
        for n, f in sorted(over, reverse=True):
            print(f'    {n:5}  {f}')
    else:
        print(f'  no source file over {LIMIT} lines')
    return 0


if __name__ == '__main__':
    sys.exit(main())
