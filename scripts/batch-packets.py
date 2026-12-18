#!/usr/bin/env python3
"""One packet per card of a batch: all a converter needs to write it (standard library only).

    python3 -I scripts/batch-packets.py BATCH.tsv OUTDIR

BATCH.tsv is a cards/sets list (`n, oracle_id, name, …`; `#` lines skipped, `scripts/next-batch.py`
writes one). For each of its cards, OUTDIR/<stem>.card is the card's draft (`scripts/template-cards.py
--draft`: the fields, each ability's Oracle text, its code where two converted cards or more say it the
same way) with, as `;|` comment lines:
  - at the top, the card's rulings (cards/rulings);
  - under each `; TODO` line, the matching lines of the 2–3 converted cards that say that text, or the
    nearest (`tcg-lsp --nearest`, the language server's sentence search): their Oracle line and their
    code, copied from the card files;
  - under those, the language-reference entry (shape, meaning) of each form that code uses, once per
    packet (`scripts/lang-ref.py`).
A card of another layout than the normal one (a double-faced, split, Saga, Class card…) isn't drafted:
its packet has the raw file as `;|` lines and a TODO under each Oracle line of each face.

fragarach first (arch: fragarach.tiers, authoring.designed.stages): when the toolchain and a build are there,
`fragarach/bin/draft` drafts the batch. A card it drafts (tier clean or flagged) gets that draft instead of the
template one: each form under its Oracle line and the English said back (`;=`), `; TODO check:` where to look;
the converter records it with `--drafted`. A card it refuses keeps the template draft, with fragarach's reasons
and their gap rows (fragarach/gap-map.tsv) on a `;|` line.

The converter writes cards/oracle/<stem>.card from the packet: every TODO written, every `;|` line
deleted (`scripts/batch-check.py` refuses a card with either left). Prints a summary: cards, TODO lines
per card (a histogram), cards with no TODO (fully drafted), packet sizes, cards without a raw file
(import them first: `scripts/next-batch.py --missing-raw`).
"""
import collections, glob, importlib.util, os, re, subprocess, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import corpus, scryfall_bulk  # noqa: E402

ROOT = corpus.ROOT


def load(name, file):
    spec = importlib.util.spec_from_file_location(name, os.path.join(ROOT, 'scripts', file))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


tc = load('template_cards', 'template-cards.py')
lr = load('lang_ref', 'lang-ref.py')

MARK = ';| '
REFS = 3          # converted cards quoted per TODO
CODE_LINES = 12   # code lines quoted per converted card, at most
TEXT_CHARS = 200  # characters of a form's meaning, at most
# Forms every converter knows from the card-conversion skill (the abilities, logic, `is`; the card
# fields are left out by family): their reference entries would only make a packet longer.
KNOWN = {'triggered', 'activated', 'static', 'spell', 'cost', 'and', 'or', 'not', 'is', 'if', 'as', 'let',
         'mode', 'choose-one'}


def words(s, name=''):
    s = re.sub(r'\([^()]*\)', ' ', s.lower())
    if name:
        s = s.replace(name.lower(), ' ')
    return set(re.findall(r'[a-z0-9+/{}-]+', s))


def card_index():
    """Card name (and a front face's name) -> its file in cards/oracle."""
    out = {}
    for p in glob.glob(os.path.join(ROOT, 'cards/oracle/*.card')):
        with open(p, encoding='utf-8') as f:
            m = re.match(r'\(card "([^"]+)"', f.readline())
        if m:
            out.setdefault(m[1], p)
            out.setdefault(m[1].split(' // ')[0], p)
    return out


def card_blocks(path):
    """A card file's (Oracle comment lines, code lines) pairs, at any depth (back faces too)."""
    out = []
    with open(path, encoding='utf-8') as f:
        lines = f.read().rstrip().split('\n')[1:]
    for line in lines:
        s = line.strip()
        if s.startswith(';'):
            if not out or out[-1][1]:
                out.append(([], []))
            out[-1][0].append(s.lstrip(';').strip())
        elif out and s:
            out[-1][1].append(line)
    return out


def balance(code):
    """Code lines with the closing parentheses of the forms around them (the card's, a face's) cut."""
    text = '\n'.join(code)
    extra = text.count(')') - text.count('(')
    while extra > 0 and text.endswith(')'):
        text, extra = text[:-1].rstrip(), extra - 1
    lines = text.split('\n')
    indent = min((len(l) - len(l.lstrip()) for l in lines if l.strip()), default=0)
    return [l[indent:] for l in lines]


def matching(path, text, name):
    """The block of a converted card whose Oracle text is nearest `text`: (oracle lines, code lines)."""
    want = words(text)
    best, score = None, -1.0
    for comments, code in card_blocks(path):
        if not code:
            continue
        have = words(' '.join(comments), name)
        s = len(want & have) / max(len(want | have), 1)
        if s > score:
            best, score = (comments, code), s
    return best


def form_index():
    """Form head -> [(shape, meaning)], from the language reference (compiled forms and the prelude)."""
    forms, _ = lr.inventory()
    out = collections.defaultdict(list)
    for fam in forms:
        if fam == 'card':  # the card fields (a token's too): the skill's section 4
            continue
        for head, shape, text, _, _ in forms[fam]:
            text = re.sub(r'\s+', ' ', text).strip()
            if len(text) > TEXT_CHARS:
                text = text[:TEXT_CHARS].rsplit(' ', 1)[0] + ' …'
            out[head].append((shape, text))
    return out


def references(text, kind, names, own, index, forms, shown):
    """The `;|` lines under one TODO: each converted card's matching lines, then the forms they use."""
    out = []
    heads = []
    for n in [x for x in names if x != own][:REFS]:
        path = index.get(n)
        hit = matching(path, text, n) if path else None
        if not hit:
            continue
        comments, code = hit
        out.append(f'  {MARK}{"said so by" if kind == "exact" else "near"} {n}: {" ".join(comments)[:300]}')
        code = balance(code)
        cut = len(code) > CODE_LINES
        out += [f'  {MARK}    {l}' for l in code[:CODE_LINES]] + ([f'  {MARK}    …'] if cut else [])
        for h in re.findall(r'\(([a-z][a-z0-9/+*-]*)', '\n'.join(code)):
            if h not in heads:
                heads.append(h)
    for h in heads:
        if h in shown or h in KNOWN or h not in forms:
            continue
        shown.add(h)
        # A form of two families (a verb and a cost part): both, but not one that only points to the other.
        entries = [e for e in forms[h] if 'described under' not in e[1] and not e[1].startswith('Atom:')] or forms[h]
        for shape, meaning in entries[:2]:
            out.append(f'  {MARK}= {shape}: {meaning}')
    return out


def todo_text(lines, i):
    """The Oracle text a TODO line stands under: the comment lines just above it."""
    j = i
    while j > 0 and lines[j - 1].startswith('  ; ') and 'TODO' not in lines[j - 1]:
        j -= 1
    return ' '.join(l[4:] for l in lines[j:i])


def other_layout(c, raw):
    """A packet body for a card the draft doesn't handle: the raw file, then each face's lines."""
    out = [f'{MARK}layout {c["layout"]}: not drafted. Write the fields and faces from the raw file below '
           f'(card-conversion skill, section 5).']
    out += [f'{MARK}raw: {l}' for l in raw.rstrip().split('\n')]
    out += [f'(card "{c["name"]}"', f'  (oracle-id "{c["oracle_id"]}")',
            '  ; TODO: the fields and faces of this layout, from the raw file']
    faces = c.get('card_faces') or [c]
    for face in faces:
        if len(faces) > 1:
            out.append(f'  ; ({face.get("name", "")})')
        for g in tc.groups(face.get('oracle_text') or ''):
            if not re.sub(r'\s*\([^()]*\)', '', g[0]).strip():
                continue
            out += [f'  ; {l}' for l in g]
            out.append('  ; TODO: write this ability')
    return out


def fragarach_drafts(oids):
    """fragarach's drafts of the batch (`fragarach/bin/draft`, arch: fragarach.tiers): {oid: (tier, reasons, gaps,
    file or None)}, from target/fragarach/drafts/index.tsv. Empty, said loudly, without the toolchain or a build."""
    exe = os.path.join(ROOT, 'fragarach/bin/draft')
    if not (os.path.isdir(os.path.join(ROOT, '.toolchain/gf-pkg'))
            and os.path.exists(os.path.join(ROOT, 'target/fragarach/build/cards_work.tsv'))):
        print('⚠ no fragarach drafts: no toolchain or no build (tcg fragarach setup, tcg fragarach measure); '
              'every card gets the template draft')
        return {}
    r = subprocess.run(['bash', exe, *oids], capture_output=True, text=True, timeout=1800)
    if r.returncode:
        print(f'⚠ no fragarach drafts: fragarach/bin/draft failed:\n{r.stderr[-2000:]}')
        return {}
    print('fragarach: ' + ', '.join(l.replace('\t', ' ') for l in r.stdout.splitlines()))
    out = {}
    with open(os.path.join(ROOT, 'target/fragarach/drafts/index.tsv'), encoding='utf-8') as f:
        for l in f:
            if l.startswith('#'):
                continue
            oid, _, tier, why, gs, path = l.rstrip('\n').split('\t')
            out[oid] = (tier, why, gs, None if path == '-' else os.path.join(ROOT, path))
    return out


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    batch, outdir = sys.argv[1], sys.argv[2]
    with open(batch, encoding='utf-8') as f:
        want = {}
        for l in f:
            if l.strip() and not l.startswith('#') and '\t' in l:
                col = l.rstrip('\n').split('\t')
                want[col[1]] = col[2]
    os.makedirs(outdir, exist_ok=True)
    learned = tc.learn()
    shapes = tc.templates(learned)
    index = card_index()
    forms = form_index()
    fr = fragarach_drafts(sorted(want))

    drafts = {}  # oracle id -> (card, stem, lines)
    for c in scryfall_bulk.records('oracle_cards'):
        oid = c.get('oracle_id')
        if oid not in want or oid in drafts:
            continue
        stem = f'{tc.imp.slug(c["name"])}--{oid}'
        raw_path = os.path.join(ROOT, f'cards/raw/{stem}.txt')
        raw = open(raw_path, encoding='utf-8').read() if os.path.exists(raw_path) else None
        tier, why, gs, path = fr.get(oid, (None, '', '', None))
        if path:
            # fragarach's draft: review it, keep its `;;`/`;=` lines out of the card (batch-check refuses them)
            with open(path, encoding='utf-8') as f:
                body = f.read().rstrip('\n').split('\n')
            head = body[0].removeprefix(';; drafted-by ').split(' tier ')[0]
            lines = [f'{MARK}fragarach draft, tier {tier}: check each form against the Oracle line above it and the '
                     f'English its meaning says back (`;=`); settle every `; TODO check:`; delete the `;; drafted-by` and '
                     f'`;=` lines; record the card with --drafted "{head} {tier}".'] + body
            # the card's closing parenthesis is added below, as for a template draft
            lines[-1] = lines[-1][:-1] if lines[-1].endswith(')') else lines[-1]
        elif c['layout'] == 'normal':
            lines, _, _ = tc.draft(c, learned, shapes, hints=False)
        else:
            lines = other_layout(c, raw or '(no raw file)')
        if tier == 'refused':
            lines = [f'{MARK}fragarach refused it: {why} (gap rows: {gs}; fragarach/gap-map.tsv, `fragarach` = its own '
                     f'gap, not ours)'] + lines
        drafts[oid] = (c, stem, lines, raw is not None)

    # One sentence search for every TODO of the batch.
    todos = [(oid, i, todo_text(lines, i)) for oid, (_, _, lines, _) in drafts.items()
             for i, l in enumerate(lines) if l.strip() == '; TODO: write this ability']
    found = tc.nearest([t for _, _, t in todos])
    near = {(oid, i): (t, k, ns) for (oid, i, t), (k, ns) in zip(todos, found)}

    hist, sizes, full, no_raw, other = collections.Counter(), [], [], [], []
    bulk_rulings = None
    for oid, (c, stem, lines, has_raw) in drafts.items():
        shown = set()
        out = [f'{MARK}packet: write every TODO, from the references under it and your own judgement; delete '
               f'every `;|` line. Blocked: no file, a gap id in the report. Research beyond this packet: the HARD list.']
        rpath = os.path.join(ROOT, f'cards/rulings/{stem}.txt')
        if os.path.exists(rpath):
            with open(rpath, encoding='utf-8') as f:
                out += [f'{MARK}ruling: {l[2:].strip()}' for l in f if l.startswith('- ')]
        elif not has_raw:
            # Not imported yet (an import writes a rulings file when there are rulings): the bulk file's.
            if bulk_rulings is None:
                bulk_rulings = tc.imp.rulings_by_oracle_id()
            rs = sorted(bulk_rulings.get(oid, []), key=lambda r: (r['published_at'], r['comment']))
            out += [f'{MARK}ruling: {r["published_at"]} ({r["source"]}): {" ".join(r["comment"].split())}' for r in rs]
        n = 0
        for i, l in enumerate(lines):
            out.append(l)
            if 'TODO' in l:
                n += 1
            if (oid, i) in near:
                t, kind, names = near[(oid, i)]
                names = [x for x in names if x != c['name']]
                if kind in ('exact', 'near') and names:
                    out[-1] += f' ({"said so by" if kind == "exact" else "nearest"}: {", ".join(names)})'
                    out += references(t, kind, names, c['name'], index, forms, shown)
                else:
                    out[-1] += ' (no converted card says it)'
        close = '\n)\n' if out[-1].lstrip().startswith(';') else ')\n'
        text = '\n'.join(out) + close
        with open(os.path.join(outdir, f'{stem}.card'), 'w', encoding='utf-8') as f:
            f.write(text)
        hist[n] += 1
        sizes.append(len(text.encode()))
        if n == 0:
            full.append(c['name'])
        if not has_raw:
            no_raw.append(c['name'])
        if c['layout'] != 'normal':
            other.append(f'{c["name"]} ({c["layout"]})')

    missing = sorted(set(want) - set(drafts))
    print(f'{len(drafts)} packets -> {outdir}')
    print('TODO lines per card: ' + ', '.join(f'{k}: {hist[k]}' for k in sorted(hist)))
    print(f'fully drafted (no TODO): {len(full)}' + (f': {", ".join(sorted(full))}' if full else ''))
    if sizes:
        s = sorted(sizes)
        print(f'packet size: median {s[len(s) // 2]} bytes, max {s[-1]}, total {sum(s)} '
              f'(about {sum(s) // 4} tokens)')
    if other:
        print(f'not drafted, other layout ({len(other)}): {", ".join(sorted(other))}')
    if no_raw:
        print(f'no raw file ({len(no_raw)}; import them first): {", ".join(sorted(no_raw))}')
    if missing:
        print(f'not in the Scryfall oracle file ({len(missing)}): {", ".join(want[m] for m in missing)}')


if __name__ == '__main__':
    main()
