"""Scryfall bulk data files, downloaded once and cached in target/scryfall/ (git-ignored).

`bulk_path(TYPE)` returns the local path of a bulk file (`rulings`, `oracle_cards`, ...), a
gzipped JSON Lines file from Scryfall's data CDN. The bulk metadata is fetched at most once a
day; a file is downloaded again only when Scryfall publishes a newer one. One request each.
Card data (c) Wizards of the Coast, served by Scryfall (https://scryfall.com/docs/api).
"""
import gzip, json, os, re, sys, time, urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CACHE = os.path.join(ROOT, 'target/scryfall')
HEADERS = {'User-Agent': 'tcg-engine-importer/0.1', 'Accept': 'application/json'}


def _fetch(url, path):
    req = urllib.request.Request(url, headers=HEADERS)
    with urllib.request.urlopen(req) as r, open(path + '.part', 'wb') as f:
        while chunk := r.read(1 << 20):
            f.write(chunk)
    os.rename(path + '.part', path)


def bulk_path(kind):
    os.makedirs(CACHE, exist_ok=True)
    meta_path = os.path.join(CACHE, 'bulk-data.json')
    if not (os.path.exists(meta_path) and time.time() - os.path.getmtime(meta_path) < 86400):
        _fetch('https://api.scryfall.com/bulk-data', meta_path)
    meta = next(b for b in json.load(open(meta_path))['data'] if b['type'] == kind)
    stamp = re.sub(r'[^0-9]', '', meta['updated_at'])[:14]
    path = os.path.join(CACHE, f'{kind}-{stamp}.jsonl.gz')
    if not os.path.exists(path):
        for old in os.listdir(CACHE):
            if old.startswith(kind + '-'):
                os.remove(os.path.join(CACHE, old))
        size = meta.get('compressed_size', 0) // 1_000_000
        print(f'downloading the {kind} bulk file ({size} MB, one request)', file=sys.stderr)
        _fetch(meta['jsonl_download_uri'], path)
    return path


def cached_path(kind):
    """The newest bulk file of `kind` already in the cache, without any request; an error naming the script that
    downloads it if there is none (for tools that must not reach the network, such as fragarach's harness)."""
    have = sorted(f for f in os.listdir(CACHE) if f.startswith(kind + '-')) if os.path.isdir(CACHE) else []
    if not have:
        raise SystemExit(f'no {kind} bulk file in {CACHE}: run scripts/corpus.py once to download it')
    return os.path.join(CACHE, have[-1])


def records(kind, fetch=True):
    """The records of a bulk file; `fetch=False` reads the cached one and never makes a request."""
    with gzip.open(bulk_path(kind) if fetch else cached_path(kind), 'rt') as f:
        for line in f:
            if line.strip():
                yield json.loads(line)
