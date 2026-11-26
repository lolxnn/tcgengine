#!/usr/bin/env python3
"""Token art from Scryfall's token cards (the default_cards bulk file, cached by scryfall_bulk).

Writes cards/token-images.tsv: key <TAB> image URL, where the key is what the session knows of a
token (tcg-play `token_key`): its name, the words of its type line (lower case, sorted, without
"Token"), its power/toughness ("-" for none) and its colors (W U B R G letters).

A key is written only when every Scryfall token with it has the same rules text: the art shown
then can't print other abilities than the token's. Others (a 2/2 green Wolf printed with and
without abilities) get no art under that key; but their printings with no rules text at all are
written under the key and "|vanilla" (tcg-play looks it up for a token with no abilities: a white
1/1 Soldier, a red 1/1 Goblin), so a vanilla token gets a vanilla printing's art. The page draws the
face of a token with neither.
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
# The newest printing with no rules text, by key.
vanilla = {}
for c in scryfall_bulk.records('default_cards'):
    if c.get('layout') != 'token' or c.get('lang', 'en') != 'en':
        continue
    uris = c.get('image_uris') or {}
    if 'normal' not in uris:
        continue
    k = key(c['name'], c.get('type_line', ''), c.get('power'), c.get('toughness'), c.get('colors') or [])
    text = (c.get('oracle_text') or '').strip()
    texts[k].add(text)
    released = c.get('released_at', '')
    # The newest printing's art.
    if k not in art or released > art[k][0]:
        art[k] = (released, uris['normal'])
    if not text and (k not in vanilla or released > vanilla[k][0]):
        vanilla[k] = (released, uris['normal'])

kept = sorted(k for k in art if len(texts[k]) == 1)
# Keys with several rules texts, one of them none: the vanilla printings' art, for vanilla tokens.
plain = sorted(k for k in vanilla if len(texts[k]) > 1)
with open(path, 'w') as f:
    f.write('# key (name|type words|P/T|colors; tcg-play token_key; "|vanilla": for a token with no abilities)\timage (Scryfall token, one rules text; scripts/scryfall-token-images.py)\n')
    for k in kept:
        f.write(f'{k}\t{art[k][1]}\n')
    for k in plain:
        f.write(f'{k}|vanilla\t{vanilla[k][1]}\n')
print(f'{len(kept)} tokens with art, {len(plain)} more for vanilla tokens, {len(art) - len(kept) - len(plain)} left out (several rules texts)', file=sys.stderr)
