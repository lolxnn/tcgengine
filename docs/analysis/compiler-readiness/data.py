"""Loads everything the measurements share: extracted cards, raw Oracle text, the verification record, the corpus."""
import collections, glob, json, os, re, subprocess, sys

import text as T

sys.path.insert(0, os.path.join(T.ROOT, 'scripts'))
import gaps  # noqa: E402

OUT = os.path.join(T.HERE, 'out')
BIN = os.path.join(T.ROOT, 'target/compiler-readiness/release/readiness-extract')
TEMPLATE_COMMITS = {'6b0063e8': 'vanilla and keyword-only by template', '213aa1ca': '--reuse, top 5,000',
                    '009801b1': '--reuse, all', '1b9b7005': '--reuse, 49 more', 'c8793aad': 'reuse-2 (197; may include others)'}


def extracted():
    """The helper's output, one dict per card file (cached in out/extract.jsonl by run.sh)."""
    with open(os.path.join(OUT, 'extract.jsonl')) as f:
        return [json.loads(l) for l in f]


def raw(stem):
    """[(face name, Oracle text)] of cards/raw, or None."""
    p = os.path.join(T.ROOT, 'cards/raw', stem + '.txt')
    if not os.path.exists(p):
        return None
    faces, name, lines, on = [], None, [], False
    for l in open(p, encoding='utf-8').read().split('\n'):
        s = l.strip()
        m = re.match(r'(?:face \d+|name): (.*)', l)
        if m or not l.startswith(' ') and not (on and l.startswith('  ')):
            on = False
        if m:
            if name is not None:
                faces.append((name, '\n'.join(lines)))
            name, lines = m[1], []
        elif s == 'oracle_text:':
            on = True
        elif on:
            lines.append(s)
    faces.append((name, '\n'.join(lines)))
    # A multi-face file starts with the card's own `name:`, which has no text.
    return faces[1:] if len(faces) > 1 else faces


GOOD = {('blind', 'equal'), ('blind', 'equivalent'), ('blind', 'second-wrong'), ('scenario', 'pass'), ('xmage', 'pass'),
        ('audit', 'right')}
BAD = {('blind', 'wrong'), ('blind', 'both-wrong'), ('audit', 'wrong'), ('scenario', 'fail'), ('xmage', 'fail'),
       ('xmage', 'error'), ('xmage', 'known')}
SILENT = {('blind', 'blind-refused'), ('blind', 'not-written')}


def record():
    rows = []
    for p in sorted(glob.glob(os.path.join(T.ROOT, 'cards/verify/*.tsv')), key=lambda p: os.path.basename(p)[:-4]):
        head = None
        for l in open(p, encoding='utf-8'):
            if l.startswith('#') or not l.strip():
                continue
            f = l.rstrip('\n').split('\t')
            if head is None:
                head = f
            else:
                rows.append(dict(zip(head, f)))
    return rows


def latest(rows):
    """card -> its latest row per (check, ref), gate rows left out."""
    last = {}
    for r in rows:
        if r['check'] != 'gate':
            last[r['card'], r['check'], r['ref']] = r
    out = collections.defaultdict(list)
    for r in last.values():
        out[r['card']].append(r)
    return out


def tier(card_hash, rows):
    """T1, T2 or T3, and why. At the current hash an unfavourable or undecided row outweighs a favourable one."""
    rows = [r for r in rows if (r['check'], r['result']) not in SILENT]
    if not rows:
        return 'T2', 'gate only'
    now = [(r['check'], r['result']) for r in rows if r['hash'] == card_hash]
    if any(x in BAD for x in now):
        return 'T3', 'unfavourable at the current hash'
    # A `differs` whose file was judged since has a newer row with the same ref, so one left is undecided.
    if any(x not in GOOD for x in now):
        return 'T3', 'undecided at the current hash'
    if now:
        return 'T1', '+'.join(sorted({c for c, _ in now}))
    return 'T3', 'stale or unrecorded hash'


def template_written():
    """stem -> the commit of `template-cards.py` output that added it."""
    out = {}
    for c in TEMPLATE_COMMITS:
        r = subprocess.run(['git', 'show', '--name-status', '--format=', '--no-renames', c, '--', 'cards/oracle'],
                           cwd=T.ROOT, capture_output=True, text=True, timeout=60)
        for l in r.stdout.splitlines():
            if l.startswith('A\t'):
                out.setdefault(os.path.basename(l[2:])[:-5], c)
    return out


def corpus_cards():
    """(in-scope cards, {id: 'played'|'no-gap'|'gap'|'quarantined'})."""
    cards = T.corpus.load()
    g = gaps.card_gaps(gaps.read(), cards)
    state = {c['id']: 'played' if c['ours'] else 'quarantined' if c['id'] not in g else 'gap' if g[c['id']] else 'no-gap'
             for c in cards}
    return cards, state


def blocks(card):
    """One card's comment-to-form blocks, per face: what the reader's `attach` gives, with forms that have no
    comment of their own joined to the commented form before them.
    [{face, header, comments: [text], forms: [form], inner: n}] and the orphans."""
    out, orphans, dangling = [], [], []
    cs = [c for c in card['comments']]
    for f in card['faces']:
        cur = None
        for x in f['forms']:
            lead = [c['text'] for c in cs if c['owner'] == 'leads' and c['to'] == x['start']]
            inner = 0 if x['container'] else sum(c['at'] > x['start'] and c['at'] < x['end'] for c in cs)
            # Oracle lines written inside the form (a mode above its `(mode …)`) belong to the same block.
            nested = [] if x['container'] else [c['text'] for c in cs if x['start'] < c['at'] < x['end'] and not note(c['text'])]
            real = [t for t in lead if not note(t)]
            if real:
                real += nested
            if real or cur is None:
                cur = {'face': f['name'], 'header': f['header'], 'comments': real, 'forms': [x], 'inner': inner}
                (out if real else orphans).append(cur)
            else:
                cur['forms'].append(x)
                cur['inner'] += inner
    dangling = [c['text'] for c in cs if c['owner'] != 'leads' and not note(c['text'])]
    return out, orphans, dangling


def note(t):
    """A comment that isn't Oracle text: parenthesized (tcg-lsp's convention) or a lint waiver."""
    return t.startswith('(') or t.startswith('lint:')


def norm(items):
    """[(id, header, form)] -> {id: hash of the normalized IR, or None when refused}, through the helper."""
    if not items:
        return {}
    src = '\n'.join(json.dumps({'id': i, 'header': h, 'form': f}) for i, h, f in items) + '\n'
    r = subprocess.run([BIN, 'norm', T.ROOT], input=src, capture_output=True, text=True, timeout=300, check=True)
    return {d['id']: d.get('ir') for d in map(json.loads, r.stdout.splitlines())}
