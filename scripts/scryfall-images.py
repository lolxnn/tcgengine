#!/usr/bin/env python3
"""Fetch card image URLs from Scryfall for every card in cards/raw (one-off, polite).

Writes cards/images.tsv: oracle_id <TAB> name <TAB> image URL (image_uris.normal, e.g.
https://cards.scryfall.io/normal/front/b/3/<scryfall id>.jpg?<timestamp>). M12 cards use their
M12 printing. Uses POST /cards/collection (75 identifiers per request), 150 ms apart, with a
generic User-Agent, as Scryfall's API guidelines ask. Card data and images (c) Wizards of the
Coast, served by Scryfall (https://scryfall.com).
"""
import glob, json, os, re, sys, time, urllib.request

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
m12 = {l.split('\t')[1] for l in open(os.path.join(root, 'cards/sets/m12.tsv')) if not l.startswith('#')}
cards = []
for f in sorted(glob.glob(os.path.join(root, 'cards/raw/*.txt'))):
    t = open(f).read()
    oid = re.search(r'^oracle_id: (.+)$', t, re.M).group(1).strip()
    name = re.search(r'^name: (.+)$', t, re.M).group(1).strip()
    cards.append((oid, name))

def post(identifiers):
    req = urllib.request.Request(
        'https://api.scryfall.com/cards/collection',
        data=json.dumps({'identifiers': identifiers}).encode(),
        headers={'User-Agent': 'tcg-engine-scryfall/0.1', 'Accept': 'application/json',
                 'Content-Type': 'application/json'})
    with urllib.request.urlopen(req) as r:
        return json.load(r)

out = {}
for i in range(0, len(cards), 75):
    chunk = cards[i:i + 75]
    ids = [{'name': n, 'set': 'm12'} if oid in m12 else {'oracle_id': oid} for oid, n in chunk]
    data = post(ids)
    for c in data.get('data', []):
        uris = c.get('image_uris') or (c.get('card_faces') or [{}])[0].get('image_uris') or {}
        if 'normal' in uris:
            out[c['oracle_id']] = (c['name'], uris['normal'])
    for nf in data.get('not_found', []):
        print('not found:', nf, file=sys.stderr)
    time.sleep(0.15)

with open(os.path.join(root, 'cards/images.tsv'), 'w') as f:
    f.write('# oracle_id\tname\timage (Scryfall image_uris.normal; scripts/scryfall-images.py)\n')
    for oid, name in cards:
        if oid in out:
            f.write(f'{oid}\t{name}\t{out[oid][1]}\n')
print(f'{len(out)} of {len(cards)} images', file=sys.stderr)
