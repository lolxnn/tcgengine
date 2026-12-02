#!/usr/bin/env python3
"""A git worktree without a sample's cards, for a blind second conversion (standard library only).

    scripts/blind-workspace.py create NAME SAMPLE [--at COMMIT] [--out DIR]
    scripts/blind-workspace.py check NAME SAMPLE
    scripts/blind-workspace.py remove NAME

Step 5's three leaks came from searches over cards/oracle, which still held the cards being converted
blind (docs/reports/2026-12-02-step-5-baseline.md). A worktree without them closes the leak for every
tool that reads the files: ast-grep, rg, Read, `lang-ref.py`, `tcg-lsp --nearest`, `tcg check`.

create: `git worktree add --detach target/blind/NAME COMMIT` (default HEAD), then, in the worktree only:
  - deletes cards/oracle/STEM.card for each stem of SAMPLE (one per line, `#` lines skipped);
  - deletes every other file under cards/ (cards/raw, cards/rulings, cards/verify, cards/prelude.card
    aside) whose path holds a stem, or whose text holds a stem or a face's name in quotes ("Fury"): the
    scenarios, earlier blind conversions and census lists that name them;
  - drops the record rows (cards/verify/*.tsv) of the sample's cards;
  - copies each sample card's cards/raw and cards/rulings file from this checkout when the worktree
    lacks it (a batch's new imports are untracked until its commit), so `tcg check` there compares the
    printed fields;
  - links target/release/{tcg,tcg-lsp} to this checkout's builds, so `./target/release/tcg check` works,
    and the card grammar every `libraryPath` of sgconfig.yml names, so `ast-grep --lang card` works;
  - creates the output folder (--out, default cards/census/NAME/blind in this checkout) and prints it.
  It lists, without deleting, files outside cards/ that name a face in quotes (docs, tests): check them.
check: fails if a stem's card file, or a file under cards/ naming it, is still in the worktree.
remove: `git worktree remove --force`.

The blind agents work with the worktree as their directory and write only to the output folder. The LSP
tool is not blind: its server indexes the session's own checkout. They use `tcg-lsp --nearest` run in the
worktree (the corpus of the current directory) instead. Then `scripts/census-blind.py --compare` in this
checkout, on the output folder.
"""
import os
import re
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
KEEP = ('cards/raw/', 'cards/rulings/', 'cards/verify/', 'cards/oracle/')


def worktree(name):
    return os.path.join(ROOT, 'target', 'blind', name)


def stems(path):
    with open(path, encoding='utf-8') as f:
        return [l.strip() for l in f if l.strip() and not l.startswith('#')]


def faces(stem):
    """The card's face names, from its raw file ("Front // Back": both)."""
    path = os.path.join(ROOT, 'cards', 'raw', stem + '.txt')
    if not os.path.exists(path):
        sys.exit(f'no raw file for {stem}')
    with open(path, encoding='utf-8') as f:
        name = next((l[6:].strip() for l in f if l.startswith('name: ')), None)
    return [n for n in (name or '').split(' // ') if n]


def git(*args, cwd=ROOT):
    return subprocess.run(['git', '-C', cwd, *args], capture_output=True, text=True, check=True, timeout=120).stdout


def naming(wt, sample):
    """Files under cards/ of the worktree that name a sample card (KEEP aside), and files outside naming a face."""
    words = set(sample) | {f'"{n}"' for s in sample for n in faces(s)}
    quoted = {f'"{n}"' for s in sample for n in faces(s)}
    inside, outside = [], []
    for rel in git('ls-files', cwd=wt).splitlines():
        path = os.path.join(wt, rel)
        if not os.path.isfile(path):
            continue
        under = rel.startswith('cards/')
        if under and (rel.startswith(KEEP) or rel == 'cards/prelude.card'):
            continue
        try:
            with open(path, encoding='utf-8') as f:
                text = f.read()
        except (UnicodeDecodeError, OSError):
            continue
        if under:
            if any(s in rel for s in sample) or any(w in text for w in words):
                inside.append(rel)
        elif any(q in text for q in quoted):
            outside.append(rel)
    return inside, outside


def create(name, sample_path, at, out):
    sample = stems(sample_path)
    for s in sample:
        faces(s)
    wt = worktree(name)
    if os.path.exists(wt):
        sys.exit(f'{wt} exists: scripts/blind-workspace.py remove {name}')
    os.makedirs(os.path.dirname(wt), exist_ok=True)
    git('worktree', 'add', '--detach', wt, at)
    gone = 0
    for s in sample:
        p = os.path.join(wt, 'cards', 'oracle', s + '.card')
        if os.path.exists(p):
            os.remove(p)
            gone += 1
    inside, outside = naming(wt, sample)
    for rel in inside:
        os.remove(os.path.join(wt, rel))
    rows = 0
    verify = os.path.join(wt, 'cards', 'verify')
    for fn in sorted(os.listdir(verify)):
        if not fn.endswith('.tsv'):
            continue
        p = os.path.join(verify, fn)
        with open(p, encoding='utf-8') as f:
            lines = f.read().splitlines(keepends=True)
        kept = [l for l in lines if l.startswith('#') or l.split('\t', 1)[0] not in sample]
        rows += len(lines) - len(kept)
        with open(p, 'w', encoding='utf-8') as f:
            f.writelines(kept)
    copied = []
    for s in sample:
        for d in ('raw', 'rulings'):
            rel = os.path.join('cards', d, s + '.txt')
            if os.path.exists(os.path.join(ROOT, rel)) and not os.path.exists(os.path.join(wt, rel)):
                shutil.copyfile(os.path.join(ROOT, rel), os.path.join(wt, rel))
                copied.append(rel)
    links = [os.path.join('target', 'release', exe) for exe in ('tcg', 'tcg-lsp')]
    with open(os.path.join(ROOT, 'sgconfig.yml'), encoding='utf-8') as f:
        links += re.findall(r'^\s*libraryPath:\s*(\S+)', f.read(), re.M)
    linked = []
    for rel in links:
        src = os.path.join(ROOT, rel)
        if os.path.exists(src):
            os.makedirs(os.path.dirname(os.path.join(wt, rel)), exist_ok=True)
            os.symlink(src, os.path.join(wt, rel))
            linked.append(rel)
    out = os.path.abspath(out or os.path.join(ROOT, 'cards', 'census', name, 'blind'))
    os.makedirs(out, exist_ok=True)
    print(f'worktree {wt} at {at}: {len(sample)} cards, {gone} card files, {len(inside)} other files under '
          f'cards/ naming them and {rows} record rows removed')
    for rel in inside:
        print(f'  removed {rel}')
    print(f'{len(copied)} raw and rulings files copied in (untracked here); linked: {", ".join(linked)}')
    missing = sorted(set(links) - set(linked))
    if missing:
        print(f'not built here, so not linked: {", ".join(missing)}')
    if outside:
        print(f'{len(outside)} files outside cards/ name a sample card (kept; check they hold no card code):')
        for rel in outside:
            print(f'  {rel}')
    print(f'output folder: {out}')


def check(name, sample_path):
    wt = worktree(name)
    sample = stems(sample_path)
    left = [s for s in sample if os.path.exists(os.path.join(wt, 'cards', 'oracle', s + '.card'))]
    inside, _ = naming(wt, sample)
    rows = []
    verify = os.path.join(wt, 'cards', 'verify')
    for fn in sorted(os.listdir(verify)):
        if fn.endswith('.tsv'):
            with open(os.path.join(verify, fn), encoding='utf-8') as f:
                rows += [l for l in f if l.split('\t', 1)[0] in sample]
    for s in left:
        print(f'still there: cards/oracle/{s}.card')
    for rel in inside:
        print(f'still there: {rel}')
    if rows:
        print(f'still there: {len(rows)} record rows')
    if left or inside or rows:
        sys.exit(1)
    print(f'{wt}: none of the {len(sample)} cards is there')


def remove(name):
    wt = worktree(name)
    git('worktree', 'remove', '--force', wt)
    print(f'removed {wt}')


def main():
    args = sys.argv[1:]
    opts = {}
    for o in ('--at', '--out'):
        if o in args:
            i = args.index(o)
            opts[o] = args[i + 1]
            del args[i:i + 2]
    if args[:1] == ['create'] and len(args) == 3:
        create(args[1], args[2], opts.get('--at', 'HEAD'), opts.get('--out'))
    elif args[:1] == ['check'] and len(args) == 3:
        check(args[1], args[2])
    elif args[:1] == ['remove'] and len(args) == 2:
        remove(args[1])
    else:
        sys.exit(__doc__)


if __name__ == '__main__':
    main()
