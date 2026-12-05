#!/usr/bin/env python3
"""Fill in card image URLs for every card in cards/raw and cards/oracle, from Scryfall's bulk file (no API request
per card; scryfall_bulk caches the file in target/scryfall).

Writes cards/images.tsv: oracle_id <TAB> name <TAB> image URL (image_uris.normal, e.g.
https://cards.scryfall.io/normal/front/b/3/<scryfall id>.jpg?<timestamp>). Rows already there are
kept (an imported set's cards show that set's printing). Card data and images (c) Wizards of the
Coast, served by Scryfall (https://scryfall.com).

--check: write nothing and read no bulk file; list the cards with no row and exit 1 if there are any
(the gate runs it: a card without one shows as a drawn face in the simulator).
"""
import glob, os, re, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import scryfall_bulk  # noqa: E402

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
path = os.path.join(root, 'cards/images.tsv')
rows = {}
for line in open(path):
    if not line.startswith('#') and line.strip():
        oid, name, url = line.rstrip('\n').split('\t')
        rows[oid] = (name, url)
kept = len(rows)

wanted = {}
for f in sorted(glob.glob(os.path.join(root, 'cards/raw/*.txt'))):
    t = open(f).read()
    oid = re.search(r'^oracle_id: (.+)$', t, re.M).group(1).strip()
    if oid not in rows:
        wanted[oid] = re.search(r'^name: (.+)$', t, re.M).group(1).strip()
# Cards converted without a raw file (written by hand, e.g. Command Tower) need one too.
for f in sorted(glob.glob(os.path.join(root, 'cards/oracle/*.card'))):
    t = open(f).read()
    m = re.search(r'\(oracle-id "([^"]+)"', t)
    n = re.search(r'^\(card "((?:[^"\\]|\\.)*)"', t, re.M)
    if m and n and m.group(1) not in rows:
        wanted.setdefault(m.group(1), n.group(1))

if '--check' in sys.argv[1:]:
    for oid, name in sorted(wanted.items(), key=lambda r: r[1]):
        print(f'no image: {name} ({oid})')
    if wanted:
        print(f'{len(wanted)} cards without an image in cards/images.tsv: run scripts/scryfall-images.py', file=sys.stderr)
    sys.exit(1 if wanted else 0)

for c in scryfall_bulk.records('oracle_cards'):
    oid = c.get('oracle_id') or (c.get('card_faces') or [{}])[0].get('oracle_id')
    if oid not in wanted:
        continue
    uris = c.get('image_uris') or (c.get('card_faces') or [{}])[0].get('image_uris') or {}
    if 'normal' in uris:
        rows[oid] = (wanted.pop(oid), uris['normal'])

with open(path, 'w') as f:
    f.write('# oracle_id\tname\timage (Scryfall image_uris.normal; scripts/scryfall-images.py)\n')
    for oid, (name, url) in sorted(rows.items(), key=lambda r: r[1][0]):
        f.write(f'{oid}\t{name}\t{url}\n')
print(f'{kept} kept, {len(rows) - kept} added, {len(wanted)} without an image', file=sys.stderr)
