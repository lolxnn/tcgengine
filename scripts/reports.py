#!/usr/bin/env python3
"""Bug reports from the simulator (the Report button; web/vite.config.ts saves them in reports/).

    scripts/reports.py list                      open reports: when, what, the decision, commit
    scripts/reports.py show REPORT               one report in full (the log tail, the options)
    scripts/reports.py replay REPORT             write its replay to target/report.replay and
                                                 print the command that replays it to that moment
    scripts/reports.py done REPORT STATUS NOTE   file it in reports/done/ with a resolution:
                                                 STATUS is fixed | not-a-bug | cant-reproduce |
                                                 duplicate; NOTE says why (the commit, the rule)

REPORT is a file name in reports/ (or a unique prefix of one).
"""
import glob
import json
import os
import shutil
import sys
from datetime import datetime, timezone

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DIR = os.path.join(ROOT, "reports")
DONE = os.path.join(DIR, "done")
STATUSES = ("fixed", "not-a-bug", "cant-reproduce", "duplicate")


def find(prefix):
    hits = [f for f in sorted(glob.glob(os.path.join(DIR, "*.json"))) if os.path.basename(f).startswith(os.path.basename(prefix))]
    if len(hits) != 1:
        raise SystemExit(f"{len(hits)} open reports match {prefix!r}")
    return hits[0]


def load(path):
    with open(path) as f:
        return json.load(f)


def summary(r):
    at = r.get("at") or {}
    d = at.get("decision") or {}
    first = (r.get("text") or "").strip().splitlines()[0][:90] if r.get("text") else ""
    where = f"turn {at.get('turn')} {at.get('step')}" if at else "no game"
    return f"{first}\n      {where}; deciding: {d.get('kind', '-')}; commit {r.get('commit', '?')}"


cmd = sys.argv[1] if len(sys.argv) > 1 else "list"
if cmd == "list":
    files = sorted(glob.glob(os.path.join(DIR, "*.json")))
    if not files:
        print("no open reports")
    for f in files:
        print(f"{os.path.basename(f)}\n      {summary(load(f))}")
elif cmd == "show":
    r = load(find(sys.argv[2]))
    r = {k: v for k, v in r.items() if k != "replay"}
    print(json.dumps(r, indent=2))
elif cmd == "replay":
    r = load(find(sys.argv[2]))
    if not r.get("replay"):
        raise SystemExit("this report has no game")
    out = os.path.join(ROOT, "target", "report.replay")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, "w") as f:
        f.write(r["replay"])
    print(f"wrote {os.path.relpath(out, ROOT)} ({r['at']['answers']} answers)")
    print("replay it:  TCG_REPLAY=target/report.replay TCG_INSPECT='' \\")
    print("    cargo test --release -p tcg-play --test inspect -- --ignored --nocapture")
elif cmd == "done":
    if len(sys.argv) < 5 or sys.argv[3] not in STATUSES:
        raise SystemExit(f"done REPORT STATUS NOTE  (STATUS: {' | '.join(STATUSES)})")
    path = find(sys.argv[2])
    r = load(path)
    r["resolution"] = {"status": sys.argv[3], "note": " ".join(sys.argv[4:]), "at": datetime.now(timezone.utc).isoformat()}
    os.makedirs(DONE, exist_ok=True)
    with open(path, "w") as f:
        json.dump(r, f, indent=2)
        f.write("\n")
    shutil.move(path, os.path.join(DONE, os.path.basename(path)))
    print(f"filed {os.path.basename(path)} as {sys.argv[3]}")
else:
    raise SystemExit(__doc__)
