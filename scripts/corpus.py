#!/usr/bin/env python3
"""K8 T1, the corpus store: every in-scope Oracle card, with what the analysis needs, in one file.
(standard library only; docs/archive/plans/k8-corpus-analysis.md)

    scripts/corpus.py            build target/corpus/cards.jsonl and target/corpus/sets/*.tsv

Input: Scryfall's `oracle_cards` (one record per Oracle card) and `default_cards` (every printing)
bulk files, downloaded once and cached by scripts/scryfall_bulk.py; docs/cr/cr.txt for keyword
classes; cards/ for what we play. Output, in target/corpus/ (git-ignored):

  cards.jsonl     one JSON object per in-scope card (SCOPE: `game:paper (legal:vintage OR
                  restricted:vintage)`):
                    id, name, layout, type_line, mana_cost, faces [{name, type_line, mana_cost,
                    oracle_text}],
                    keywords [{name, rule, class}]: rule is the CR keyword it belongs to (a
                    variant such as swampwalk or typecycling names its keyword: landwalk,
                    cycling); class is 702 (keyword ability), 701 (keyword action), word
                    (ability word, 207.2c), token (a predefined token, 111.10), layout (a
                    designation of a layout, such as prepared) or flavor (a flavor word,
                    207.2d, and anything else Scryfall lists: no rules of its own),
                    first {date, set, set_type} (first paper printing), era, edhrec_rank,
                    sets (every set it was printed in), ours (we play it: a .card file, or a
                    vanilla or basic raw file)
  sets/SET.tsv    every set's in-scope cards, in the cards/sets/ format
                  (collector_number, oracle_id, name)

Other scripts read the store with `load()` instead of the bulk files.
"""
import collections, glob, json, os, re, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import scryfall_bulk  # noqa: E402

ROOT = scryfall_bulk.ROOT
OUT = os.path.join(ROOT, 'target/corpus')
STORE = os.path.join(OUT, 'cards.jsonl')

# Printings that don't date a card's first appearance in paper Magic.
NOT_FIRST = {'token', 'memorabilia', 'funny', 'minigame', 'alchemy'}
ERAS = [(2003, '1993-2002'), (2010, '2003-2009'), (2015, '2010-2014'), (2020, '2015-2019'), (9999, '2020-2026')]


# The corpus scope (2026-11-20, the owner's rule): Scryfall's `game:paper (legal:vintage OR
# restricted:vintage)`. Until then it was `legal:commander OR restricted:vintage` (32,659 cards;
# the K8 analysis and its documents use that scope). `game:paper` holds when any printing is a
# paper one: an Oracle record's own `games` describe one printing only.
SCOPE = 'game:paper (legal:vintage OR restricted:vintage)'


def paper_ids(fetch=True):
    """Oracle ids with at least one paper printing (Scryfall's `game:paper`); `fetch=False`: from the cached
    printings, with no request."""
    return {oracle_id(p) for p in scryfall_bulk.records('default_cards', fetch) if 'paper' in (p.get('games') or [])}


def in_scope(c, paper):
    """`game:paper (legal:vintage OR restricted:vintage)`; `paper` is `paper_ids()`."""
    leg = c.get('legalities') or {}
    return oracle_id(c) in paper and leg.get('vintage') in ('legal', 'restricted')


def oracle_id(c):
    return c.get('oracle_id') or (c.get('card_faces') or [{}])[0].get('oracle_id')


def era(date):
    y = int(date[:4]) if date else 9998
    return next(name for limit, name in ERAS if y < limit)


# Scryfall keyword names that are variants of a CR keyword (702.14 landwalk, 702.29 cycling, …).
VARIANTS = [(r'.+cycling$', 'cycling'), (r'.+walk$', 'landwalk'), (r'^partner with$|^choose a background$|'
             r"^doctor's companion$", 'partner'), (r'^megamorph$', 'morph'), (r'^multikicker$', 'kicker'),
            (r'^(?:daybound|nightbound)$', 'daybound and nightbound'), (r'^hexproof from$', 'hexproof'),
            (r'^commander ninjutsu$', 'ninjutsu')]
LAYOUT_WORDS = {'prepared': 'prepare'}  # designations that belong to a layout (723.3)
TOKEN_WORDS = {'role token'}  # Roles (111.10j-r) as Scryfall names them


def keyword_classes():
    """Keyword name (lower case) -> 702, 701, word or token, from the Comprehensive Rules."""
    cr = open(os.path.join(ROOT, 'docs/cr/cr.txt'), encoding='utf-8').read().replace('\u2019', "'")
    out = {}
    for rule in ('702', '701'):
        for title in re.findall(rf'^{rule}\.\d+\. (.+)$', cr, re.M):
            title = title.strip().lower()
            out.setdefault(title, rule)
            for part in title.split(' and '):
                out.setdefault(part, rule)
    words = re.search(r'The ability words are (.+?)\.\n', cr).group(1)
    for w in re.split(r',\s*(?:and\s+)?|\s+and\s+', words):
        out.setdefault(re.sub(r' \d+$', '', w.strip().lower()), 'word')
    for t in re.findall(r'^111\.10[a-z] An? (.+?) token is', cr, re.M):
        out.setdefault(t.lower(), 'token')
        out.setdefault(t.lower() + ' token', 'token')
    return out


def keyword(name, classes):
    """{name, rule, class} for one of Scryfall's keyword names."""
    k = name.lower().replace('\u2019', "'")
    if k in TOKEN_WORDS:
        return {'name': k, 'rule': k, 'class': 'token'}
    if k in LAYOUT_WORDS:
        return {'name': k, 'rule': LAYOUT_WORDS[k], 'class': 'layout'}
    rule = next((r for rx, r in VARIANTS if re.match(rx, k)), k)
    return {'name': k, 'rule': rule, 'class': classes.get(rule, 'flavor')}


def ours():
    """Oracle ids we play: a converted .card file, or a vanilla or basic card in cards/raw."""
    have = set()
    for f in glob.glob(os.path.join(ROOT, 'cards/oracle/**/*.card'), recursive=True):
        have.add(os.path.basename(f).split('--')[1][:-5])
    for f in glob.glob(os.path.join(ROOT, 'cards/raw/**/*.txt'), recursive=True):
        t = open(f, encoding='utf-8').read()
        if 'oracle_text: (none)' in t or re.search(r'oracle_text:\n  \(\{T\}: Add \{[WUBRG]\}\.\)\n', t):
            have.add(os.path.basename(f).split('--')[1][:-4])
    return have


def faces(c):
    if c.get('card_faces') and not c.get('oracle_text'):
        return [{'name': f.get('name', c['name']), 'type_line': f.get('type_line', ''),
                 'mana_cost': f.get('mana_cost', ''), 'oracle_text': f.get('oracle_text', '')}
                for f in c['card_faces']]
    return [{'name': c['name'], 'type_line': c.get('type_line', ''), 'mana_cost': c.get('mana_cost', ''),
             'oracle_text': c.get('oracle_text', '')}]


def build():
    kw_class = keyword_classes()
    mine = ours()
    paper = paper_ids()
    cards = {}
    for c in scryfall_bulk.records('oracle_cards'):
        if not in_scope(c, paper):
            continue
        oid = oracle_id(c)
        cards[oid] = {
            'id': oid, 'name': c['name'], 'layout': c.get('layout'), 'type_line': c.get('type_line', ''),
            'mana_cost': c.get('mana_cost') or (c.get('card_faces') or [{}])[0].get('mana_cost', ''),
            'faces': faces(c),
            'keywords': [keyword(k, kw_class) for k in c.get('keywords') or []],
            'first': None, 'era': None, 'edhrec_rank': c.get('edhrec_rank'), 'sets': [], 'ours': oid in mine,
        }
    printings = collections.defaultdict(list)
    for p in scryfall_bulk.records('default_cards'):
        oid = oracle_id(p)
        card = cards.get(oid)
        if card is None:
            continue
        if p['set'] not in card['sets']:
            card['sets'].append(p['set'])
        printings[p['set']].append((p.get('collector_number', ''), oid, card['name']))
        if p.get('digital') or p.get('set_type') in NOT_FIRST:
            continue
        key = {'date': p['released_at'], 'set': p['set'], 'set_type': p.get('set_type')}
        if card['first'] is None or key['date'] < card['first']['date']:
            card['first'] = key
    for card in cards.values():
        card['era'] = era(card['first']['date'] if card['first'] else None)

    os.makedirs(os.path.join(OUT, 'sets'), exist_ok=True)
    with open(STORE, 'w', encoding='utf-8') as f:
        for card in sorted(cards.values(), key=lambda c: c['name']):
            f.write(json.dumps(card, ensure_ascii=False) + '\n')
    for old in glob.glob(os.path.join(OUT, 'sets/*.tsv')):
        os.remove(old)
    for s, rows in printings.items():
        def num(r):
            m = re.match(r'(\d+)(.*)', r[0])
            return (int(m.group(1)), m.group(2)) if m else (10 ** 9, r[0])
        seen, lines = set(), ['# collector_number\toracle_id\tname']
        for r in sorted(rows, key=num):
            if r[1] not in seen:
                seen.add(r[1])
                lines.append('\t'.join(r))
        open(os.path.join(OUT, f'sets/{s}.tsv'), 'w', encoding='utf-8').write('\n'.join(lines) + '\n')
    n_ours = sum(c['ours'] for c in cards.values())
    print(f'{len(cards)} cards ({n_ours} ours), {len(printings)} sets -> {OUT}', file=sys.stderr)


def load():
    """The store's cards, building it first if it's missing. `ours` is recomputed from cards/ at
    load time: the cards we play change between rebuilds of the store (which fetch Scryfall)."""
    if not os.path.exists(STORE):
        build()
    mine = ours()
    with open(STORE, encoding='utf-8') as f:
        cards = [json.loads(line) for line in f if line.strip()]
    for c in cards:
        c['ours'] = c['id'] in mine
    return cards


if __name__ == '__main__':
    build()
