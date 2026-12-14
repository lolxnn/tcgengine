"""The green gates of a step (docs/design/plan.md), against a snapshot taken before it. See bin/gates.

  gates.py save NAME     keep the IR of every work and dev card, results/ and the generator's cells in build/snap/NAME
  gates.py cards NAME    the rows of build/cards_work.tsv to compile in a quick run: the cards with a sentence parsed
                         again, or every card if the Haskell passes changed since the snapshot
  gates.py check NAME    compare the present with it; one line per gate, PASS or FAIL, and the evidence. After a quick
                         run (build/quick/) only what it made is compared

Blind: dev is compared by numbers only; no dev card is named or printed.
"""
import hashlib
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

from common import BUILD, RESULTS

SNAP = Path(BUILD, "snap")
QUICK = Path(BUILD, "quick")


def passes_hash():
    """The Haskell that turns a tree into an IR: if it changed, any card's IR may have."""
    h = hashlib.sha256()
    for f in sorted([*Path("passes/app").glob("*.hs"), *Path("passes/explore").glob("*.hs"), *Path("generated").glob("*.hs")]):
        h.update(f.name.encode() + f.read_bytes())
    return h.hexdigest()


def ir_files(dest: Path, ir: str):
    dest.mkdir(parents=True, exist_ok=True)
    for s in ("work", "dev"):
        with open(Path(BUILD, f"cards_{s}.tsv")) as i, open(dest / f"{s}.ir", "w") as o:
            subprocess.run([ir, "write"], stdin=i, stdout=o, stderr=subprocess.DEVNULL, check=True)


def save(name: str, ir: str):
    d = SNAP / name
    shutil.rmtree(d, ignore_errors=True)
    ir_files(d, ir)
    shutil.copytree(RESULTS, d / "results")
    if Path(BUILD, "gen_work.txt").exists():
        shutil.copy(Path(BUILD, "gen_work.txt"), d / "gen_work.txt")
    (d / "passes.sha").write_text(passes_hash())
    print(f"saved {d}")


def quick_cards(name: str):
    rows = Path(BUILD, "cards_work.tsv").read_text(encoding="utf-8").splitlines(keepends=True)
    same = (SNAP / name / "passes.sha").exists() and (SNAP / name / "passes.sha").read_text() == passes_hash()
    if same:
        now = set(Path(BUILD, "parsed_now_work.txt").read_text(encoding="utf-8").splitlines())
        ids = {r.split("\t")[0] for r in rows if r.rstrip("\n").split("\t")[8] in now}
        rows = [r for r in rows if r.split("\t")[0] in ids]
    sys.stdout.writelines(rows)


def cards(f: Path):
    out = {}
    for blk in re.split(r"\n(?=\(card )", f.read_text()):
        m = re.match(r'\(card "((?:[^"\\]|\\.)*)"', blk)
        if m:  # the name as Oracle prints it: the IR file writes other letters as Haskell escapes ("Ara\\241a")
            out[re.sub(r"\\(\d+)(\\&)?", lambda e: chr(int(e.group(1))), m.group(1))] = blk
    return out


def numbers(f: Path):
    """name -> number, from a two-column TSV of results, or a flat JSON."""
    if not f.exists():
        return {}
    if f.suffix == ".json":
        try:
            return {k: v for k, v in json.loads(f.read_text()).items() if isinstance(v, (int, float))}
        except ValueError:
            return {}
    out = {}
    for line in f.read_text().splitlines():
        parts = line.split("\t")
        if len(parts) == 2 and re.fullmatch(r"-?[\d.]+", parts[1]):
            out[parts[0]] = float(parts[1])
        elif len(parts) == 2 and re.fullmatch(r"(\d+) of (\d+)", parts[1]):
            a, b = map(int, parts[1].split(" of "))
            out[parts[0]] = a
            out[parts[0] + " (of)"] = b
    return out


# Counts that must not fall (higher is better) and that must not rise (lower is better).
UP = ["cards with every sentence parsed", "cards compiled", "cards written", "the same IR", "abilities without a hole",
      "parsed anew: same IR", "filled in the corpus: cells whose every program is said", "new: cells whose every program is said",
      "abilities with a full IR"]
DOWN = ["parsed anew: another IR", "parsed anew: no full IR", "with several", "that do not parse", "another IR",
        "the types do not fit"]


def check(name: str, ir: str):
    d = SNAP / name
    quick = QUICK.exists()
    if quick:
        print("(a quick run: work only, the cards with a sentence parsed again, the generator on 1 cell in 25)")
    else:
        ir_files(SNAP / "_now", ir)
    fails = 0

    def gate(ok, what, evidence=""):
        nonlocal fails
        fails += not ok
        print(("PASS" if ok else "FAIL") + "\t" + what + ("\t" + evidence if evidence else ""))

    for s in ("work",) if quick else ("work", "dev"):
        a, b = cards(d / f"{s}.ir"), cards(QUICK / "work.ir" if quick else SNAP / "_now" / f"{s}.ir")
        if quick:  # only the cards the quick run compiled
            names = {row.split("\t")[1] for row in (QUICK / "cards_work.tsv").read_text(encoding="utf-8").splitlines()}
            a = {k: v for k, v in a.items() if k in names}
        changed = sorted(k for k in a if k in b and a[k] != b[k])
        lost = sorted(k for k in a if k not in b)
        gained = sorted(k for k in b if k not in a)
        ev = f"{len(a)} -> {len(b)}; changed {len(changed)}, lost {len(lost)}, gained {len(gained)}"
        if s == "work":  # names of work cards may be read; dev cards are only counted
            for label, xs in (("changed", changed), ("lost", lost), ("gained", gained)):
                if xs:
                    ev += f"\n\t\t{label}: " + "; ".join(xs[:12]) + (" …" if len(xs) > 12 else "")
        gate(not changed and not lost, f"{s}: no card changes or loses its IR", ev)

    for f in sorted((d / "results").glob("*")):
        if quick and f.name != "measure_work.json":  # the quick run writes no other result
            continue
        old, new = numbers(f), numbers(Path(RESULTS) / f.name)
        gone = [k for k in old if k not in new]
        if gone:  # a step that did not finish leaves its file empty or short (bin/gates stops there): never a pass
            gate(False, f"{f.name}: every number is measured again", f"{len(gone)} of {len(old)} missing, such as {gone[0]}")
        for k in old:
            if k not in new or old[k] == new[k]:
                continue
            worse = (k in UP and new[k] < old[k]) or (k in DOWN and new[k] > old[k])
            mark = "FAIL" if worse else "    "
            fails += worse
            print(f"{mark}\t{f.name}: {k}\t{old[k]:g} -> {new[k]:g}")

    # The generator by sort, on the cells both runs sampled. Cells are sampled by a hash, so a cell means the same before
    # and after, and the quick run's cells (1 in 25) are among the full run's (1 in 5).
    def cells(f: Path):
        out = {}
        if f.exists():
            for line in f.read_text().splitlines():
                c = line.split("\t")
                if len(c) >= 6 and c[3] in ("new", "filled") and c[4] != "0":
                    out[tuple(c[:3])] = (c[0] if c[3] == "new" else "(control)", c[4] == c[5])
        return out

    def by_sort(cs, keep):
        out = {}
        for k, (sort, ok) in cs.items():
            if k in keep:
                n, m = out.get(sort, (0, 0))
                out[sort] = (n + 1, m + ok)
        return out

    co, cn = cells(d / "gen_work.txt"), cells(QUICK / "gen_work.txt" if quick else Path(BUILD, "gen_work.txt"))
    both = set(co) & set(cn)
    old, new = by_sort(co, both), by_sort(cn, both)
    if quick:
        print(f"    \tgenerator: {len(both)} cells sampled by both runs")
        for line in (QUICK / "gen.tsv").read_text().splitlines():
            if line.startswith(("parsed anew", "with several", "that do not parse")):
                print("    \tgenerator, read back: " + line.replace("\t", ": "))
    for s in sorted(set(old) | set(new), key=lambda s: -(old.get(s) or new.get(s) or (0, 0))[0]):
        o, n = old.get(s, (0, 0)), new.get(s, (0, 0))
        if o != n or quick:
            worse = n[1] / max(n[0], 1) < o[1] / max(o[0], 1)
            fails += worse
            print(f"{'FAIL' if worse else '    '}\tgenerator, {s}\t{o[1]} of {o[0]} -> {n[1]} of {n[0]}")
    print(f"== {fails} gate(s) failed" if fails else "== every gate holds")
    return fails


if __name__ == "__main__":
    cmd, name = sys.argv[1], sys.argv[2]
    if cmd == "cards":
        quick_cards(name)
    elif cmd == "check":
        sys.exit(min(1, check(name, sys.argv[3])))
    else:
        save(name, sys.argv[3])
