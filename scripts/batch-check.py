#!/usr/bin/env python3
"""Check a batch's card files in one command (standard library only).

    python3 -I scripts/batch-check.py FILE|DIR…     (a directory: its .card files)

For all the files at once: `tcg check` (compiles, compares the oracle id and printed fields with the
raw file, reports `playable` or the gap), `scripts/card-lint.py`'s rules (mistakes that compile), and
what a packet (`scripts/batch-packets.py`) leaves behind if not finished: a `TODO`, a `;|` line, or a
fragarach draft's `;; drafted-by` or `;=` line. Then
`tcg fmt` rewrites the playable ones in the canonical layout. Prints one line per card, `ok` or `ERR`
with every reason (a compile error with its line), then a summary; exits 1 when any card isn't ok.
A missing raw file is a warning: `tcg check` can't compare the printed fields without it.
"""
import glob, importlib.util, os, re, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TCG = os.path.join(ROOT, 'target/release/tcg')

spec = importlib.util.spec_from_file_location('card_lint', os.path.join(ROOT, 'scripts/card-lint.py'))
lint = importlib.util.module_from_spec(spec)
spec.loader.exec_module(lint)


def files(args):
    out = []
    for a in args:
        out += sorted(glob.glob(os.path.join(a, '*.card'))) if os.path.isdir(a) else [a]
    return out


def where(src, msg):
    """A compile error's message with the line its span starts on."""
    m = re.search(r'message: "((?:[^"\\]|\\.)*)"', msg)
    s = re.search(r'span: Span \{ start: (\d+)', msg)
    text = m[1].replace('\\"', '"') if m else msg
    return f'line {src[:int(s[1])].count(chr(10)) + 1}: {text}' if s else text


def main():
    fs = files(sys.argv[1:])
    if not fs:
        sys.exit(__doc__)
    if not os.path.exists(TCG):
        sys.exit('no target/release/tcg: cargo build --release -p tcg-cli')
    src = {f: open(f, encoding='utf-8').read() for f in fs}
    errors = {f: [] for f in fs}
    warnings = {f: [] for f in fs}
    names = {}
    for f in fs:
        if re.search(r'\bTODO\b', src[f]):
            errors[f].append('a TODO is left')
        if re.search(r'^\s*;\|', src[f], re.M):
            errors[f].append('a packet line (;|) is left')
        # A fragarach draft's lines (arch: authoring.designed.stages): the drafted-by head and the English said back.
        if re.search(r'^\s*;; drafted-by ', src[f], re.M):
            errors[f].append('the draft line (;; drafted-by) is left: it goes on the record (tcg verify record --drafted)')
        if re.search(r'^\s*;=', src[f], re.M):
            errors[f].append('a said-back line (;=) of the draft is left')
        stem = os.path.basename(f)[:-5]
        if not os.path.exists(os.path.join(ROOT, f'cards/raw/{stem}.txt')):
            warnings[f].append('no raw file: printed fields not compared')
        allowed = set(re.findall(r';\s*lint: (\S+) \S', src[f]))
        for rule in sorted(set(lint.findings(src[f])) - allowed):
            errors[f].append(f'lint {rule} (scripts/card-lint.py)')

    r = subprocess.run([TCG, 'check'] + fs, cwd=ROOT, capture_output=True, text=True, timeout=300)
    # `tcg check` may print several lines for one file: a mismatch with the raw file (a printed field,
    # the oracle id) and then `NAME: playable`. Every line counts: a card is playable only when nothing
    # else was said about it.
    status, cur, given = {}, None, set(fs)
    for line in (r.stdout + r.stderr).splitlines():
        hit = line.split(': ', 1)[0]
        if hit in given:
            cur = hit
            status.setdefault(hit, []).append(line[len(hit) + 2:])
        elif cur:
            status[cur][-1] += ' ' + line.strip()
    playable = []
    for f in fs:
        said = status.get(f, ['no answer from tcg check'])
        if said[-1].endswith(': playable'):
            names[f] = said[-1][:-len(': playable')]
        for s in said:
            if s.endswith(': playable'):
                continue
            if s.startswith('error: '):
                errors[f].append(where(src[f], s[len('error: '):]))
            else:
                # `NAME: gated: …` (the capability gap) or `NAME: <a mismatch with the raw file>`.
                name, _, rest = s.partition(': ')
                if rest:
                    names[f] = name
                errors[f].append(rest or s)
        if said[-1].endswith(': playable') and not errors[f]:
            playable.append(f)

    formatted = []
    if playable:
        before = {f: src[f] for f in playable}
        subprocess.run([TCG, 'fmt'] + playable, cwd=ROOT, capture_output=True, text=True, timeout=300)
        formatted = [f for f in playable if open(f, encoding='utf-8').read() != before[f]]

    ok = 0
    for f in fs:
        label = names.get(f) or os.path.basename(f)
        warn = f'  (warning: {"; ".join(warnings[f])})' if warnings[f] else ''
        if errors[f]:
            print(f'ERR {label}: {" | ".join(errors[f])}{warn}')
        else:
            ok += 1
            print(f'ok  {label}{warn}')
    print(f'{ok} of {len(fs)} ok, {len(fs) - ok} with errors; {len(playable)} playable; '
          f'{len(formatted)} reformatted by tcg fmt')
    return 0 if ok == len(fs) else 1


if __name__ == '__main__':
    sys.exit(main())
