#!/usr/bin/env python3
"""K8 T3, the gap registry: every construct a card is waiting for, under one stable id.
(standard library only; docs/archive/plans/k8-corpus-analysis.md §5)

    scripts/gaps.py sync              update cards/gaps.tsv: certain gaps from the corpus store,
                                      corpus counts for every pattern; hand columns are kept
    scripts/gaps.py list [KIND]       the registry, open gaps first, by corpus count
    scripts/gaps.py rank [N]          open gaps by the cards each alone blocks (sole), then all
    scripts/gaps.py loose             open prose rows whose pattern matches a card we play: they
                                      classify nothing until repaired
    scripts/gaps.py show ID           one gap: its row and up to 20 matching cards
    scripts/gaps.py register FILE     record blocked cards from a conversion report: FILE has
                                      lines `CARD NAME<TAB>GAP_ID<TAB>CR RULES<TAB>SENTENCE`
                                      (GAP_ID an existing id, or NEW:kind/name for a new row);
                                      each card's oracle id joins the row's `blocked` column.
                                      Edits rows in place; other rows and columns are untouched
    scripts/gaps.py merge             add the new gaps of the probe and census reports
                                      (cards/probe/reports, cards/census/reports)
                                      under their canonical ids (cards/gap-aliases.tsv), then sync

cards/gaps.tsv, one row per gap:

  id          stable: `layout/NAME`, `keyword/NAME`, `cost/SYMBOL`, `type/NAME` (certain gaps,
              generated), `prose/NAME`
              (curated), `quarantine/NAME` (docs/corpus/problematic-cards.md)
  status      open | built | quarantine
  rule        the CR rule(s)
  cost        prelude | ir-form | kernel | card-model, or empty until classed (plan M3)
  cards       corpus cards with it: certain gaps exactly (scripts/certain-gaps.py), prose gaps by
              their pattern
  sole        open rows: cards for which it's the only known gap (certain, named by a
              conversion attempt, or matched by a clean pattern: `card_gaps`)
  blocked     oracle ids of cards known to be blocked by it (a conversion attempt said so)
  pattern     prose gaps: a case-insensitive regex over Oracle text (all faces) naming its template
  description what's missing, in rules terms

Certain rows are rewritten by `sync` (a certain gap that is no longer one becomes `built`); for
other rows only `cards` is recomputed. Agents name gaps by id; a new prose gap is a new row
with a pattern, and the coordinator merges duplicates.
"""
import importlib.util, os, re, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import corpus  # noqa: E402

ROOT = corpus.ROOT
REGISTRY = os.path.join(ROOT, 'cards/gaps.tsv')
COLUMNS = ['id', 'status', 'rule', 'cost', 'cards', 'sole', 'blocked', 'pattern', 'description']
HEADER = '# ' + '\t'.join(COLUMNS) + '  (scripts/gaps.py; docs/archive/plans/k8-corpus-analysis.md)'

_spec = importlib.util.spec_from_file_location('certain_gaps', os.path.join(ROOT, 'scripts/certain-gaps.py'))
certain_gaps = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(certain_gaps)

# The open gaps of K7's set gap files, under registry ids (seeded once, 2026-11-19).
SEED_IDS = {
    'Distant Memories': 'prose/any-opponent-may',
    'Mitotic Manipulation': 'prose/same-name-as-any-of',
    'Knowledge Pool': 'prose/cast-from-among-linked',
    'Karn Liberated': 'quarantine/restart-the-game',
    "Apostle's Blessing": 'prose/choose-color-or-card-type',
    'Cathedral Membrane': 'prose/creatures-it-blocked',
    'Phyrexian Unlife': 'prose/no-loss-at-zero-life',
    'Jin-Gitaxias, Core Augur': 'prose/maximum-hand-size',
    'Psychic Surgery': 'prose/shuffle-trigger',
    'Bludgeon Brawl': 'quarantine/granted-equip',
    'Vorinclex, Voice of Hunger': 'prose/tapped-for-mana-trigger',
    'Caged Sun': 'prose/mana-added-trigger',
    'Hex Parasite': 'prose/remove-counters-of-any-kind',
    'Omen Machine': 'prose/cant-draw',
}


# Rules for seeded gaps whose description names none (checked with `cargo cr`).
SEED_RULES = {'quarantine/restart-the-game': '728', 'quarantine/granted-equip': '301.5',
              'prose/choose-color-or-card-type': '702.16'}


ALIASES = os.path.join(ROOT, 'cards/gap-aliases.tsv')


def gap_key(g):
    """A reported gap as one token: its id, or a new gap's proposed id (else its description)."""
    if g.get('id') != 'NEW':
        return g.get('id', '')
    return re.sub(r'[^a-z0-9/]+', '-', (g.get('proposed_id') or g.get('construct', '?')).lower())[:60]


def aliases():
    """alias -> canonical id: the recorded merge decisions."""
    if not os.path.exists(ALIASES):
        return {}
    out = {}
    for line in open(ALIASES, encoding='utf-8'):
        if line.strip() and not line.startswith('#'):
            f = line.rstrip('\n').split('\t')
            out[f[0]] = f[1]
    return out


def canonical(g, al=None):
    """The registry id a reported gap stands for."""
    k = gap_key(g)
    return (al if al is not None else aliases()).get(k, k)


def merge():
    """New gaps from the probe's and the census's reports, under their canonical ids; then `sync`
    (counts)."""
    import json, glob
    rows, al = read(), aliases()
    reports = glob.glob(os.path.join(ROOT, 'cards/probe/reports/*.json'))
    reports += glob.glob(os.path.join(ROOT, 'cards/census/reports/*.json'))
    for path in sorted(reports):
        dup = path.endswith('-dup.json')
        for c in json.load(open(path, encoding='utf-8')).get('cards', []):
            for g in c.get('gaps', []):
                gid = canonical(g, al)
                if gid.split('/')[0] in ('layout', 'keyword', 'cost', 'type') and gid not in rows:
                    continue  # a certain gap: its row comes from sync
                r = rows.setdefault(gid, {k: '' for k in COLUMNS})
                if not r['id']:
                    r.update(id=gid, status='open')
                r['rule'] = r['rule'] or str(g.get('rule', ''))
                r['pattern'] = r['pattern'] or g.get('pattern', '')
                r['description'] = r['description'] or g.get('construct', '')
                if not dup:
                    blocked = set(filter(None, r['blocked'].split(',')))
                    r['blocked'] = ','.join(sorted(blocked | {c.get('oracle_id', '')}))
    write(rows)
    sync()


def read():
    if not os.path.exists(REGISTRY):
        return {}
    rows = {}
    for line in open(REGISTRY, encoding='utf-8'):
        if line.startswith('#') or not line.strip():
            continue
        f = line.rstrip('\n').split('\t')
        # (A row with a lost tab would be read one column off and written back so: gap round 7.)
        if len(f) != len(COLUMNS):
            sys.exit(f'{REGISTRY}: {f[0]}: {len(f)} columns, {len(COLUMNS)} expected (a lost tab?)')
        rows[f[0]] = dict(zip(COLUMNS, f))
    return rows


def write(rows):
    order = {'open': 0, 'quarantine': 1, 'built': 2}
    kind = {'layout': 0, 'keyword': 1, 'prose': 2, 'quarantine': 3}

    def key(r):
        return (order.get(r['status'], 9), kind.get(r['id'].split('/')[0], 9), -int(r['cards'] or 0), r['id'])
    with open(REGISTRY, 'w', encoding='utf-8') as f:
        f.write(HEADER + '\n')
        for r in sorted(rows.values(), key=key):
            f.write('\t'.join(str(r.get(c, '')) for c in COLUMNS) + '\n')


def seed(rows):
    """Rows for the open gaps recorded in cards/sets/*-gaps.tsv, the first time."""
    import glob
    for path in sorted(glob.glob(os.path.join(ROOT, 'cards/sets/*-gaps.tsv'))):
        for line in open(path, encoding='utf-8'):
            if line.startswith('#') or not line.strip():
                continue
            f = line.rstrip('\n').split('\t') + [''] * 6
            oid, name, desc, pattern = f[0], f[1], f[2], f[3]
            gid = SEED_IDS.get(name)
            if gid is None:
                print(f'no registry id for {name} ({os.path.basename(path)}); add one to SEED_IDS', file=sys.stderr)
                continue
            r = rows.setdefault(gid, {c: '' for c in COLUMNS})
            r['id'] = gid
            r['status'] = r['status'] or ('quarantine' if gid.startswith('quarantine/') else 'open')
            r['rule'] = r['rule'] or SEED_RULES.get(gid) or ', '.join(re.findall(r'\b\d{3}(?:\.\d+[a-z]?)?\b', desc))
            r['pattern'] = r['pattern'] or pattern
            r['description'] = r['description'] or desc
            blocked = set(filter(None, r['blocked'].split(',')))
            r['blocked'] = ','.join(sorted(blocked | {oid}))


def oracle_text(card):
    return '\n'.join(f['oracle_text'] for f in card['faces'])


CERTAIN_KINDS = ('layout', 'keyword', 'cost', 'type')


def pattern_classifiers(rows, cards):
    """The open prose rows whose pattern classifies cards: a card matching it is blocked by it
    without a conversion attempt. A pattern that matches a card we play is too loose, or the
    construct is partly built, so it classifies nothing until it is repaired: those rows are
    returned apart, with the cards we play that match. (Mechanical classification, 2026-11-23.)"""
    clean, loose = {}, {}
    ours = [oracle_text(c) for c in cards if c['ours']]
    names = [c['name'] for c in cards if c['ours']]
    for r in rows.values():
        if r['status'] != 'open' or not r['pattern'] or r['id'].split('/')[0] in CERTAIN_KINDS:
            continue
        rx = re.compile(r['pattern'], re.I)
        hits = [n for n, t in zip(names, ours) if rx.search(t)]
        if hits:
            loose[r['id']] = hits
        else:
            clean[r['id']] = rx
    return clean, loose


def card_gaps(rows, cards, have=None):
    """Every card we don't play, with its known gaps: certain gaps (card data), the open rows a
    conversion attempt named it in (`blocked`), and the clean pattern rows its text matches.
    Quarantined cards are left out. {oracle id: set of row ids}; an empty set: not classified."""
    if have is None:
        have = certain_gaps.defined_keywords(cards)
    clean, _ = pattern_classifiers(rows, cards)
    named, quarantined = {}, set()
    for r in rows.values():
        for i in filter(None, r['blocked'].split(',')):
            if r['status'] == 'open':
                named.setdefault(i, set()).add(r['id'])
            elif r['status'] == 'quarantine':
                quarantined.add(i)
    out = {}
    for c in cards:
        if c['ours'] or c['id'] in quarantined:
            continue
        gs = {f'{k}/{n}' for k, n in certain_gaps.gaps_of(c, have)} | named.get(c['id'], set())
        text = oracle_text(c)
        gs |= {i for i, rx in clean.items() if rx.search(text)}
        out[c['id']] = gs
    return out


def sync():
    rows = read()
    if not rows:
        seed(rows)
    cards = corpus.load()
    have = certain_gaps.defined_keywords(cards)
    rest = [c for c in cards if not c['ours']]
    count, sole = {}, {}
    for c in rest:
        gs = certain_gaps.gaps_of(c, have)
        for g in gs:
            gid = f'{g[0]}/{g[1]}'
            count[gid] = count.get(gid, 0) + 1
            if len(gs) == 1:
                sole[gid] = sole.get(gid, 0) + 1
    for gid, n in count.items():
        r = rows.setdefault(gid, {c: '' for c in COLUMNS})
        kind, name = gid.split('/', 1)
        r.update(id=gid, cards=n, sole=sole.get(gid, 0))
        if r['status'] in ('', 'built'):
            r['status'] = 'open'
        if kind == 'layout':
            r['cost'] = r['cost'] or 'card-model'
            r['description'] = r['description'] or f'the {name} layout (card model)'
        elif kind == 'cost':
            r['description'] = r['description'] or f'the {{{name}}} symbol in costs (mana cost parser)'
        elif kind == 'type':
            r['description'] = r['description'] or f'the {name} card type (capability gate)'
        else:
            r['description'] = r['description'] or f'the {name} keyword'
        if not r['rule']:
            r['rule'] = rule_of(name, kind)
    for gid in list(rows):
        kind, name = gid.split('/', 1)
        if kind not in ('layout', 'keyword', 'cost', 'type') or gid in count:
            continue
        # No card has it any more: built if the language has it now. Otherwise the row is kept as
        # it is: a curated row of a certain kind (`cost/discard-hand`, `keyword/kicker-two-costs`)
        # isn't found from card data, and its status and counts are set by hand.
        if name in have or name in certain_gaps.modelled_layouts():
            rows[gid].update(status='built', cards=0, sole=0)
    # `sole`, every open row: the cards for which it is the only known gap (card_gaps).
    sole = {}
    for gs in card_gaps(rows, cards, have).values():
        if len(gs) == 1:
            g = next(iter(gs))
            sole[g] = sole.get(g, 0) + 1
    for r in rows.values():
        if r['status'] == 'open':
            r['sole'] = sole.get(r['id'], 0)
    texts = [oracle_text(c) for c in cards]
    # Prose gaps are counted by their pattern; a certain gap keeps its exact count (a pattern a
    # merge brought along is kept, but doesn't replace the count).
    for r in rows.values():
        if r['pattern'] and r['id'].split('/')[0] not in ('layout', 'keyword', 'cost', 'type'):
            rx = re.compile(r['pattern'], re.I)
            r['cards'] = sum(1 for t in texts if rx.search(t))
    write(rows)
    n_open = sum(1 for r in rows.values() if r['status'] == 'open')
    print(f'{len(rows)} gaps ({n_open} open) -> {os.path.relpath(REGISTRY, ROOT)}', file=sys.stderr)


_CR = None


def rule_of(name, kind):
    """The CR rule that defines a keyword (702.x, 701.x) or a layout's rules section."""
    global _CR
    if _CR is None:
        _CR = open(os.path.join(ROOT, 'docs/cr/cr.txt'), encoding='utf-8').read()
    if kind == 'cost':
        return {'hybrid': '107.4e', 'colorless': '107.4c', 'snow': '107.4h', 'energy': '107.14'}.get(name, '107.4')
    if kind == 'type':
        return {'kindred': '308', 'battle': '310'}.get(name, '')
    if kind == 'keyword':
        m = re.search(rf'^(70[12]\.\d+)\. (?:[^\n]* and )?{re.escape(name)}(?: and [^\n]*)?$', _CR, re.M | re.I)
        return m.group(1) if m else ''
    if name == 'mutate':
        return re.search(r'^(702\.\d+)\. Mutate$', _CR, re.M).group(1)
    title = {'adventure': 'Adventurer', 'modal_dfc': 'Double-Faced', 'prepare': 'Preparation'}.get(name, name.title())
    m = re.search(rf'^(7\d\d)\. {re.escape(title)} Cards$', _CR, re.M)
    return m.group(1) if m else ''


def oracle_ids_by_name():
    """Card name (each face's too, and "A // B") -> oracle id, from cards/raw."""
    out = {}
    for f in os.listdir(os.path.join(ROOT, 'cards/raw')):
        if not f.endswith('.txt'):
            continue
        oid = f[:-4].rsplit('--', 1)[-1]
        for line in open(os.path.join(ROOT, 'cards/raw', f), encoding='utf-8'):
            m = re.match(r'(?:name|face \d+):\s*(.+)$', line.strip())
            if m:
                n = m.group(1).strip()
                out.setdefault(n.lower(), oid)
                for part in n.split(' // '):
                    out.setdefault(part.lower(), oid)
    return out


def register(path):
    """Record blocked cards on their gap rows, editing cards/gaps.tsv in place."""
    ids = oracle_ids_by_name()
    lines = open(REGISTRY, encoding='utf-8').read().rstrip('\n').split('\n')
    index = {l.split('\t', 1)[0]: i for i, l in enumerate(lines) if not l.startswith('#')}
    added, new_rows, unknown = 0, [], []
    for raw in open(path, encoding='utf-8'):
        f = raw.rstrip('\n').split('\t')
        if len(f) < 2 or raw.startswith('#') or not f[0].strip():
            continue
        card, gid = f[0].strip(), f[1].strip()
        rule = f[2].strip() if len(f) > 2 else ''
        sentence = f[3].strip() if len(f) > 3 else ''
        oid = ids.get(card.lower())
        if oid is None:
            unknown.append(card)
            continue
        if gid.startswith('NEW:'):
            gid = gid[4:]
        if gid not in index:
            row = dict.fromkeys(COLUMNS, '')
            row.update(id=gid, status='open', rule=rule, description=sentence[:200])
            lines.append('\t'.join(row[c] for c in COLUMNS))
            index[gid] = len(lines) - 1
            new_rows.append(gid)
        cols = lines[index[gid]].split('\t')
        cols += [''] * (len(COLUMNS) - len(cols))
        blocked = [b for b in cols[COLUMNS.index('blocked')].split(',') if b]
        if oid not in blocked:
            blocked.append(oid)
            added += 1
        cols[COLUMNS.index('blocked')] = ','.join(blocked)
        # A row without a pattern counts the cards known to be blocked by it.
        if not cols[COLUMNS.index('pattern')] and not cols[COLUMNS.index('cards')].strip('0') or gid in new_rows:
            cols[COLUMNS.index('cards')] = str(len(blocked))
        lines[index[gid]] = '\t'.join(cols)
    open(REGISTRY, 'w', encoding='utf-8').write('\n'.join(lines) + '\n')
    print(f'{added} blocked cards recorded; {len(new_rows)} new rows: {", ".join(new_rows)}')
    if unknown:
        print('not found in cards/raw: ' + ', '.join(unknown))


def main():
    args = sys.argv[1:]
    # Bare `gaps.py` used to run sync; it rewrites the registry, so it must be asked for by name.
    if not args:
        sys.exit(__doc__)
    if args[0] == 'sync':
        sync()
    elif args[0] == 'register':
        register(args[1])
    elif args[0] == 'merge':
        merge()
    elif args[0] == 'list':
        kind = args[1] if len(args) > 1 else None
        for r in sorted(read().values(), key=lambda r: (r['status'] != 'open', -int(r['cards'] or 0))):
            if kind is None or r['id'].startswith(kind + '/'):
                print(f'{r["status"]:10} {r["cards"]:>5} {r["sole"]:>5}  {r["id"]:40} {r["rule"]:10} {r["description"][:70]}')
    elif args[0] == 'rank':
        n = int(args[1]) if len(args) > 1 else 40
        rows = [r for r in read().values() if r['status'] == 'open']
        for r in sorted(rows, key=lambda r: (-int(r['sole'] or 0), -int(r['cards'] or 0)))[:n]:
            print(f'{r["sole"]:>5} {r["cards"]:>5}  {r["id"]:45} {r["rule"]:12} {r["description"][:60]}')
    elif args[0] == 'loose':
        _, loose = pattern_classifiers(read(), corpus.load())
        for i, hits in sorted(loose.items(), key=lambda x: -len(x[1])):
            print(f'{len(hits):>4}  {i:50} {", ".join(hits[:4])}{" …" if len(hits) > 4 else ""}')
    elif args[0] == 'show':
        r = read().get(args[1])
        if r is None:
            sys.exit(f'no gap {args[1]}')
        for c in COLUMNS:
            print(f'{c:12} {r[c]}')
        if r['pattern']:
            rx = re.compile(r['pattern'], re.I)
            hits = [c['name'] for c in corpus.load() if rx.search(oracle_text(c))]
            print(f'{"matches":12} {", ".join(hits[:20])}{" …" if len(hits) > 20 else ""}')
    else:
        sys.exit(__doc__)


if __name__ == '__main__':
    main()
