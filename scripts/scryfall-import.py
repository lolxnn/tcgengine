#!/usr/bin/env python3
"""Import a set from Scryfall into cards/ (standard library only).

    scripts/scryfall-import.py SET [--refresh]

Writes, for every card in the set (one file per Oracle card, keyed by oracle_id):
  cards/raw/<slug>--<oracle_id>.txt      Oracle fields and text (what `parse_raw` reads)
  cards/rulings/<slug>--<oracle_id>.txt  Scryfall rulings, when there are any
  cards/sets/<set>.tsv                   collector number, oracle_id, name
  cards/images.tsv                       image URL (image_uris.normal) of the set's printing

Cards already in cards/raw are left alone unless --refresh is given (then their Oracle text
is updated, and the import reports which ones changed). Multi-face cards keep the card's
oracle_id (for reversible cards, the first face's) and list each face.

Requests: the set's cards come from the paginated search (175 cards a page: two or three
requests for a set); rulings come from Scryfall's daily `rulings` bulk file, downloaded once
and cached in target/scryfall/ until Scryfall publishes a newer one. Never one request per
card. Scryfall etiquette (https://scryfall.com/docs/api): a generic User-Agent and an Accept
header, 120 ms between requests, no personal data sent.
Card data and images (c) Wizards of the Coast, served by Scryfall.
"""
import gzip, json, os, re, sys, time, urllib.parse, urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
HEADERS = {'User-Agent': 'tcg-engine-importer/0.1', 'Accept': 'application/json'}
_last = [0.0]
_count = [0]


def get(url):
    wait = 0.12 - (time.monotonic() - _last[0])
    if wait > 0:
        time.sleep(wait)
    _last[0] = time.monotonic()
    _count[0] += 1
    req = urllib.request.Request(url, headers=HEADERS)
    with urllib.request.urlopen(req) as r:
        return json.load(r)


def rulings_by_oracle_id():
    """The rulings bulk file: gzipped JSON Lines on Scryfall's data CDN, downloaded once and
    cached by its publication time. The bulk metadata itself is cached for a day."""
    cache_dir = os.path.join(ROOT, 'target/scryfall')
    os.makedirs(cache_dir, exist_ok=True)
    meta_path = os.path.join(cache_dir, 'bulk-data.json')
    if not (os.path.exists(meta_path) and time.time() - os.path.getmtime(meta_path) < 86400):
        json.dump(get('https://api.scryfall.com/bulk-data'), open(meta_path, 'w'))
    meta = next(b for b in json.load(open(meta_path))['data'] if b['type'] == 'rulings')
    stamp = re.sub(r'[^0-9]', '', meta['updated_at'])[:14]
    path = os.path.join(cache_dir, f'rulings-{stamp}.jsonl.gz')
    if not os.path.exists(path):
        for old in os.listdir(cache_dir):
            if old.startswith('rulings-'):
                os.remove(os.path.join(cache_dir, old))
        print(f'downloading the rulings bulk file ({meta.get("compressed_size", 0) // 1_000_000} MB, one request)', file=sys.stderr)
        req = urllib.request.Request(meta['jsonl_download_uri'], headers=HEADERS)
        with urllib.request.urlopen(req) as r, open(path + '.part', 'wb') as f:
            while chunk := r.read(1 << 20):
                f.write(chunk)
        os.rename(path + '.part', path)
    out = {}
    with gzip.open(path, 'rt') as f:
        for line in f:
            if line.strip():
                r = json.loads(line)
                out.setdefault(r['oracle_id'], []).append(r)
    return out


def slug(name):
    return re.sub(r'[^a-z0-9]+', '-', name.lower()).strip('-')


def oracle_id(card):
    if card.get('oracle_id'):
        return card['oracle_id']
    return card['card_faces'][0]['oracle_id']  # reversible cards


def face_fields(f, indent=''):
    out = []
    for key, label in (('mana_cost', 'mana_cost'), ('type_line', 'type_line')):
        out.append(f'{indent}{label}: {f.get(key, "")}')
    if 'power' in f:
        out.append(f'{indent}power/toughness: {f["power"]}/{f["toughness"]}')
    if 'loyalty' in f:
        out.append(f'{indent}loyalty: {f["loyalty"]}')
    text = f.get('oracle_text', '')
    if text:
        out.append(f'{indent}oracle_text:')
        out.extend(f'{indent}  {line}' for line in text.split('\n'))
    else:
        out.append(f'{indent}oracle_text: (none)')
    return out


def raw_text(card):
    lines = [f'name: {card["name"]}', f'oracle_id: {oracle_id(card)}', f'layout: {card["layout"]}']
    faces = card.get('card_faces')
    if faces and card['layout'] != 'normal':
        lines.append(f'faces: {len(faces)}')
        for i, f in enumerate(faces, 1):
            lines.append(f'face {i}: {f["name"]}')
            lines.extend(face_fields(f, '  '))
    else:
        lines.extend(face_fields(card))
    keywords = card.get('keywords') or []
    if keywords:
        lines.append(f'keywords: {", ".join(keywords)}')
    return '\n'.join(lines) + '\n'


def image(card):
    uris = card.get('image_uris') or (card.get('card_faces') or [{}])[0].get('image_uris') or {}
    return uris.get('normal', '')


def main():
    args = [a for a in sys.argv[1:] if not a.startswith('--')]
    refresh = '--refresh' in sys.argv
    if len(args) != 1:
        sys.exit(__doc__)
    code = args[0].lower()
    # Every printing in the set, in collector order; one entry per Oracle card (the first).
    q = urllib.parse.quote(f'e:{code}')
    url = f'https://api.scryfall.com/cards/search?q={q}&unique=prints&order=set&include_extras=false'
    # The search result is cached for a day, so re-running sends no requests.
    cache = os.path.join(ROOT, f'target/scryfall/set-{code}.json')
    os.makedirs(os.path.dirname(cache), exist_ok=True)
    if os.path.exists(cache) and time.time() - os.path.getmtime(cache) < 86400:
        cards = json.load(open(cache))
    else:
        cards = []
        while url:
            page = get(url)
            cards.extend(page['data'])
            url = page.get('next_page') if page.get('has_more') else None
        json.dump(cards, open(cache, 'w'))
    def number_key(c):
        m = re.match(r'(\d+)(.*)', c['collector_number'])
        return (int(m.group(1)), m.group(2)) if m else (10 ** 9, c['collector_number'])
    cards.sort(key=number_key)
    seen, unique = set(), []
    for c in cards:
        oid = oracle_id(c)
        if oid not in seen:
            seen.add(oid)
            unique.append(c)

    raw_dir, rulings_dir = os.path.join(ROOT, 'cards/raw'), os.path.join(ROOT, 'cards/rulings')
    all_rulings = rulings_by_oracle_id()
    existing = {f.split('--', 1)[1][:-4]: f for f in os.listdir(raw_dir) if '--' in f}
    added, changed, kept = [], [], 0
    for c in unique:
        oid = oracle_id(c)
        name = f'{slug(c["name"])}--{oid}.txt'
        text = raw_text(c)
        path = os.path.join(raw_dir, existing.get(oid, name))
        if oid in existing:
            if not refresh:
                kept += 1
                continue
            old = open(path).read()
            # Compare without the old importer's triage block.
            if old.split('\nengine triage')[0].rstrip() + '\n' != text:
                changed.append(c['name'])
        else:
            added.append(c['name'])
        with open(path, 'w') as f:
            f.write(text)
        rulings = sorted(all_rulings.get(oid, []), key=lambda r: (r['published_at'], r['comment']))
        if rulings:
            with open(os.path.join(rulings_dir, name), 'w') as f:
                f.write(f'name: {c["name"]}\noracle_id: {oid}\nsource: Scryfall rulings API\n\n')
                for r in rulings:
                    f.write(f'- {r["published_at"]} ({r["source"]}): {r["comment"]}\n')

    with open(os.path.join(ROOT, f'cards/sets/{code}.tsv'), 'w') as f:
        f.write('# collector_number\toracle_id\tname\n')
        for c in unique:
            f.write(f'{c["collector_number"]}\t{oracle_id(c)}\t{c["name"]}\n')

    # Images: this set's printing for its cards; other cards keep theirs.
    img_path = os.path.join(ROOT, 'cards/images.tsv')
    header, rows = '', {}
    for line in open(img_path):
        if line.startswith('#'):
            header = line
        elif line.strip():
            oid, nm, u = line.rstrip('\n').split('\t')
            rows[oid] = (nm, u)
    for c in unique:
        u = image(c)
        if u and (oracle_id(c) not in rows or refresh):
            rows[oracle_id(c)] = (c['name'], u)
    with open(img_path, 'w') as f:
        f.write(header)
        for oid, (nm, u) in sorted(rows.items(), key=lambda x: x[1][0]):
            f.write(f'{oid}\t{nm}\t{u}\n')

    layouts = {}
    for c in unique:
        layouts[c['layout']] = layouts.get(c['layout'], 0) + 1
    print(f'{code}: {len(unique)} cards ({len(cards)} printings); layouts {layouts}')
    print(f'  added {len(added)}, already present {kept}, refreshed with changes {len(changed)}')
    print(f'  {_count[0]} API requests')
    for n in changed:
        print(f'  changed: {n}')


if __name__ == '__main__':
    main()
