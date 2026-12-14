"""Paths, the input, the split and small helpers. No network access anywhere in harness/."""
import functools, gzip, hashlib, json, os, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))   # fragarach/
TOP = os.path.dirname(ROOT)                                           # the tcgengine repository
OUT = os.path.join(TOP, 'target/fragarach')                           # everything derived, git-ignored
BUILD = os.path.join(OUT, 'build')           # large derived data
RESULTS = os.path.join(OUT, 'results')       # the numbers
GENERATED = os.path.join(ROOT, 'generated')  # small derived data, committed
SPLIT = os.path.join(ROOT, 'split.json')

sys.path.insert(0, os.path.join(TOP, 'scripts'))
import corpus, scryfall_bulk  # noqa: E402  (our corpus and scope: arch: cards.corpus)


def path(*p):
    return os.path.join(ROOT, *p)


def sha256(p):
    h = hashlib.sha256()
    with open(p, 'rb') as f:
        while b := f.read(1 << 20):
            h.update(b)
    return h.hexdigest()


def split():
    return json.load(open(SPLIT))


def _below(oid, rule):
    return int(hashlib.sha256(f'{rule["salt"]}:{oid}'.encode()).hexdigest(), 16) % 100 < rule['percent']


def side(oid):
    """`heldout`, `dev` or `work`, by the two salted rules of split.json (arch: fragarach.measure.split). The rule is
    the split: a card new to the corpus falls on its side by the same rule, so no card ever changes side."""
    s = split()
    return 'heldout' if _below(oid, s['heldout']) else 'dev' if _below(oid, s['dev']) else 'work'


def write_json(p, x):
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, 'w') as f:
        json.dump(x, f, indent=1, ensure_ascii=False)
        f.write('\n')


def jsonl(p):
    with open(p) as f:
        return [json.loads(l) for l in f]


def write_jsonl(p, rows):
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, 'w') as f:
        for r in rows:
            f.write(json.dumps(r, ensure_ascii=False) + '\n')


def pinned():
    """Whether this run reads the pinned bulk file (FRAGARACH_INPUT=pinned) instead of our corpus."""
    v = os.environ.get('FRAGARACH_INPUT', 'corpus')
    if v not in ('corpus', 'pinned'):
        raise SystemExit(f'FRAGARACH_INPUT is corpus or pinned, not {v}')
    return v == 'pinned'


def input_path():
    """The bulk file read: Scryfall's oracle_cards as our corpus caches it (scripts/scryfall_bulk.py, never fetched
    from here), or the pinned file of split.json, checked by its sha256."""
    if not pinned():
        return scryfall_bulk.cached_path('oracle_cards')
    m = split()['pinned']
    p = path(m['path'])
    if not os.path.exists(p) or sha256(p) != m['sha256']:
        raise SystemExit(f'{p} is not the pinned input (split.json: {m["url"]})')
    return p


def bulk():
    """The cards of the input (`input_path`), every record: filter with `in_scope`."""
    with gzip.open(input_path(), 'rt', encoding='utf-8') as f:
        for line in f:
            if line.strip():
                yield json.loads(line)


@functools.cache
def _paper():
    return corpus.paper_ids(fetch=False)


def in_scope(c):
    """Our corpus scope (`corpus.SCOPE`: paper cards legal or restricted in Vintage). On the pinned input it selects
    the same 32,495 cards as fragarach's own rule did (Vintage legal or restricted)."""
    return corpus.in_scope(c, _paper())


def oracle_id(c):
    return c.get('oracle_id') or c['card_faces'][0]['oracle_id']
