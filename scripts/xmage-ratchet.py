#!/usr/bin/env python3
"""The XMage ratchet: a commit gate step (standard library only).

    scripts/xmage-ratchet.py      after `tcg xmage` wrote target/xmage/report.tsv

Fails when a test in scripts/xmage-pass.txt no longer passes, or when any test fails or errors
(a test XMage gets wrong goes in scripts/xmage-disputed.txt, with the rule, and is reported as
disputed, not failed; a failure of ours not yet fixed goes in scripts/xmage-known.txt, with the
reason, and is listed on every run until fixed). Then adds the tests that pass now to scripts/xmage-pass.txt, so the list
only grows. XMage is a strong outside check, not the specification: a failure is judged against
the Comprehensive Rules, and fixed or disputed.
"""
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPORT = os.path.join(ROOT, 'target/xmage/report.tsv')
PASSES = os.path.join(ROOT, 'scripts/xmage-pass.txt')
KNOWN = os.path.join(ROOT, 'scripts/xmage-known.txt')


def main():
    status = {}
    for line in open(REPORT):
        if line.startswith('#') or '\t' not in line:
            continue
        test, st = line.rstrip('\n').split('\t')[:2]
        status[test] = st
    before = set()
    if os.path.exists(PASSES):
        before = {l.strip() for l in open(PASSES) if l.strip() and not l.startswith('#')}
    known = {}
    if os.path.exists(KNOWN):
        for l in open(KNOWN):
            if l.strip() and not l.startswith('#') and '\t' in l:
                t, why = l.rstrip('\n').split('\t', 1)
                known[t] = why
    lost = sorted(t for t in before if status.get(t) != 'pass')
    bad = sorted(t for t, s in status.items() if s in ('fail', 'error') and t not in known)
    for t in sorted(t for t in known if status.get(t) in ('fail', 'error')):
        print(f'  known: {t}: {known[t]}')
    for t in sorted(t for t in known if status.get(t) == 'pass'):
        print(f'  known failure now passes (delete its line in scripts/xmage-known.txt): {t}')
    for t in lost:
        print(f'  no longer passes: {t} ({status.get(t, "not in the report")})')
    for t in bad:
        if t not in lost:
            print(f'  {status[t]}: {t}')
    if lost or bad:
        print('  (fix it, or dispute it in scripts/xmage-disputed.txt with the rule; see `tcg xmage --only T --show`)')
        sys.exit(1)
    now = sorted(set(before) | {t for t, s in status.items() if s == 'pass'})
    with open(PASSES, 'w') as f:
        f.write('# XMage tests that pass (scripts/xmage-ratchet.py keeps this; it only grows)\n')
        f.writelines(t + '\n' for t in now)
    print(f'  xmage: {len(now)} passing ({len(now) - len(before)} new)')


if __name__ == '__main__':
    main()
