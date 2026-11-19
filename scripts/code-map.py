#!/usr/bin/env python3
"""Regenerate the file index of docs/code-map.md from the sources.

    scripts/code-map.py          rewrite the generated part
    scripts/code-map.py --check  fail if it's out of date (the commit gate runs this)

Everything above the `<!-- generated: scripts/code-map.py -->` marker is hand-written (the
"where is X" index) and kept as is. Below it, one entry per source file of every crate: its
path, its size, the first sentence of its `//!` doc, and the types and functions it defines
(free functions and methods, public or not), so a reader can find a file without opening any.
"""
import glob
import os
import re
import sys

MAP = "docs/code-map.md"
MARK = "<!-- generated: scripts/code-map.py -->"

ITEM = re.compile(r"^(?:    )?(?:pub(?:\([a-z]+\))? )?(?:const )?(?:unsafe )?(fn|struct|enum|trait|type|mod) ([A-Za-z_0-9]+)")


def describe(path):
    lines = open(path).read().split("\n")
    doc = []
    for l in lines:
        if l.startswith("//!"):
            doc.append(l[3:].strip())
        elif doc or l.strip():
            if not l.startswith("//!"):
                break
    text = " ".join(doc)
    first = re.split(r"(?<=\.)\s", text, maxsplit=1)[0] if text else ""
    if len(first) > 180:
        first = first[:177].rsplit(" ", 1)[0] + " …"
    types, fns = [], []
    for l in lines:
        m = ITEM.match(l)
        if not m:
            continue
        kind, name = m.groups()
        if kind in ("struct", "enum", "trait", "type"):
            types.append(name)
        elif kind == "fn" and name not in fns:
            fns.append(name)
    return len(lines), first, types, fns


def generate():
    out = [MARK, "", "## Files", ""]
    for crate in sorted(glob.glob("crates/*")):
        files = sorted(glob.glob(crate + "/src/**/*.rs", recursive=True))
        if not files:
            continue
        out += [f"### {os.path.basename(crate)}", ""]
        for f in files:
            n, first, types, fns = describe(f)
            rel = f[len(crate) + 1:]
            out.append(f"- **`{rel}`** ({n} lines){': ' + first if first else ''}")
            if types:
                out.append(f"  - types: {', '.join('`' + t + '`' for t in types)}")
            if fns:
                out.append(f"  - fns: {', '.join('`' + x + '`' for x in fns)}")
        out.append("")
    return "\n".join(out).rstrip("\n") + "\n"


cur = open(MAP).read() if os.path.exists(MAP) else MARK + "\n"
if MARK not in cur:
    raise SystemExit(f"{MAP} has no `{MARK}` marker")
head = cur.split(MARK)[0]
new = head + generate()
if "--check" in sys.argv:
    if new != cur:
        raise SystemExit(f"{MAP} is out of date: run scripts/code-map.py")
    print(f"{MAP} is up to date")
else:
    open(MAP, "w").write(new)
    print(f"wrote {MAP}")
