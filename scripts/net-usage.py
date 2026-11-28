#!/usr/bin/env python3
"""The connection log of online play, per day (docs/architectures/multiplayer.md §10).

    python3 -I scripts/net-usage.py DIR [--days N] [--top N]

DIR holds the server's net_<day>.jsonl (what /api/ice handed out, the pages' pings) and coturn's
turn_<day>.log (compose.yaml: ./netlog). For each day:

- browsers: those that pinged from a room, and how they reached their peers: every connection direct,
  at least one through TURN, or none at all (they only failed: a missing or failing TURN);
- connections: the distinct (browser, peer) pairs seen connected, direct or through TURN;
- TURN: sessions, bytes relayed, and who: by browser id (from the TURN username) and address;
- warnings: TURN sessions of a browser that never pinged (credentials used outside the page), or
  with no browser id; addresses that asked /api/ice for credentials many times.
"""
import argparse
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

DAY = re.compile(r"^(net|turn)_(\d{4}-\d{2}-\d{2})\.(jsonl|log)$")
# coturn ends a session's lines with its id; -v logs the client's address only when the session closes.
SESSION = re.compile(r"\(session (\d+)\)\s*$")
NEW = re.compile(r"allocation new, realm=<[^>]*>, username=<([^>]*)>")
CLOSED = re.compile(r"closed \(2nd stage\), user <([^>]*)>.* remote ([^ ,]+), reason: (.*?) \(session")
# coturn writes a session's totals twice: "usage" (the client's side) and "peer usage"; the first counts.
USAGE = re.compile(r"(?<!peer )usage: realm=<[^>]*>, username=<([^>]*)>, rp=(\d+), rb=(\d+), sp=(\d+), sb=(\d+)")


def client_of(username: str) -> str:
    """The browser id in a TURN username (`<expiry>:<id>`, api/ice/+server.ts)."""
    return username.split(":", 1)[1] if ":" in username else username


def host_of(addr: str) -> str:
    """An address without its port: `1.2.3.4:5678`, `[::1]:5678`."""
    if addr.startswith("["):
        return addr[1 : addr.find("]")]
    return addr.rsplit(":", 1)[0] if addr.count(":") == 1 else addr


def size(n: int) -> str:
    for unit in ("B", "KB", "MB", "GB"):
        if n < 1024 or unit == "GB":
            return f"{n:.0f} {unit}" if unit == "B" else f"{n:.1f} {unit}"
        n /= 1024
    return str(n)


def read_net(path: Path) -> list[dict]:
    out = []
    for line in path.read_text(errors="replace").splitlines():
        try:
            out.append(json.loads(line))
        except json.JSONDecodeError:
            pass
    return out


def read_turn(path: Path) -> dict[str, dict]:
    """coturn's sessions: browser, address, bytes, why it closed."""
    sessions: dict[str, dict] = defaultdict(lambda: {"user": "", "addr": "", "bytes": 0, "reason": ""})
    for line in path.read_text(errors="replace").splitlines():
        m = SESSION.search(line)
        if not m:
            continue
        s, rest = sessions[m.group(1)], line
        if n := NEW.search(rest):
            s["user"] = n.group(1)
        elif c := CLOSED.search(rest):
            s["user"] = s["user"] or c.group(1)
            s["addr"], s["reason"] = host_of(c.group(2)), c.group(3)
        elif u := USAGE.search(rest):
            s["user"] = s["user"] or u.group(1)
            s["bytes"] += int(u.group(3)) + int(u.group(5))
    return {k: v for k, v in sessions.items() if v["user"]}


def report(day: str, net: list[dict], turn: dict[str, dict], top: int) -> None:
    print(f"== {day}")
    pings = [r for r in net if r.get("kind") == "ping"]
    ice = [r for r in net if r.get("kind") == "ice"]
    routes: dict[str, set] = defaultdict(set)  # browser -> routes of its connected peers
    failed: Counter = Counter()  # browser -> failed connections reported
    pairs: dict[str, set] = {"direct": set(), "turn": set()}
    for r in pings:
        c = r.get("client") or "?"
        routes.setdefault(c, set())
        for p in r.get("peers", []):
            if p.get("state") == "connected" and p.get("route") in pairs:
                routes[c].add(p["route"])
                pairs[p["route"]].add(tuple(sorted((r.get("user", ""), p.get("user", "")))))
        failed[c] += sum(1 for f in r.get("failures", []) if f.get("code") == "peer-connect-failed")
    direct = [c for c, rs in routes.items() if rs == {"direct"}]
    via_turn = [c for c, rs in routes.items() if "turn" in rs]
    nothing = [c for c, rs in routes.items() if not rs and failed[c]]
    alone = [c for c, rs in routes.items() if not rs and not failed[c]]
    n = len(routes)
    pct = lambda k: f"{100 * k / n:.0f}%" if n else "-"
    print(f"browsers in a room: {n}  (rooms: {len({r.get('room') for r in pings if r.get('room')})})")
    print(f"  all direct:        {len(direct):4}  {pct(len(direct))}")
    print(f"  through TURN:      {len(via_turn):4}  {pct(len(via_turn))}")
    print(f"  never connected:   {len(nothing):4}  {pct(len(nothing))}  (connections failed)")
    print(f"  alone:             {len(alone):4}  {pct(len(alone))}  (no peer, nothing failed)")
    print(f"connections: {len(pairs['direct'])} direct, {len(pairs['turn'])} through TURN")
    print(f"credentials handed out (/api/ice): {len(ice)}, to {len({r.get('ip') for r in ice})} addresses")

    if turn:
        by_client: dict[str, dict] = defaultdict(lambda: {"sessions": 0, "bytes": 0, "addrs": set()})
        for s in turn.values():
            b = by_client[client_of(s["user"])]
            b["sessions"] += 1
            b["bytes"] += s["bytes"]
            if s["addr"]:
                b["addrs"].add(s["addr"])
        # Where each browser opened the page from (/api/ice, pings), beside where its TURN sessions came from.
        page: dict[str, set] = defaultdict(set)
        for r in net:
            if r.get("client") and r.get("ip"):
                page[r["client"]].add(r["ip"])
        total = sum(b["bytes"] for b in by_client.values())
        print(f"TURN: {len(turn)} sessions, {size(total)} relayed, {len(by_client)} browsers")
        print(f"  {'browser':32}  {'sessions':>8}  {'relayed':>9}  page from / TURN from (closed sessions)")
        for c, b in sorted(by_client.items(), key=lambda x: -x[1]["bytes"])[:top]:
            addrs = f"{', '.join(sorted(page[c])) or '-'} / {', '.join(sorted(b['addrs'])) or '-'}"
            print(f"  {c:32}  {b['sessions']:8}  {size(b['bytes']):>9}  {addrs}")
            if b["addrs"] and page[c] and not b["addrs"] & page[c]:
                print(f"  ! {c}: TURN used from an address the page never came from")
        pinged = set(routes)
        strangers = [c for c in by_client if c == "anon" or c not in pinged]
        for c in strangers:
            b = by_client[c]
            why = "no browser id" if c == "anon" else "never pinged from a room"
            print(f"  ! {c}: {b['sessions']} TURN sessions, {size(b['bytes'])}, {why} ({', '.join(sorted(b['addrs'])) or '?'})")
    asks = Counter(r.get("ip") for r in ice)
    for ip, k in asks.most_common():
        if k < 20:
            break
        print(f"  ! {ip} asked for TURN credentials {k} times")
    print()


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("dir", type=Path)
    ap.add_argument("--days", type=int, default=7, help="the last N days with a log (7)")
    ap.add_argument("--top", type=int, default=10, help="TURN's biggest browsers shown (10)")
    a = ap.parse_args()
    if not a.dir.is_dir():
        print(f"{a.dir}: not a directory", file=sys.stderr)
        return 2
    days: dict[str, dict[str, Path]] = defaultdict(dict)
    for f in a.dir.iterdir():
        if m := DAY.match(f.name):
            days[m.group(2)][m.group(1)] = f
    if not days:
        print(f"{a.dir}: no net_<day>.jsonl or turn_<day>.log")
        return 1
    for day in sorted(days)[-a.days:]:
        fs = days[day]
        report(day, read_net(fs["net"]) if "net" in fs else [], read_turn(fs["turn"]) if "turn" in fs else {}, a.top)
    return 0


if __name__ == "__main__":
    sys.exit(main())
