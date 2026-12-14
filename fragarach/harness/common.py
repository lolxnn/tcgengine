"""Paths, pinned inputs and small helpers. No network access anywhere in harness/."""
import gzip, hashlib, json, os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BUILD = os.path.join(ROOT, 'build')          # large derived data, git-ignored
GENERATED = os.path.join(ROOT, 'generated')  # small derived data, committed
RESULTS = os.path.join(ROOT, 'results')
MANIFEST = os.path.join(ROOT, 'inputs/manifest.json')
SPLIT = os.path.join(ROOT, 'inputs/split.tsv')


def path(*p):
    return os.path.join(ROOT, *p)


def sha256(p):
    h = hashlib.sha256()
    with open(p, 'rb') as f:
        while b := f.read(1 << 20):
            h.update(b)
    return h.hexdigest()


def manifest():
    return json.load(open(MANIFEST))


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


def bulk():
    """The cards of the pinned bulk file (checked against the manifest)."""
    m = manifest()['bulk']
    p = path(m['path'])
    if sha256(p) != m['sha256']:
        raise SystemExit(f'{p} is not the pinned input')
    with gzip.open(p, 'rt', encoding='utf-8') as f:
        for line in f:
            if line.strip():
                yield json.loads(line)


def in_scope(c):
    """Real cards: legal or restricted in Vintage (drops tokens, art, funny, digital-only)."""
    return c['legalities']['vintage'] in ('legal', 'restricted')


def oracle_id(c):
    return c.get('oracle_id') or c['card_faces'][0]['oracle_id']
