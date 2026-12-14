"""Which words does the typed IR still lack, and what is each worth?

Reads build/refused.tsv (`types refused`) and build/uses.tsv (`census`), both of the work set.
A word is known if a program that fits uses it. For each other word: the programs that use it, and those where it is
the only thing missing. Then how far the commonest words would get, and random examples.

    python3 -I passes/explore/missing.py [words to show, default 60] [examples each, default 0]
"""
import collections
import os
import random
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../harness"))
from common import BUILD  # noqa: E402

show = int(sys.argv[1]) if len(sys.argv) > 1 else 60
each = int(sys.argv[2]) if len(sys.argv) > 2 else 0

why, text = collections.defaultdict(list), collections.defaultdict(list)
for line in open(os.path.join(BUILD, "refused.tsv")):
    card, reason, ability = line.rstrip("\n").split("\t")
    why[card].append(reason)
    if reason:
        text[card].append(ability)
fits = {c for c, rs in why.items() if not any(rs)}

words = collections.defaultdict(set)
for line in open(os.path.join(BUILD, "uses.tsv")):
    card, place, word = line.rstrip("\n").split("\t")
    if word[0] not in "#{\"" and card in why:
        words[card].add(word)

known = set().union(*(words[c] for c in fits))
lacks = {c: words[c] - known for c in why if c not in fits}
uses = collections.Counter(w for s in lacks.values() for w in s)
alone = collections.Counter(next(iter(s)) for s in lacks.values() if len(s) == 1)

print(f"programs {len(why)}, fit {len(fits)} ({len(fits) / len(why):.1%}); unknown words {len(uses)}")
print("refused although every word is known (new place or combination):", sum(not s for s in lacks.values()))
rank = [w for w, _ in uses.most_common()]
for n in (25, 50, 100, 150, 200, 300):
    got = set(rank[:n])
    print(f"  with the {n} commonest: {(len(fits) + sum(s <= got for s in lacks.values())) / len(why):.1%}")

print("\nreasons where every word is known")
for r, n in collections.Counter(r for c, s in lacks.items() if not s for r in why[c] if r).most_common(show):
    print(f"  {n:4} {r}")

random.seed(8)
print("\nword: programs, only obstacle")
for w in rank[:show]:
    print(f"  {w}: {uses[w]}, {alone[w]}")
    name = w.split("/")[0]
    having = [t for c in lacks if w in lacks[c] for t in text[c] if name in t]
    for t in random.sample(having, min(each, len(having))):
        at = max(0, t.find(name) - 60)
        print("        " + t[at : at + 170])
