#!/usr/bin/env python3
"""After a module split: point CR notes citing OLD.rs at the new files that cite the rule.

    scripts/repoint-cr-notes.py crates/tcg-kernel/src/interp.rs crates/tcg-kernel/src/interp

For each note whose `code` lists OLD.rs, the replacement is every file in DIR whose text cites
the note's rule (exact number), OLD.rs included when it is in DIR; if none does, DIR itself.
"""
import collections, glob, json, re, sys

old, new_dir = sys.argv[1], sys.argv[2]
p = "docs/cr/annotations.json"
d = json.load(open(p))
anns = d if isinstance(d, list) else next(v for v in d.values() if isinstance(v, list))
files = {f: open(f).read() for f in sorted(glob.glob(new_dir + "/*.rs"))}
stat = collections.Counter()
for a in anns:
    code = a.get("code") or []
    if old not in code:
        continue
    pat = re.compile(r"(?<![0-9.])" + re.escape(a["rule"]) + r"(?![0-9a-z])")
    hits = [f for f, t in files.items() if pat.search(t)]
    stat["precise" if hits else "directory"] += 1
    i = code.index(old)
    # OLD itself stays when it is in DIR and still cites the rule (a split that keeps the file).
    a["code"] = code[:i] + [x for x in (hits or [new_dir]) if x == old or x not in code] + code[i + 1:]
json.dump(d, open(p, "w"), indent=2, ensure_ascii=False)
open(p, "a").write("\n")
print(dict(stat))
