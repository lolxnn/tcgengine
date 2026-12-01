#!/usr/bin/env python3
"""One-shot backfill of the verification record (cards/verify/, master plan step 4), run 2026-12-02.
Kept as the record of how the backfilled rows were made; not meant to be run again.

    scripts/verify-backfill.py VERDICTS.tsv...

Writes, besides the gate rows (`tcg verify gate --write`), the scenario rows (`tcg verify scenarios`)
and the XMage rows (`tcg verify xmage`), which the tool itself writes:
- blind rows, compared now: every pair of the committed blind files (cards/census/blind-2026-11,
  blind-2026-12) against its card, in normal form (`scripts/census-blind.py --compare --list`):
  equal, differs (not judged), blind-refused (the blind file doesn't compile now); written by
  `tcg verify record --from` (today's hash). Tokens: the census slices' blind runs, `~` the slice's
  total over its blind files, where the review gives it.
- blind verdicts and audit rows, judged before the record existed: VERDICTS.tsv files (card, folder,
  check, result, class, date, ref, note), read off the census reviews c1-c6, r1-r3, m1, g2, g3, t1, the
  2026-11-24 reports, the archived roadmap's batch notes and the step 1d and step 2 reports; plus the
  K8 probe's reviewed doubts (cards/probe/doubts.tsv). Past hashes aren't recoverable (`?`); the commit
  and kernel commit are the last ones on the judgement's date. A verdict on a blind pair has the
  pair's blind file as its ref, so it is the latest row for the pair (its file sorts after the
  comparison's).
"""
import collections, csv, hashlib, os, subprocess, sys, tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TCG = os.path.join(ROOT, 'target/release/tcg')
COLUMNS = ['card', 'date', 'commit', 'kernel', 'lang', 'hash', 'check', 'result', 'class', 'tokens', 'batch',
           'ref', 'note']
TODAY = '2026-12-02'
BLIND = ['cards/census/blind-2026-11', 'cards/census/blind-2026-12']

# Tokens of the census slices' blind second runs (the reviews' figures).
SLICE_TOKENS = {'c1': 260_000, 'c2': 245_000, 'c3': 276_000, 'c4': 272_000, 'c5': 260_000, 'c6': 231_000,
                't1': 78_000, 'm1': 84_000, 'g3': 79_000}

# The K8 probe's doubts that were reviewed or resolved (cards/probe/doubts.tsv), judged here from their
# resolution: (result, class, note). `reviewed … correct` rows are right without a line here.
DOUBTS = {
    'Implement of Combustion': ('right', '-', 'written as "player or planeswalker"; six other cards were fixed'),
    'Breaker of Creation': ('wrong', 'compiler', 'a trigger in a zone the kernel did not listen to compiled (113.6)'),
    'Desolation Twin': ('wrong', 'compiler', 'a trigger in a zone the kernel did not listen to compiled (113.6)'),
    'Fog on the Barrow-Downs': ('wrong', 'kernel', 'set-subtypes replaced every non-land subtype (205.1a)'),
    'Barrin, Tolarian Archmage': ('right', '-', 'the owner is the same before and after the move'),
    'Night Market Aeronaut': ('wrong', 'kernel', 'turn history did not read last known information (608.2h)'),
    'Mechanized Production': ('wrong', 'kernel', 'same-name-as did not compare current names (201.2)'),
    'Dionus, Elvish Archdruid': ('wrong', 'other', '"during your turn" written as an intervening if (603.4)'),
    'Lightning Blow': ('wrong', 'other', 'a delayed trigger at the next upkeep, not the next turn\'s (603.7)'),
}


def git(*args):
    return subprocess.run(['git', *args], cwd=ROOT, capture_output=True, text=True, timeout=60).stdout.strip()


def at_date(date, path=None):
    """The last commit (and the last kernel commit) on or before the end of a date: 8 digits."""
    args = ['log', '-1', '--format=%h', '--abbrev=8', f'--before={date} 23:59:59', 'HEAD']
    return git(*args, *(['--', path] if path else []))


def slug(name):
    out = ''
    for c in name.lower():
        if c.isascii() and c.isalnum():
            out += c
        elif not out.endswith('-'):
            out += '-'
    return out.strip('-')


ORACLE = sorted(f[:-5] for f in os.listdir(os.path.join(ROOT, 'cards/oracle')) if f.endswith('.card'))
RAW = sorted(f[:-4] for f in os.listdir(os.path.join(ROOT, 'cards/raw')) if f.endswith('.txt'))


def stem_of(name):
    """The stem of a card name (a face's name too): its card file's, or, for a card no longer in
    cards/oracle (blocked or removed since it was judged), its raw file's. None if neither."""
    return stem_among(name, ORACLE) or stem_among(name, RAW)


def stem_among(name, STEMS):
    for s in [slug(name), slug(name.split(' // ')[0])]:
        found = [t for t in STEMS if t.startswith(s + '--')]
        if len(found) == 1:
            return found[0]
    front = slug(name.split(' // ')[0])
    found = [t for t in STEMS if t.startswith(front + '-')]
    for t in found:  # a double-faced card's stem names both faces: check its raw file's names
        raw = os.path.join(ROOT, 'cards/raw', t + '.txt')
        if os.path.exists(raw) and any(l.strip() == f'name: {name}' or l.strip() == f'name: {name.split(" // ")[0]}'
                                       for l in open(raw, encoding='utf-8')):
            return t
    # A double-faced card named by its front face: its stem names both faces.
    if len(found) == 1 and '--' in found[0] and found[0].split('--')[0] != front:
        return found[0]
    return None


def batch_of(folder):
    if folder in ('-', ''):
        return '-'
    for p in ('census-dup-', 'census-blind-', 'probe-dup-'):
        if folder.startswith(p):
            return folder[len(p):]
    if folder.startswith('b956a2b5-blind-out-'):
        return 'blind-2026-11-24'
    if folder.startswith('9bf9f805-b'):
        return 'edhrec-' + folder[len('9bf9f805-b'):]
    return folder


def folders():
    return [os.path.join(ROOT, b, d) for b in BLIND for d in sorted(os.listdir(os.path.join(ROOT, b)))
            if os.path.isdir(os.path.join(ROOT, b, d))]


def representative():
    """Each blind file -> the file census-blind.py compares for its text (the same text in several
    folders is one pair, the first found)."""
    pairs, rep = {}, {}
    for d in folders():
        for name in sorted(os.listdir(d)):
            if name.endswith('.card'):
                p = os.path.join(d, name)
                key = (name, hashlib.sha1(open(p, encoding='utf-8').read().encode()).hexdigest())
                pairs.setdefault(key, p)
                rep[os.path.relpath(p, ROOT)] = os.path.relpath(pairs[key], ROOT)
    return rep


def compared():
    """Blind rows of every committed pair, compared now, through `tcg verify record`."""
    out = subprocess.run([sys.executable, '-I', os.path.join(ROOT, 'scripts/census-blind.py'), '--compare', '--list',
                          *folders()], cwd=ROOT, capture_output=True, text=True, timeout=600).stdout
    files_in = collections.Counter()
    for d in folders():
        files_in[os.path.basename(d)] = sum(1 for n in os.listdir(d) if n.endswith('.card'))
    slice_files = collections.Counter()
    for f, n in files_in.items():
        if f.startswith('census-dup-'):
            slice_files[f[len('census-dup-'):][:2]] += n
    lines, left = [], []
    for l in out.splitlines():
        if '\t' not in l:
            print(l)
            continue
        status, blind = l.split('\t')
        result = {'equal': 'equal', 'differs': 'differs', 'refused (blind)': 'blind-refused'}.get(status)
        if result is None:
            left.append(l)
            continue
        folder = os.path.basename(os.path.dirname(blind))
        tokens = '-'
        if folder.startswith('census-dup-') and folder[11:13] in SLICE_TOKENS:
            tokens = f'~{SLICE_TOKENS[folder[11:13]] // slice_files[folder[11:13]]}'
        note = 'the blind file is refused by the compiler now' if result == 'blind-refused' else '-'
        lines.append('\t'.join(['cards/oracle/' + os.path.basename(blind), result, '-', tokens, batch_of(folder),
                                blind, note]))
    with tempfile.NamedTemporaryFile('w', suffix='.tsv', delete=False, encoding='utf-8') as f:
        f.write('\n'.join(lines) + '\n')
    subprocess.run([TCG, 'verify', 'record', '--check', 'blind', '--from', f.name, '--label', 'compare'], cwd=ROOT,
                   check=True, timeout=300)
    os.unlink(f.name)
    for l in left:
        print(f'not recorded: {l}')
    return len(lines)


def write(check, label, about, rows):
    path = os.path.join(ROOT, 'cards/verify', f'{TODAY}-{check}-{label}.tsv')
    assert not os.path.exists(path), path
    with open(path, 'w', encoding='utf-8') as f:
        for a in about:
            f.write(f'# {a}\n')
        f.write('\t'.join(COLUMNS) + '\n')
        for r in rows:
            assert len(r) == len(COLUMNS) and all(x and '\t' not in x for x in r), r
            f.write('\t'.join(r) + '\n')
    print(f'{len(rows)} rows: {os.path.relpath(path, ROOT)}')


def field(s):
    s = ' '.join(str(s).split())
    return s or '-'


def judged(verdict_files):
    rep = representative()
    blind, audit, unmatched = [], [], []
    for vf in verdict_files:
        for r in csv.DictReader(open(vf, encoding='utf-8'), delimiter='\t', quoting=csv.QUOTE_NONE):
            stem = stem_of(r['card'])
            if stem is None:
                unmatched.append(f"{r['card']} ({r['ref']})")
                continue
            ref, note = r['ref'], f"{r['ref']}: {r['note']}"
            if r['check'] == 'blind' and r['folder'] != '-':
                for b in BLIND:
                    p = f"{b}/{r['folder']}/{stem}.card"
                    if p in rep:
                        ref = rep[p]
            row = [stem, r['date'], at_date(r['date']), at_date(r['date'], 'crates/tcg-kernel'), '?', '?', r['check'],
                   r['result'], r['class'], '-', batch_of(r['folder']), ref, note]
            (blind if r['check'] == 'blind' else audit).append([field(x) for x in row])
    for line in open(os.path.join(ROOT, 'cards/probe/doubts.tsv'), encoding='utf-8'):
        if line.startswith('#'):
            continue
        batch, card, status, doubt, resolution = (line.rstrip('\n').split('\t') + [''] * 5)[:5]
        if status == 'open':
            continue
        result, cls, why = DOUBTS.get(card, ('right', '-', 'reviewed: correct'))
        if status == 'reviewed' and 'correct' not in resolution:
            print(f'doubt not judged: {card}: {resolution[:80]}')
            continue
        stem = stem_of(card.split(' / ')[0])
        if stem is None:
            unmatched.append(f'{card} (cards/probe/doubts.tsv)')
            continue
        date = '2026-11-19'
        audit.append([field(x) for x in [stem, date, at_date(date), at_date(date, 'crates/tcg-kernel'), '?', '?',
                                         'audit', result, cls, '-', batch, 'cards/probe/doubts.tsv',
                                         f'K8 probe doubt ({status}): {why}']])
    about = ['backfilled 2026-12-02 by scripts/verify-backfill.py from judgements made before the record existed',
             'approximations: hash and lang ? (not recoverable); commit and kernel: the last commits on the date']
    write('blind', 'verdicts', about, blind)
    write('audit', 'backfill', about, audit)
    for u in unmatched:
        print(f'no card file: {u}')
    return len(blind), len(audit), len(unmatched)


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    n = compared()
    b, a, u = judged(sys.argv[1:])
    print(f'blind compared {n}; blind verdicts {b}; audit {a}; unmatched {u}')


if __name__ == '__main__':
    main()
