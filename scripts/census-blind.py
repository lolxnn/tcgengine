#!/usr/bin/env python3
"""A copy of the converted cards without a batch's own files, for a blind second conversion; and the
comparison of blind conversions with the cards (standard library only; cards/census/review-c2.md: a
second run's searches over cards/oracle showed it the first conversions it was meant to check)

    scripts/census-blind.py BATCH STEMS_FILE     writes target/census-blind/BATCH/oracle/
    scripts/census-blind.py --compare [--list] [--record [--batch B] [--tokens T]] DIR...
                                                 compares each blind DIR/*.card with cards/oracle

STEMS_FILE lists the batch's stems, one per line. The copy holds every other cards/oracle/*.card
file; the second run searches the copy, not cards/oracle, so its searches can't show it the first
conversion. Prints the copy's path.

--compare: each blind file against the file of the same name in cards/oracle as it is today, both
compiled by `tcg ir --normal` (master plan step 3: the IR's normal form, order-free lists sorted and
bindings renumbered; equal means the same). The same blind text found in several folders is one
pair. Prints the counts (also "as compiled": plain `tcg ir`), and with --list one line per pair:
equal | differs | refused (which side) | no-original, then the file. Needs target/release/tcg.

--record: also writes the pairs to the verification record (cards/verify/, `tcg verify record --check
blind`): equal, differs (not judged: a reviewer's verdict is a later row), blind-refused (the blind file
doesn't compile); the ref is the blind file, the batch --batch B or the blind file's folder, the tokens
--tokens T (per card, `~N` an estimate; `-` without it). A pair whose
original doesn't compile or is gone is left out and named.
"""
import concurrent.futures, hashlib, os, shutil, subprocess, sys, tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TCG = os.path.join(ROOT, 'target/release/tcg')


def copy(batch, stems_file):
    stems = {l.strip() for l in open(stems_file, encoding='utf-8') if l.strip()}
    out = os.path.join(ROOT, 'target/census-blind', batch, 'oracle')
    if os.path.exists(out):
        shutil.rmtree(out)
    os.makedirs(out)
    src = os.path.join(ROOT, 'cards/oracle')
    kept = left_out = 0
    for name in sorted(os.listdir(src)):
        if not name.endswith('.card'):
            continue
        if name[:-5] in stems:
            left_out += 1
            continue
        shutil.copy2(os.path.join(src, name), os.path.join(out, name))
        kept += 1
    if left_out != len(stems):
        sys.exit(f'{len(stems) - left_out} of the batch stems have no file in cards/oracle')
    print(os.path.relpath(out, ROOT))
    print(f'{kept} cards copied, {left_out} left out', file=sys.stderr)


def ir(path, normal):
    """The file's compiled IR (one line per card), or None if it is refused."""
    args = [TCG, 'ir'] + (['--normal'] if normal else []) + [path]
    out = subprocess.run(args, capture_output=True, text=True, timeout=60, cwd=ROOT).stdout.strip()
    return out if out.startswith('CardDef') else None


def record(rows, batch, tokens='-'):
    """Write the compared pairs as blind rows of the verification record, in one run file."""
    lines, left = [], []
    for status, _, blind in rows:
        orig = os.path.join('cards/oracle', os.path.basename(blind))
        rel = os.path.relpath(blind, ROOT)
        result = {'equal': 'equal', 'differs': 'differs', 'refused (blind)': 'blind-refused'}.get(status)
        if result is None:
            left.append(f'{status}\t{rel}')
            continue
        note = 'the blind file is refused by the compiler now' if result == 'blind-refused' else '-'
        b = batch or os.path.basename(os.path.dirname(blind))
        lines.append('\t'.join([orig, result, '-', tokens, b, rel, note]))
    if not lines:
        print('nothing to record')
        return
    with tempfile.NamedTemporaryFile('w', suffix='.tsv', delete=False, encoding='utf-8') as f:
        f.write('\n'.join(lines) + '\n')
    try:
        args = [TCG, 'verify', 'record', '--check', 'blind', '--from', f.name, '--label', batch or 'compare']
        subprocess.run(args, check=True, cwd=ROOT, timeout=300)
    finally:
        os.unlink(f.name)
    for l in left:
        print(f'not recorded: {l}')


def compare(dirs, show, rec=False, batch=None, tokens='-'):
    if not os.path.exists(TCG):
        sys.exit('build it first: cargo build --release -p tcg-cli')
    pairs = {}
    for d in dirs:
        for name in sorted(os.listdir(d)):
            if name.endswith('.card'):
                p = os.path.join(d, name)
                text = open(p, encoding='utf-8').read()
                pairs.setdefault((name, hashlib.sha1(text.encode()).hexdigest()), p)

    def judge(item):
        (name, _), blind = item
        orig = os.path.join(ROOT, 'cards/oracle', name)
        if not os.path.exists(orig):
            return 'no-original', False, blind
        a, b = ir(orig, True), ir(blind, True)
        if a is None or b is None:
            return 'refused (' + ('original' if a is None else 'blind') + ')', False, blind
        return ('equal' if a == b else 'differs'), ir(orig, False) == ir(blind, False), blind

    with concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as ex:
        rows = list(ex.map(judge, sorted(pairs.items())))
    counts = {}
    for status, _, _ in rows:
        counts[status] = counts.get(status, 0) + 1
    compiled = counts.get('equal', 0) + counts.get('differs', 0)
    if show:
        for status, _, blind in rows:
            print(f'{status}\t{os.path.relpath(blind, ROOT)}')
    print(f'{len(rows)} pairs; {compiled} compile on both sides; equal as compiled '
          f'{sum(raw for _, raw, _ in rows)}, equal in normal form {counts.get("equal", 0)}; ' +
          ', '.join(f'{k} {v}' for k, v in sorted(counts.items()) if k not in ('equal',)))
    if rec:
        record(rows, batch, tokens)


def main():
    args = sys.argv[1:]
    if args[:1] == ['--compare']:
        show = '--list' in args
        opts = {'--batch': None, '--tokens': '-'}
        for k in opts:
            if k in args:
                i = args.index(k)
                opts[k] = args[i + 1]
                del args[i:i + 2]
        dirs = [a for a in args[1:] if a not in ('--list', '--record')]
        if not dirs:
            sys.exit(__doc__)
        compare(dirs, show, '--record' in args, opts['--batch'], opts['--tokens'])
    elif len(args) == 2:
        copy(*args)
    else:
        sys.exit(__doc__)


if __name__ == '__main__':
    main()
