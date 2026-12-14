"""Parse the sentences that `say` made, with the same parser as the measurements: circle.py SAID OUT.

Each line of SAID is a unit without a tree; OUT is the same with the first tree, or "-". Prints how many have one parse.
"""
import collections
import multiprocessing
import os
import sys

import pgf

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '../../harness'))
from common import BUILD  # noqa: E402

lang = None


def init():
    global lang
    lang = pgf.readPGF(os.path.join(BUILD, 'gf/Oracle.pgf')).languages['OracleEng']


def parse(text):
    """The first tree and the number of different ones, up to 20."""
    trees = {}
    try:
        for _, t in lang.parse(text):
            trees[str(t)] = None
            if len(trees) >= 20:
                break
    except pgf.ParseError:
        pass
    return text, (next(iter(trees), '-'), len(trees))


if __name__ == '__main__':
    said, out = sys.argv[1:]
    rows = [line.rstrip('\n').split('\t') for line in open(said)]
    texts = sorted({c[10] for c in rows})
    with multiprocessing.Pool(int(os.environ.get("WORKERS", "0")) or None, initializer=init) as pool:
        memo = dict(pool.imap_unordered(parse, texts, chunksize=20))
    with open(out, 'w') as f:
        for c in rows:
            c[9] = memo[c[10]][0]
            f.write('\t'.join(c) + '\n')
    n = collections.Counter(min(k, 2) for _, k in memo.values())
    print(f'different sentences\t{len(memo)}\nwith one tree\t{n[1]}\nwith several\t{n[2]}\nthat do not parse\t{n[0]}')
