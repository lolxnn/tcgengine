"""Measurement 7: reference phenomena and the forms that resolve them. Measurement 8: the template drafter's record."""
import collections, json, os, random, re

import data, text as T

# Phenomena, as patterns over an ability with ~ for itself, reminder text gone. A rough classifier: an ability may be in
# several classes.
REFS = [
    ('back-reference to an object (it, that creature, them)',
     r'\b(?:it|its|them|those|that (?:creature|card|permanent|spell|land|artifact|token|planeswalker|enchantment|object))\b'),
    ('back-reference to a player (they, that player)', r'\b(?:that player|their|they)\b'),
    ('"this way"', r'\bthis way\b'),
    ('earlier choice (chosen, the other)', r'\b(?:chosen|the other|the rest|the named)\b'),
    ('value of an earlier step (that much, that many, equal to)', r'\bthat (?:much|many)\b|\bequal to\b|\bwhere X is\b'),
    ('outcome of an earlier step (if you do, when you do)', r'\b(?:if|when) (?:you|they|that player) (?:do|does|don\'t|doesn\'t|can\'t)\b'),
    ('delayed trigger (next end step, when … this turn)',
     r'\bat the beginning of (?:the|your|that player\'s) next\b|\bat end of combat\b|\b[Ww]hen(?:ever)? [^,.]* this turn,'),
    ('object that changed zone', r'\breturn (?:it|that card|them|those cards|the exiled cards?)\b|\bthe exiled cards?\b|\b(?:died|dies)\b[^.]*\b(?:it|that card|its)\b'),
    ('linked ability', r'\bexiled with ~|\bthe exiled cards?\b|\bthe chosen\b|\bthe noted\b|\buntil ~ leaves\b'),
    ('iteration (for each, each of)', r'\bfor each\b|\beach of\b|\beach (?:player|opponent)\b'),
]
# What resolves a reference in the card language, by the heads a form has.
FORMS = {'target': {'target'}, 'choose': {'choose', 'choose-player', 'choose-value', 'choose-number', 'choose-color', 'choose-one', 'search'},
         'let': {'let'}, 'as': {'as'}, 'new-object': {'new-object'}, 'was/holds': {'was', 'holds'},
         'linked': {'linked', 'exile-linked', 'exile-until'}, 'chosen': {'chosen', 'remember'},
         'loop': {'for-each', 'each-player'}, 'delayed': {'delayed', 'reflexive', 'when-you-do'}, 'enchanted': {'enchanted'}}
PATTERN = {'triggered', 'delayed', 'replace'}


def signature(p):
    """The binding forms of an ability's code, a pattern's own name read later included."""
    toks = [t for f in p['toks'] for t in f]
    heads = {toks[i + 1] for i, t in enumerate(toks[:-1]) if t == '('}
    s = {k for k, v in FORMS.items() if heads & v}
    for f in p['toks']:
        for i, t in enumerate(f[:-4]):
            if t in PATTERN and f[i + 1] == '(':
                depth, j = 0, i + 1
                while j < len(f):
                    depth += (f[j] == '(') - (f[j] == ')')
                    if depth == 0:
                        break
                    j += 1
                if {x for x in f[i + 1:j] if re.fullmatch(r'v\d+', x)} & set(f[j:]):
                    s.add('pattern name')
    return frozenset(s) or frozenset({'none (this, you, it only)'})


def references(pairs, clusters, todo):
    body = [p for p in pairs if p['unit'] != 'keyword']
    own = [p for p in body if p['how'] in ('1:1', '1:n')]
    un = [a for cs in todo.values() for _, xs in cs for k, a, _ in xs if k != 'keyword']
    out = {'abilities': {'converted': len(body), 'unconverted': len(un)}, 'classes': {}}
    for name, rx in REFS:
        r = re.compile(rx, re.I)
        hit = [p for p in own if r.search(p['ability'])]
        sig = collections.Counter(signature(p) for p in hit)
        forms = collections.Counter(f for s, n in sig.items() for f in s for _ in range(n))
        cl = [c for sk, c in clusters.items() if c['n'] >= 2 and r.search(c['groups'][0][0]['ability'])]
        sets = [{signature(p) for g in c['groups'] for p in g} for c in cl]
        seen_once = sum(c['n'] == 1 and bool(r.search(c['groups'][0][0]['ability'])) for c in clusters.values())
        out['classes'][name] = {
            'of converted abilities': sum(bool(r.search(p['ability'])) for p in body) / len(body),
            'of unconverted abilities': sum(bool(r.search(a)) for a in un) / len(un),
            'resolved by': {k: n / len(hit) for k, n in forms.most_common(6)},
            'distinct combinations': len(sig), 'most common combination': [sorted(sig.most_common(1)[0][0]), sig.most_common(1)[0][1] / len(hit)],
            'clusters': len(cl), 'clusters with one structure': sum(c['structures'] == 1 for c in cl) / max(1, len(cl)),
            'clusters with one combination': sum(len(s) == 1 for s in sets) / max(1, len(cl)),
            'abilities whose skeleton is seen once': seen_once / max(1, len(hit))}
    it = [p for p in own if re.search(REFS[0][1], p['ability'], re.I)]
    with open(os.path.join(data.OUT, 'm7-sample.txt'), 'w') as f:
        for i, p in enumerate(random.Random(7).sample(sorted(it, key=lambda p: (p['card'], p['ability'])), 40), 1):
            f.write(f'## {i}. [{p["tier"]}] {p["name"]}: {p["ability"]}\n   {" ".join(p["forms"])}\n')
    none = [p for p in own if not any(re.search(rx, p['ability'], re.I) for _, rx in REFS)]
    out['abilities with no reference class'] = {
        'converted': len(none) / len(own), 'unconverted': sum(not any(re.search(rx, a, re.I) for _, rx in REFS) for a in un) / len(un)}
    return out


WRONG = {'wrong', 'both-wrong'}


def drafter(cards):
    """Outcomes of every check row ever written, by who wrote the card: a fixed card keeps the verdict it got."""
    tmpl = data.template_written()
    rows = data.record()
    # The last verdict on each blind or audit file; `differs` with no later verdict is undecided.
    last = {}
    for r in rows:
        if r['check'] in ('blind', 'audit'):
            last[r['card'], r['check'], r['ref']] = r
    by = collections.defaultdict(collections.Counter)
    here = {c['stem'] for c in cards}
    for (card, check, _), r in last.items():
        if card in here:
            by['template' if card in tmpl else 'agent', check][r['result']] += 1
    out = {'template-written cards': len(tmpl), 'still here': len(here & set(tmpl)),
           'per commit': dict(collections.Counter(tmpl.values())),
           'tiers': {w: dict(collections.Counter(c['tier'] for c in cards if (c['stem'] in tmpl) == (w == 'template'))) for w in ('template', 'agent')},
           'checks': {f'{w} {c}': dict(v) for (w, c), v in sorted(by.items())}}
    # Random draws from unchecked cards and batches: the least selected estimate of errors per card.
    draws = collections.defaultdict(collections.Counter)
    for (card, check, _), r in last.items():
        if check == 'blind':
            draws[r['batch']][r['result']] += 1
    out['blind by batch (10 or more)'] = {b: dict(v) for b, v in sorted(draws.items()) if sum(v.values()) >= 10}
    return out


def drafter_today(cards, state):
    """What `template-cards.py --reuse` would write now, and what `--draft` would fill in, over the unconverted cards: its
    own functions on the corpus store (its command line reads the Scryfall bulk file, which would refetch it)."""
    tc = T.tc
    learned = tc.learn()
    shapes = tc.templates(learned)
    out = {'ability texts learned': len(learned), 'shape templates': len(shapes)}
    for g in ('no-gap', 'gap'):
        cs = [c for c in cards if state[c['id']] == g]
        ok = [c for c in cs if c['layout'] == 'normal' and len(c['faces']) == 1]
        whole = lines = filled = 0
        for c in ok:
            t, name = c['faces'][0]['oracle_text'] or '', c['name']
            whole += tc.code(t, name, learned, None, shapes)[0] is not None
            for a in tc.groups(t):
                bare = re.sub(r'\s*\([^()]*\)', '', a[0]).strip()
                if bare:
                    key = tc.normal(a, name)
                    lines += 1
                    filled += (len(a) == 1 and all(tc.keyword(k) for k in tc.split(bare))) or (
                        not tc.LINKED.search(key) and tc.pick_strict(learned, key, None, shapes) is not None)
        out[g] = {'cards': len(cs), 'in its scope (one face, normal layout)': len(ok), 'whole cards': whole / len(cs), 'abilities filled in': filled / max(1, lines)}
    return out


def names(pairs, cards):
    """The literal card names in predicates, against the corpus store's names."""
    known = {n for c in cards for n in [c['name']] + [f['name'] for f in c['faces']]}
    found = collections.Counter()
    for p in pairs:
        for t in p['toks']:
            for i in range(len(t) - 2):
                if t[i] == '(' and t[i + 1] == 'name' and t[i + 2].startswith('"'):
                    found[t[i + 2].strip('"')] += 1
    return {'uses': sum(found.values()), 'names': len(found), 'names of a card in scope': sum(n in known for n in found),
            'others': sorted(n for n in found if n not in known)}


if __name__ == '__main__':
    import m2_pairs, m3_m4_coverage, m5_m6_clusters as m5
    cs, st = data.corpus_cards()
    T.set_subtypes([c['type_line'] for c in cs])
    ex = data.extracted()
    ps, _ = m2_pairs.main(ex)
    body = m5.analyse(m5.clusters([p for p in ps if p['unit'] != 'keyword']))
    print(json.dumps({'m7': references(ps, body, m3_m4_coverage.unconverted(cs, st)), 'm8': drafter(ex), 'm8 today': drafter_today(cs, st), 'm9 names': names(ps, cs)}, indent=1))
