"""Drafts of cards for an agent to review (arch: fragarach.tiers, authoring.designed.*).

    draft.py FRAGARACH_EXE OID...

Reads the work build (build/cards_work.tsv, ambiguous_work.tsv: `run.sh` or `tcg fragarach build`); a card not in it is
reported and skipped. For each card it writes `target/fragarach/drafts/<slug>--<oid>.card`, formatted by `tcg fmt`:

    ;; drafted-by fragarach@COMMIT tier TIER
    (card ...
      ; <the Oracle text of an ability>
      ;= <the English its IR says back>
      ; TODO <a flag to check: lost words, other readings, nothing said back>
      (form ...))

and `drafts/index.tsv`: oid, name, tier, reasons, gaps (gap-map.tsv), file (`-` for a refused card). Tiers:
- clean: `tcg check` accepts it, no flag;
- flagged: accepted, with a flag: an ability said back with other meaning-carrying words (lost.meaning), a sentence
  with more than one reading, an ability nothing is said back for;
- refused: a core gap (not parsed, a reference not resolved, ...), a backend refusal, or `tcg check` rejects it.
  No card is written: the template draft stays for it (batch-packets.py), with these reasons beside it.
Each reason maps to a row of cards/gaps.tsv through fragarach/gap-map.tsv; a reason without a row is printed.
"""
import collections, os, re, subprocess, sys, tempfile
from common import BUILD, OUT, ROOT, TOP, bulk, in_scope, oracle_id
from convert import headers_of, tool
from lexicon import faces
from lost import meaning
from oracle_text import NUMBERS, groups, strip_reminder

DRAFTS = os.path.join(OUT, 'drafts')
GAP_MAP = os.path.join(ROOT, 'gap-map.tsv')
PGF = os.path.join(BUILD, 'gf/Oracle.pgf')


def slug(name):
    return re.sub(r'[^a-z0-9]+', '-', name.lower()).strip('-')


WORDS = {v: k for k, v in NUMBERS.items()}


def plain(t, name):
    """A sentence in the token format (oracle_text.tokens) as English to read beside the Oracle text: numbers written
    as words again, symbols, P/T and punctuation joined, `~` the card's name, sentences capitalized (owner, 2026-12-18)."""
    s = re.sub(r'# (\d+)', lambda m: WORDS.get(int(m[1]), m[1]), t)
    s = re.sub(r'\{ (\d+) \}', r'{\1}', s)
    s = re.sub(r'([+-]) (\d+|x|X|\*)', r'\1\2', s)
    s = re.sub(r'(\S+) / (\S+)', r'\1/\2', s)
    s = re.sub(r'named "([^"]*)"', lambda m: 'named ' + m[1].replace('_', ' '), s)
    s = re.sub(r'“ ', '"', s)
    s = re.sub(r' ”', '"', s)
    s = re.sub(r' ([,.:;?!]|\'s)', r'\1', s)
    s = re.sub(r'(?<![\w{])x(?![\w}])', 'X', s)
    s = re.sub(r'\} (?=\{)', '}', s)
    s = s.replace('~', name.split(' // ')[0])
    return re.sub(r'(^|[.!?]"? |: |• |— |")([a-z])', lambda m: m[1] + m[2].upper(), s)


def gap_map():
    """{reason: gap id}: the rows of gap-map.tsv (reason, gap, note)."""
    out = {}
    for line in open(GAP_MAP):
        if line.strip() and not line.startswith('#'):
            f = line.rstrip('\n').split('\t')
            out[f[0]] = f[1]
    return out


def commit():
    """The commit of the compiler: the last that changed fragarach/, with `+` when its sources differ from it."""
    git = lambda *a: subprocess.run(['git', '-C', TOP, *a], capture_output=True, text=True).stdout.strip()
    h = git('log', '-1', '--format=%h', '--', 'fragarach')
    return h + ('+' if git('status', '--porcelain', '--', 'fragarach/src', 'fragarach/app', 'fragarach/grammar') else '')


def printed_lines(c):
    """{(face, ability): the Oracle line as printed}, numbered as oracle_text.units numbers abilities (a line that is
    reminder text only is not an ability)."""
    out = {}
    for n, (_, _, text) in enumerate(faces(c)):
        kept = [l for l in groups(text or '') if strip_reminder(l).strip()]
        out.update({(str(n), str(i)): l for i, l in enumerate(kept)})
    return out


def starts(text):
    """{path: offset} of every list in an S-expression: the path is the indices from the outer list down to it."""
    out, stack, i, n = {}, [], 0, len(text)   # stack: the index of the last element seen in each open list
    while i < n:
        ch = text[i]
        if ch == ')':
            stack.pop()
        elif not ch.isspace():
            if stack:
                stack[-1] += 1
            if ch == '(':
                if stack:
                    out[tuple(stack)] = i
                stack.append(-1)
            elif ch == '"':
                i += 1
                while text[i] != '"':
                    i += 2 if text[i] == '\\' else 1
            else:
                while i + 1 < n and not text[i + 1].isspace() and text[i + 1] not in '()':
                    i += 1
        i += 1
    return out


def place(body, notes):
    """The card with each note's comment lines put on lines of their own above the form at its path."""
    at = starts(body)
    for path, lines in sorted(notes.items(), key=lambda x: -at[x[0]]):
        k = at[path]
        line_start = body.rfind('\n', 0, k) + 1
        indent = ' ' * (k - line_start) if not body[line_start:k].strip() else '  ' * len(path)
        text = ''.join(f'{indent}{l}\n' for l in lines)
        body = body[:line_start] + text + body[line_start:] if not body[line_start:k].strip() else \
            body[:k] + '\n' + text + indent + body[k:]
    return body


def ability_groups(rows):
    """The abilities read together, as `say` groups them: an ability, or a modal head with its modes. [[(face, ability)]]."""
    out = []
    for r in rows:
        key = (r[2], r[4])
        if out and key in out[-1]:
            continue
        if r[5] == 'mode' and out and out[-1][0][0] == r[2]:
            out[-1].append(key)
        else:
            out.append([key])
    return out


def main():
    exe, wanted = sys.argv[1], sys.argv[2:]
    rows = collections.defaultdict(list)
    for line in open(os.path.join(BUILD, 'cards_work.tsv')):
        f = line.rstrip('\n').split('\t')
        if f[0] in wanted:
            rows[f[0]].append(f)
    for o in wanted:
        if o not in rows:
            print(f'{o}\tnot in the work build: no text, out of scope, or not on the work side')
    if not rows:
        return
    ambiguous = {l.split('\t', 1)[0] for l in open(os.path.join(BUILD, 'ambiguous_work.tsv'))}
    cards = {oracle_id(c): c for c in bulk() if in_scope(c) and oracle_id(c) in rows}
    os.makedirs(DRAFTS, exist_ok=True)
    tmp = tempfile.mkdtemp(prefix='draft-', dir=OUT)
    sub, headers = os.path.join(tmp, 'cards.tsv'), os.path.join(tmp, 'headers.tsv')
    with open(sub, 'w') as f:
        f.writelines('\t'.join(r) + '\n' for o in rows for r in rows[o])
    with open(headers, 'w') as f:
        f.writelines('\t'.join(h) + '\n' for o in rows for h in headers_of(cards[o]))
    converted = subprocess.run([exe, 'convert', '--tags', headers], stdin=open(sub), capture_output=True, text=True,
                               check=True, timeout=600).stdout
    status, body, tags = {}, {}, collections.defaultdict(dict)
    for chunk in converted.split('>> ')[1:]:
        first, _, rest = chunk.partition('\n')
        o, why = first.split('\t')
        status[o] = why
        if why == 'ok':
            body[o] = ''.join(l + '\n' for l in rest.split('\n') if l and not l.startswith(';@ '))
            for l in rest.split('\n'):
                if l.startswith(';@ '):
                    path, ids = l[3:].split(' ')
                    tags[o][tuple(int(p) for p in path.split('.'))] = [tuple(x.split('/')) for x in ids.split(',') if x]
    said = subprocess.run([exe, 'say', 'cards', PGF, sub, '0', '1'], capture_output=True, text=True, check=True,
                          timeout=600).stdout
    gaps, backs = collections.defaultdict(list), collections.defaultdict(list)
    for line in said.split('\n'):
        f = line.split('\t')
        if len(f) > 3 and f[1] == 'gap':
            gaps[f[0]].append(f[3])
        elif len(f) > 4 and f[1] == 'back':
            backs[f[0]].append((f[2], f[3], f[4]))
    mapping, unmapped, version = gap_map(), collections.Counter(), commit()
    written, index = {}, []
    for o, rs in rows.items():
        c, lines = cards[o], printed_lines(cards[o])
        unit = {}
        for r in rs:
            unit.setdefault((r[2], r[4]), []).append(r[8])
        reasons = sorted(set(gaps[o]))
        if status.get(o) not in (None, 'ok', 'not compiled'):
            reasons.append(status[o])
        if reasons:
            index.append([o, c['name'], 'refused', reasons])
            continue
        # what is said back, by ability group, in the order `say` prints them (its key is the group's units, joined)
        back = {}
        queue = list(backs[o])
        for g in ability_groups(rs):
            text = ' '.join(t for k in g for t in unit[k])
            hit = next((b for b in queue if b[1] == text), None)
            if hit:
                queue.remove(hit)
            back[g[0]] = (g, hit)
        notes, flags, placed = {}, [], set()
        for path, ids in sorted(tags[o].items()):
            ls = []
            for k in ids:
                if k in placed or k not in lines:
                    continue
                placed.add(k)
                ls.append(f'; {lines[k]}')
                if k in back:
                    g, hit = back[k]
                    if not hit:
                        ls.append('; TODO check: nothing is said back for this ability')
                        flags.append('not said back')
                        continue
                    face_name = faces(c)[int(k[0])][0]   # `~` is the face's own name (an adventure, a back face)
                    ls.append(f';= {plain(hit[2], face_name)}' if hit[0] == 'said' else f';= ({hit[0]})')
                    a, b = meaning(hit[1]), meaning(hit[2])
                    if hit[0] != 'said' or a != b:
                        lost = ' '.join(sorted(a - b)) or '-'
                        new = ' '.join(sorted(b - a)) or '-'
                        ls.append(f'; TODO check: said back with other words (only in the Oracle text: {lost}; only said back: {new})')
                        flags.append('other words')
                    many = [t for k2 in g for t in unit[k2] if t in ambiguous]
                    if many:
                        ls.append(f'; TODO check: {len(many)} sentence(s) of this ability have more than one reading')
                        flags.append('ambiguous')
            if ls:
                notes[path] = ls
        missing = [k for k in lines if k not in placed and k in unit]
        if missing:
            flags.append('not placed')
        text = place(body[o], notes)
        if missing:   # inside the card, before its closing parenthesis
            text = text.rstrip()[:-1] + '\n' + ''.join(
                f'  ; TODO check: written into no form of its own: {lines[k]}\n' for k in missing) + ')\n'
        p = os.path.join(DRAFTS, f'{slug(c["name"])}--{o}.card')
        written[o] = (p, text, flags)
    # tcg fmt, then tcg check; a card the engine rejects is refused, with the engine's message
    for o, (p, text, flags) in written.items():
        with open(p, 'w') as f:
            f.write(text)
    files = [p for p, _, _ in written.values()]
    tool(['fmt'], files)
    verdict = {}
    for l in tool(['check'], files):
        m = re.match(r'(.*?\.card): (.*)', l)
        if m:
            verdict[m[1].rsplit('--', 1)[-1][:-5]] = m[2]
    for o, (p, _, flags) in written.items():
        v = verdict.get(o, 'no answer')
        if v.startswith('error') or v == 'no answer':
            os.remove(p)
            index.append([o, cards[o]['name'], 'refused', ['rejected by the engine: ' + re.sub(r'\s+', ' ', v)[:200]]])
            continue
        tier = 'flagged' if flags else 'clean'
        with open(p) as f:
            text = f.read()
        with open(p, 'w') as f:
            f.write(f';; drafted-by fragarach@{version} tier {tier}\n' + text)
        index.append([o, cards[o]['name'], tier, sorted(set(flags)), p])
    with open(os.path.join(DRAFTS, 'index.tsv'), 'w') as f:
        f.write('# oid\tname\ttier\treasons or flags\tgaps\tfile  (fragarach/harness/draft.py)\n')
        for o, name, tier, why, *p in index:
            gs = []
            for w in why:
                key = re.sub(r':.*', '', w) if w.startswith('rejected') else w
                g = mapping.get(key)
                if tier == 'refused' and g is None:
                    unmapped[key] += 1
                gs.append(g or '-')
            f.write('\t'.join([o, name, tier, '; '.join(why) or '-', ','.join(sorted(set(gs))) or '-',
                               os.path.relpath(p[0], TOP) if p else '-']) + '\n')
    for tier, n in sorted(collections.Counter(x[2] for x in index).items()):
        print(f'{tier}\t{n}')
    for w, n in unmapped.most_common():
        print(f'reason without a row in gap-map.tsv\t{w}\t{n}')
    print(f'index\t{os.path.relpath(os.path.join(DRAFTS, "index.tsv"), TOP)}')


if __name__ == '__main__':
    main()
