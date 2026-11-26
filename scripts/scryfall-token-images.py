#!/usr/bin/env python3
"""Token art from Scryfall's token cards (the default_cards bulk file, cached by scryfall_bulk).

Writes cards/token-images.tsv: key <TAB> image URL, where the key is what the session knows of a
token (tcg-play `token_key`): its name, the words of its type line (lower case, sorted, without
"Token"), its power/toughness ("-" for none) and its colors (W U B R G letters).

A key is written only when every Scryfall token with it has the same rules text: the art shown
then can't print other abilities than the token's. Others (a 2/2 green Wolf printed with and
without abilities) get no art; the page draws their face.
"""
import os, sys
from collections import defaultdict

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import scryfall_bulk  # noqa: E402

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
path = os.path.join(root, 'cards/token-images.tsv')


def key(name, type_line, power, toughness, colors):
    words = sorted(w.lower() for w in type_line.replace('—', ' ').split() if w.lower() != 'token')
    pt = f'{power}/{toughness}' if power is not None and toughness is not None else '-'
    return f"{name}|{' '.join(words)}|{pt}|{''.join(c for c in 'WUBRG' if c in colors)}"


texts = defaultdict(set)
art = {}
for c in scryfall_bulk.records('default_cards'):
    if c.get('layout') != 'token' or c.get('lang', 'en') != 'en':
        continue
    uris = c.get('image_uris') or {}
    if 'normal' not in uris:
        continue
    k = key(c['name'], c.get('type_line', ''), c.get('power'), c.get('toughness'), c.get('colors') or [])
    texts[k].add((c.get('oracle_text') or '').strip())
    # The newest printing's art.
    if k not in art or c.get('released_at', '') > art[k][0]:
        art[k] = (c.get('released_at', ''), uris['normal'])

kept = sorted(k for k in art if len(texts[k]) == 1)
with open(path, 'w') as f:
    f.write('# key (name|type words|P/T|colors; tcg-play token_key)\timage (Scryfall token, one rules text; scripts/scryfall-token-images.py)\n')
    for k in kept:
        f.write(f'{k}\t{art[k][1]}\n')
print(f'{len(kept)} tokens with art, {len(art) - len(kept)} left out (several rules texts)', file=sys.stderr)
