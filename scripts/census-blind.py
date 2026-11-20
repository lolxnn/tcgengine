#!/usr/bin/env python3
"""A copy of the converted cards without a batch's own files, for a blind second conversion.
(standard library only; cards/census/review-c2.md: a second run's searches over cards/oracle
showed it the first conversions it was meant to check)

    scripts/census-blind.py BATCH STEMS_FILE     writes target/census-blind/BATCH/oracle/

STEMS_FILE lists the batch's stems, one per line. The copy holds every other cards/oracle/*.card
file; the second run searches the copy, not cards/oracle, so its searches can't show it the first
conversion. Prints the copy's path.
"""
import os, shutil, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    batch, stems_file = sys.argv[1], sys.argv[2]
    stems = {l.strip() for l in open(stems_file, encoding='utf-8') if l.strip()}
    out = os.path.join(ROOT, 'target/census-blind', batch, 'oracle')
    if os.path.exists(out):
        shutil.rmtree(out)
    os.makedirs(out)
    src = os.path.join(ROOT, 'cards/oracle')
    kept = left_out = 0
    for name in sorted(os.listdir(src)):
        if not name.endswith('.card'):
            continue
        if name[:-5] in stems:
            left_out += 1
            continue
        shutil.copy2(os.path.join(src, name), os.path.join(out, name))
        kept += 1
    if left_out != len(stems):
        sys.exit(f'{len(stems) - left_out} of the batch stems have no file in cards/oracle')
    print(os.path.relpath(out, ROOT))
    print(f'{kept} cards copied, {left_out} left out', file=sys.stderr)


if __name__ == '__main__':
    main()
