#!/usr/bin/env python3
"""K8, certain gaps: what blocks a card for sure, read from Scryfall's structured fields, ranked.
(standard library only; docs/archive/plans/k8-corpus-analysis.md §1, §2)

    scripts/certain-gaps.py [--top N]

A card has a certain gap when
  - its layout is one we don't model (we model `normal`, `transform`, `saga`, `adventure`, `modal_dfc` and `split`, not Rooms), or
  - a mana symbol in its mana cost, or in an activation cost in its text, is one the parser
    rejects (`ManaCost::parse` takes {W}{U}{B}{R}{G}, numbers, {X} and Phyrexian {W/P}…{G/P}):
    `cost/hybrid` (107.4e), `cost/colorless` ({C}, 107.4c), `cost/snow` ({S}, 107.4h), or
  - its type line has a card type the capability gate rejects: `type/kindred` (308),
    `type/battle` (310), or
  - it carries a keyword ability (CR 702) or keyword action (701) the language doesn't have: no
    prelude `defkeyword`, not intrinsic (crates/tcg-lang/src/compile/mod.rs), and on no card we
    play. Ability words, flavor words and predefined tokens have no rules of their own and are
    left to the probe (they're prose).

Reads the corpus store (scripts/corpus.py). Writes target/corpus/certain-gaps.tsv (one row per
gap: kind, name, cards, sole: cards for which it's the only certain gap, cards per era) and
target/corpus/certain-gaps.md (the summary and the ranking).
"""
import collections, os, re, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import corpus  # noqa: E402

# 'saga': single-faced; its chapters are a construct (715, M1 2026-11-20), read ahead stays a keyword gap.
MODELLED_LAYOUTS = {'normal', 'transform', 'saga', 'adventure', 'modal_dfc', 'split'}
# A layout's own keyword is part of the layout's construct, not a gap of its own.
LAYOUT_KEYWORDS = {'mutate': {'mutate'}, 'leveler': {'level up'}, 'prototype': {'prototype'},
                   'case': {'solved'}, 'meld': {'meld'}}
INTRINSIC = {'first strike', 'double strike', 'trample', 'deathtouch', 'lifelink', 'haste', 'infect',
             'wither', 'vigilance', 'flash'}


def registry_status():
    """`cards/gaps.tsv`'s status of each row id. Statuses of certain rows are set by hand when a
    construct is built; they overrule what the corpus suggests (2026-11-23)."""
    out = {}
    path = os.path.join(corpus.ROOT, 'cards/gaps.tsv')
    if os.path.exists(path):
        for line in open(path, encoding='utf-8'):
            if line.startswith('#') or not line.strip():
                continue
            f = line.rstrip('\n').split('\t')
            out[f[0]] = f[1] if len(f) > 1 else ''
    return out


def modelled_layouts():
    """The base layouts, and every layout whose registry row is `built` (room, prepare, …)."""
    return MODELLED_LAYOUTS | {i.split('/', 1)[1] for i, s in registry_status().items()
                               if i.startswith('layout/') and s == 'built'}


def defined_keywords(cards):
    """CR keyword rules the language has: prelude, intrinsic, or carried by a card we play.
    A keyword its registry row says is `open` is not had, though a card we play carries it: such a
    card writes the keyword's abilities out (Blastoderm's fading, Conclave Sledge-Captain's backup)."""
    prelude = open(os.path.join(corpus.ROOT, 'cards/prelude.card'), encoding='utf-8').read()
    # Keywords (defkeyword) and keyword actions (defverb: explore, amass, goad, 701).
    have = {k.replace('-', ' ') for k in re.findall(r'\(def(?:keyword|verb) ([a-z-]+)', prelude)} | INTRINSIC
    status = registry_status()
    have |= {k['rule'] for c in cards if c['ours'] for k in c['keywords']
             if status.get('keyword/' + k['rule']) != 'open'}
    # A keyword whose row is built is had, before any card carries it (exert: a cost part and a
    # mod, no defkeyword).
    have |= {i.split('/', 1)[1] for i, s in status.items() if i.startswith('keyword/') and s == 'built'}
    # A landwalk keyword in the prelude defines landwalk for the corpus's other land types only
    # as far as the prelude goes; keep the variant names it has.
    return have


# What the mana cost parser takes, and {T} (the tap symbol, a cost part). The untap symbol {Q}
# is not a cost part the language has (107.6; found by probe batch h2-04).
PARSED = {'W', 'U', 'B', 'R', 'G', 'X', 'W/P', 'U/P', 'B/P', 'R/P', 'G/P', 'T'}
# 107.4e hybrid (M1, 2026-11-20): two-color pairs in either order, and {2/c}.
PARSED |= {f'{a}/{b}' for a in 'WUBRG' for b in 'WUBRG' if a != b} | {f'2/{c}' for c in 'WUBRG'}


def symbol_gap(sym):
    if sym in PARSED or sym.isdigit():
        return None
    if '/' in sym:
        return 'hybrid'
    return {'C': 'colorless', 'S': 'snow', 'E': 'energy', 'Q': 'untap'}.get(sym, sym.lower())


_LAYOUTS = None
_BUILT = None


def gaps_of(card, have):
    global _LAYOUTS, _BUILT
    if _LAYOUTS is None:
        _LAYOUTS = modelled_layouts()
        _BUILT = {i for i, s in registry_status().items() if s == 'built'}
    out = []
    if card['layout'] not in _LAYOUTS:
        out.append(('layout', card['layout']))
    # 709.5: Rooms share the split layout; a gap until the room layout's row is built.
    elif card['layout'] == 'split' and 'room' not in _LAYOUTS and re.search(r'\bRoom\b', card.get('type_line', '')):
        out.append(('layout', 'room'))
    # 721: Scryfall files Omen cards under the adventure layout (batch 10 drew four as gap-free).
    elif card['layout'] == 'adventure' and 'omen' not in _LAYOUTS and any(
            re.search(r'\bOmen\b', t) for t in [card.get('type_line') or ''] + [
                f.get('type_line') or '' for f in card.get('faces', [])]):
        out.append(('layout', 'omen'))
    costs = [card.get('mana_cost') or ''] + [f.get('mana_cost') or '' for f in card.get('faces', [])]
    for f in card.get('faces', []):
        for line in (f.get('oracle_text') or '').split('\n'):
            if ':' in line:
                costs.append(line.split(':', 1)[0])
    built = _BUILT
    for c in costs:
        for sym in re.findall(r'\{([^}]+)\}', c):
            g = symbol_gap(sym)
            if g and ('cost', g) not in out and f'cost/{g}' not in built:
                out.append(('cost', g))
    for t, name in (('Battle', 'battle'),):
        if re.search(rf'\b{t}\b', card.get('type_line', '')) and ('type', name) not in out:
            out.append(('type', name))
    own = LAYOUT_KEYWORDS.get(card['layout'], set())
    text = ' '.join((f.get('oracle_text') or '') for f in card.get('faces', []))
    for k in card['keywords']:
        if k['rule'] in own:
            continue
        # 702.124: Scryfall files every partner variant under "partner"; "partner with [name]"
        # and "partner—[text]" aren't built (partner, choose a Background, Doctor's companion are).
        if k['name'] == 'partner with' and 'partner with' not in have:
            if ('keyword', 'partner with') not in out:
                out.append(('keyword', 'partner with'))
            continue
        # 702.124i: the four "partner—[text]" variants are prelude keywords; any other is a gap.
        m = re.search(r'\bPartner—([A-Za-z& ]+)', text)
        if k['name'] == 'partner' and m:
            variant = 'partner ' + m.group(1).strip().lower().replace(' & ', ' and ')
            if variant.replace(' ', '-') not in {v.replace(' ', '-') for v in have} and variant not in have:
                if ('keyword', 'partner—' + m.group(1).strip().lower()) not in out:
                    out.append(('keyword', 'partner—' + m.group(1).strip().lower()))
            continue
        if k['class'] in ('702', '701') and k['rule'] not in have and k['name'] not in have:
            g = ('keyword', k['rule'])
            if g not in out:
                out.append(g)
    return out


def main():
    top = int(sys.argv[sys.argv.index('--top') + 1]) if '--top' in sys.argv else 60
    cards = corpus.load()
    have = defined_keywords(cards)
    rest = [c for c in cards if not c['ours']]
    eras = [name for _, name in corpus.ERAS]
    count, sole = collections.Counter(), collections.Counter()
    by_era = collections.defaultdict(collections.Counter)
    blocked = collections.Counter()
    per_era = collections.Counter(c['era'] for c in rest)
    for c in rest:
        gs = gaps_of(c, have)
        if gs:
            blocked[c['era']] += 1
        for g in gs:
            count[g] += 1
            by_era[g][c['era']] += 1
        if len(gs) == 1:
            sole[gs[0]] += 1

    ranked = sorted(count, key=lambda g: (-sole[g], -count[g], g))
    out = os.path.join(corpus.OUT, 'certain-gaps.tsv')
    with open(out, 'w', encoding='utf-8') as f:
        f.write('# kind\tname\tcards\tsole\t' + '\t'.join(eras) + '\n')
        for g in ranked:
            f.write(f'{g[0]}\t{g[1]}\t{count[g]}\t{sole[g]}\t' + '\t'.join(str(by_era[g][e]) for e in eras) + '\n')

    total_blocked = sum(blocked.values())
    occ = sum(count.values())
    md = ['# Certain gaps\n',
          f'Generated by `scripts/certain-gaps.py` from the corpus store. Of the {len(rest)} cards we don\'t play, '
          f'**{total_blocked} ({100 * total_blocked / len(rest):.0f}%)** have a certain gap: an unmodelled layout, or a '
          f'keyword ability or action (CR 702, 701) the language doesn\'t have. {len(count)} distinct gaps; '
          f'{sum(1 for v in count.values() if v >= 10)} on ten or more cards, {sum(1 for v in count.values() if v == 1)} on one.\n',
          '| Era | Cards | With a certain gap |', '|---|---:|---:|']
    for e in eras:
        md.append(f'| {e} | {per_era[e]} | {blocked[e]} ({100 * blocked[e] / max(per_era[e], 1):.0f}%) |')
    acc, marks = 0, []
    for i, g in enumerate(sorted(count, key=lambda g: -count[g])):
        acc += count[g]
        if i + 1 in (10, 25, 50, 100):
            marks.append(f'top {i + 1}: {100 * acc / occ:.0f}%')
    md.append(f'\nShare of all certain-gap occurrences covered by the most common gaps: {", ".join(marks)}.\n')
    md.append('Ranked by **sole**: the cards for which the gap is the only certain gap, so building it is the last '
              'certain step for them (they may still have prose gaps; the probe measures how often).\n')
    md.append('| # | Kind | Gap | Cards | Sole | ' + ' | '.join(eras) + ' |')
    md.append('|---:|---|---|---:|---:|' + '---:|' * len(eras))
    for i, g in enumerate(ranked[:top], 1):
        md.append(f'| {i} | {g[0]} | {g[1]} | {count[g]} | {sole[g]} | ' + ' | '.join(str(by_era[g][e]) for e in eras) + ' |')
    open(os.path.join(corpus.OUT, 'certain-gaps.md'), 'w', encoding='utf-8').write('\n'.join(md) + '\n')
    print(f'{total_blocked} of {len(rest)} cards have a certain gap; {len(count)} gaps -> {out}', file=sys.stderr)


if __name__ == '__main__':
    main()
