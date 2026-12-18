#!/usr/bin/env python3
"""Regenerate the file index of docs/code-map.md from the sources.

    scripts/code-map.py          rewrite the generated part
    scripts/code-map.py --check  fail if it's out of date (the commit gate runs this)

Everything above the `<!-- generated: scripts/code-map.py -->` marker is hand-written (the
"where is X" index) and kept as is. Below it, one entry per source file of every crate: its
path, its size, the first sentence of its `//!` doc, and the types and functions it defines
(free functions and methods, public or not), so a reader can find a file without opening any.
Then fragarach (arch: fragarach.entry) the same way: its Haskell modules (the `-- |` doc above
`module`, the types and the top-level signatures), its harness's Python (the docstring, the
classes and functions) and its grammar (the leading `--` comment).
"""
import glob
import os
import re
import sys

MAP = "docs/code-map.md"
MARK = "<!-- generated: scripts/code-map.py -->"

ITEM = re.compile(r"^(?:    )?(?:pub(?:\([a-z]+\))? )?(?:const )?(?:unsafe )?(fn|struct|enum|trait|type|mod) ([A-Za-z_0-9]+)")


HS_TYPE = re.compile(r"^(?:data|newtype|type|class) (?:family )?([A-Z][A-Za-z_0-9']*)")
HS_SIG = re.compile(r"^([a-z_][A-Za-z_0-9']*) ::")
PY_ITEM = re.compile(r"^(def|class) ([A-Za-z_0-9]+)")


def first_sentence(doc):
    text = " ".join(d for d in doc if d)
    first = re.split(r"(?<=\.)\s", text, maxsplit=1)[0] if text else ""
    if len(first) > 180:
        first = first[:177].rsplit(" ", 1)[0] + " …"
    return first


def leading(lines, prefixes):
    """The comment lines at the top of a file (after pragmas), each without its prefix."""
    doc = []
    for l in lines:
        if l.startswith("{-#") and not doc:
            continue
        p = next((p for p in prefixes if l.startswith(p)), None)
        if p is None:
            break
        doc.append(l[len(p):].strip())
    return doc


def python_doc(lines):
    """The first line of a module's docstring."""
    for l in lines:
        s = l.strip()
        if not s or s.startswith("#"):
            continue
        if s.startswith(('"""', "'''")):
            body = s[3:]
            return [body.split(s[:3])[0]]
        return []
    return []


def describe(path):
    lines = open(path).read().split("\n")
    types, fns = [], []
    if path.endswith(".rs"):
        doc = []
        for l in lines:
            if l.startswith("//!"):
                doc.append(l[3:].strip())
            elif doc or l.strip():
                break
        for l in lines:
            m = ITEM.match(l)
            if not m:
                continue
            kind, name = m.groups()
            if kind in ("struct", "enum", "trait", "type"):
                types.append(name)
            elif kind == "fn" and name not in fns:
                fns.append(name)
    elif path.endswith(".hs"):
        doc = leading(lines, ("-- |", "--"))
        for l in lines:
            m = HS_TYPE.match(l)
            if m and m.group(1) not in types:
                types.append(m.group(1))
            m = HS_SIG.match(l)
            if m and m.group(1) not in fns:
                fns.append(m.group(1))
    elif path.endswith(".py"):
        doc = python_doc(lines)
        for l in lines:
            m = PY_ITEM.match(l)
            if m:
                (types if m.group(1) == "class" else fns).append(m.group(2))
    else:  # a grammar
        doc = leading(lines, ("--",))
    return len(lines), first_sentence(doc), types, fns


def entries(files, strip):
    out = []
    for f in files:
        n, first, types, fns = describe(f)
        out.append(f"- **`{f[len(strip):]}`** ({n} lines){': ' + first if first else ''}")
        if types:
            out.append(f"  - types: {', '.join('`' + t + '`' for t in types)}")
        if fns:
            out.append(f"  - fns: {', '.join('`' + x + '`' for x in fns)}")
    return out


FRAGARACH = ["src/**/*.hs", "app/*.hs", "test/*.hs", "generated/*.hs", "harness/*.py", "tracker/*.py",
             "grammar/*.gf"]


def generate():
    out = [MARK, "", "## Files", ""]
    for crate in sorted(glob.glob("crates/*")):
        files = sorted(glob.glob(crate + "/src/**/*.rs", recursive=True))
        if not files:
            continue
        out += [f"### {os.path.basename(crate)}", ""]
        out += entries(files, crate + "/")
        out.append("")
    out += ["### fragarach", ""]
    out += entries([f for g in FRAGARACH for f in sorted(glob.glob("fragarach/" + g, recursive=True))], "fragarach/")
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
