#!/usr/bin/env python3
"""Split a Rust module file into a directory of submodules by moving items verbatim.

    scripts/split-module.py PLAN.json

PLAN.json:
    {"file": "crates/tcg-kernel/src/interp/mod.rs",      # already `git mv`ed to DIR/mod.rs
     "parts": {"eval": {"doc": "…", "items": ["eval", "eval_in", …]}, …}}

An item is a method (a `fn` inside any `impl … {` block) or a free `fn`, with its doc comments
and attributes. Each part becomes DIR/<part>.rs: its doc, `use super::*;`, the moved methods in
`impl` blocks with their original headers, then the moved free functions. Private items become
`pub(super)` so sibling parts can call them; nothing outside the module sees more than before.
Moved free functions are imported back into the parent (`use {a::*, b::*};`), so the parts
call each other's functions by name as before. Section dividers (`// ----` and the comment
line after it) inside impl blocks are dropped.

Refuses to write anything when an item is missing, unknown, or listed twice. Afterwards it
checks that every non-blank line of the original is still somewhere (dividers aside) and prints
what was added (headers, `use super::*;`, `impl` lines, `mod` lines): a pure move.
"""
import collections
import json
import os
import re
import sys

plan = json.load(open(sys.argv[1]))
path = plan["file"]
src = open(path).read().split("\n")
orig = list(src)

ITEM = re.compile(r"^(\s*)(?:pub(?:\([a-z]+\))? )?(?:const )?(?:unsafe )?fn ([A-Za-z_0-9]+)")


def doc_start(lines, i, indent):
    """First line of the doc comments / attributes directly above line i."""
    j = i
    while j > 0 and (lines[j - 1].startswith(indent + "///") or lines[j - 1].startswith(indent + "#[")
                     or (lines[j - 1].startswith(indent + "//") and not lines[j - 1].startswith(indent + "// ---"))):
        j -= 1
    return j


def block_end(lines, i, indent):
    """The closing line of the item starting at line i (indented by `indent`)."""
    if lines[i].rstrip().endswith(";"):
        return i
    for k in range(i, len(lines)):
        if lines[k] == indent + "}" or (k == i and lines[k].rstrip().endswith("}")):
            return k
    raise SystemExit(f"no end for item at line {i + 1}")


# Dividers inside impl blocks: drop them (the part's doc replaces them).
lines, dropped = [], []
k = 0
while k < len(src):
    if src[k].startswith("    // ----"):
        dropped.append(src[k])
        if k + 1 < len(src) and src[k + 1].startswith("    //"):
            dropped.append(src[k + 1])
            k += 1
        k += 1
        continue
    lines.append(src[k])
    k += 1

# Find items: (start, end, name, impl_header or None).
items = []
impl_header = None
i = 0
while i < len(lines):
    l = lines[i]
    if re.match(r"^impl\b.*\{$", l):
        impl_header = l
        i += 1
        continue
    if l == "}" and impl_header is not None:
        impl_header = None
        i += 1
        continue
    m = ITEM.match(l)
    if m and (m.group(1) == "" or (m.group(1) == "    " and impl_header is not None)):
        indent = m.group(1)
        s = doc_start(lines, i, indent)
        e = block_end(lines, i, indent)
        items.append((s, e, m.group(2), impl_header if indent else None))
        i = e + 1
        continue
    i += 1

owner = {}
for part, spec in plan["parts"].items():
    for n in spec["items"]:
        if n in owner:
            raise SystemExit(f"{n} listed twice")
        owner[n] = part
found = collections.Counter(n for _, _, n, _ in items)
unknown = [n for n in owner if n not in found]
dup = [n for n, c in found.items() if c > 1 and n in owner]
if unknown or dup:
    raise SystemExit(f"unknown items {unknown}; ambiguous (defined twice) {dup}")

moved = set()
parts = {p: {"impls": collections.OrderedDict(), "free": []} for p in plan["parts"]}
for s, e, n, hdr in items:
    if n not in owner:
        continue
    body = lines[s:e + 1]
    if hdr:
        body = [re.sub(r"^    fn ", "    pub(super) fn ", x) for x in body]
        parts[owner[n]]["impls"].setdefault(hdr, []).append("\n".join(body))
    else:
        body = [re.sub(r"^fn ", "pub(super) fn ", x) for x in body]
        parts[owner[n]]["free"].append("\n".join(body))
    moved.update(range(s, e + 1))

d = os.path.dirname(path)
for p, spec in plan["parts"].items():
    out = ["//! " + spec["doc"].replace("\n", "\n//! "), "", "use super::*;", ""]
    for hdr, ms in parts[p]["impls"].items():
        out += [hdr, "\n\n".join(ms), "}", ""]
    for f in parts[p]["free"]:
        out += [f, ""]
    open(os.path.join(d, p + ".rs"), "w").write("\n".join(out).rstrip("\n") + "\n")

# What stays: everything not moved; impl blocks left empty are removed; blank runs collapsed.
rest = [l for k, l in enumerate(lines) if k not in moved]
clean, k = [], 0
while k < len(rest):
    if re.match(r"^impl\b.*\{$", rest[k]):
        j = k + 1
        while j < len(rest) and rest[j].strip() == "":
            j += 1
        if j < len(rest) and rest[j] == "}":
            k = j + 1
            continue
    clean.append(rest[k])
    k += 1
text = re.sub(r"\n{3,}", "\n\n", "\n".join(clean))
# `mod` declarations after the leading `use` lines.
tl = text.split("\n")
last_use = max((k for k, l in enumerate(tl) if l.startswith("use ") or l.startswith("pub use ")), default=0)
while last_use + 1 < len(tl) and tl[last_use].rstrip().endswith(",") or (last_use + 1 < len(tl) and not tl[last_use].rstrip().endswith(";")):
    last_use += 1
decl = [f"mod {p};" for p in plan["parts"]]
# Moved free functions: the parent imports them, so every part sees them via `use super::*;`.
def free_names(p):
    return [ITEM.match(f.split("\n")[[i for i, x in enumerate(f.split("\n")) if ITEM.match(x)][0]]).group(2) for f in parts[p]["free"]]


def used_elsewhere(p):
    others = "\n".join(tl) + "".join(open(os.path.join(d, q + ".rs")).read() for q in plan["parts"] if q != p)
    return any(re.search(r"\b" + re.escape(n) + r"\s*\(", others) for n in free_names(p))


# Only parts whose functions another file calls (an unused import is a warning).
with_free = [p for p in plan["parts"] if parts[p]["free"] and used_elsewhere(p)]
if with_free:
    decl += ["", "use " + ("{" + ", ".join(f"{p}::*" for p in with_free) + "}" if len(with_free) > 1 else f"{with_free[0]}::*") + ";"]
tl[last_use + 1:last_use + 1] = [""] + decl
open(path, "w").write("\n".join(tl).rstrip("\n") + "\n")

# Check: a pure move.
new = []
for f in [path] + [os.path.join(d, p + ".rs") for p in plan["parts"]]:
    new += open(f).read().split("\n")
norm = lambda l: re.sub(r"^(\s*)pub\(super\) fn ", r"\1fn ", l)
co = collections.Counter(l for l in orig if l.strip())
cn = collections.Counter(norm(l) for l in new if l.strip())
lost = co - cn - collections.Counter(x for x in dropped if x.strip())
if lost:
    print("LOST LINES (not a pure move):")
    for l, c in lost.items():
        print(f"  {c}x {l[:120]}")
    sys.exit(1)
added = cn - co
print(f"{len(items)} items, {sum(len(v['items']) for v in plan['parts'].values())} moved; dropped {len(dropped)} divider lines")
print("added:", sorted({l.strip()[:60] for l in added}))
for f in [path] + [os.path.join(d, p + ".rs") for p in plan["parts"]]:
    print(f"  {len(open(f).read().splitlines()):5d} {f}")
