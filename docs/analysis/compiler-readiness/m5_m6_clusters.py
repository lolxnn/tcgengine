"""Measurements 5 and 6: do abilities with one skeleton have one form, and is it the sentence's slots put in?

The unit is an ability with a form of its own (m2: 1:1, 1:n, keyword), not a sentence: that is what the comments align.
Forms are compared twice: as tokens (binding names renamed, literals replaced by their kind), then, where the tokens
differ, by meaning as the compiler sees it: the cluster's main form is filled with this member's slot values, compiled
under this card's header, and its normalized IR compared with the member's (`tcg ir --normal`'s normal form)."""
import collections, json, os, random

import data, text as T

LEVEL = 3


SYM = {'W', 'U', 'B', 'R', 'G', 'C'}


def flat_toks(p):
    """The forms' tokens, the one selector macro without arguments that shortens a type written out."""
    out = []
    for t in (t for f in p['toks'] for t in f):
        out += ['(', 'permanents', 'creature', ')'] if t == 'creature-permanent' else [t]
    return out


def literal(t, m):
    """A token's slot kind: a mana symbol alone (`one-of W U`) is mana, a counter kind is known from the sentence."""
    return 'mana' if t in SYM else 'num' if t[0] == '+' and t[1:].isdigit() else 'kind' if ('kind', t) in m['slots'] else T.form_literal(t)


def value(slot, t):
    """A slot's value as it is written where `t` is."""
    if t in SYM and slot[0] == 'mana':
        return slot[1][1:-1]
    if t.startswith('"') and slot[0] == 'sub':  # a token's name is its subtype (111.4)
        return '"' + slot[1].replace('-', ' ').title() + '"'
    if t[0] == '+' and slot[0] == 'num' or t[0] == '-' and t[1:].isdigit():  # a loyalty cost, signed
        return slot[1] if slot[1][0] in '-x' or t[0] == '-' else '+' + slot[1]
    return slot[1]


def pattern(m):
    return ' '.join(f'<{k}>' if (k := literal(t, m)) else t for t in m['t'])


def source(toks):
    return ' '.join(toks).replace('( ', '(').replace(' )', ')')


def mapping(members):
    """The literal positions of one token pattern: each a slot index, a constant, or None (neither). A position that
    never varies and matches a slot is that slot."""
    out, used = [], set()
    ok = [i for i in range(len(members[0]['slots'])) if all(len(m['slots']) == len(members[0]['slots']) for m in members)]
    for pos, t in enumerate(members[0]['t']):
        if not literal(t, members[0]):
            continue
        col = [m['t'][pos] for m in members]
        # Of slots that fit equally (the two numbers of 2/2), one not used yet.
        slot = next((i for i in sorted(ok, key=lambda i: (i in used, i)) if all(value(m['slots'][i], v) == v for m, v in zip(members, col))), None)
        used.add(slot)
        out.append((pos, ('slot', slot) if slot is not None else ('const', col[0]) if len(set(col)) == 1 else None))
    return out


def fill(main, how, slots):
    """The main form with another member's slot values; None when a position isn't known or a slot is missing."""
    t = list(main)
    for pos, h in how:
        if h is None or h[0] == 'slot' and h[1] >= len(slots):
            return None
        if h[0] == 'slot':
            t[pos] = value(slots[h[1]], t[pos])
    return t


def clusters(pairs, level=LEVEL):
    by = collections.defaultdict(list)
    for p in pairs:
        if p['how'] in ('1:1', '1:n', 'keyword') and all(p['ir']):
            sk, slots = T.skeleton(p['ability'], level)
            # (Slots that occur twice in the sentence stay two slots; `mapping` takes the first that fits.)
            by[sk].append(dict(p, slots=slots, t=flat_toks(p)))
    return by


def analyse(by):
    """{skeleton: result}, with every IR question asked of the helper in one batch per round."""
    res, ask, todo = {}, [], []
    for sk, ms in by.items():
        g = collections.defaultdict(list)
        for m in ms:
            g[pattern(m)].append(m)
        order = sorted(g.values(), key=lambda v: (-len(v), pattern(v[0])))
        main = order[0]
        how = mapping(main)
        res[sk] = {'n': len(ms), 'groups': order, 'how': how, 'other': [], 'joined': 0}
        for gi, v in enumerate(order[1:], 1):
            for mi, m in enumerate(v):
                t = fill(main[0]['t'], how, m['slots'])
                if t:
                    i = len(ask)
                    ask.append((i, m['header'], source(t)))
                    todo.append((sk, gi, mi, m))
    # The IR of all the forms together: members are compared as one compiled snippet too.
    own = data.norm([(i, m['header'], source(m['t'])) for i, (_, _, _, m) in enumerate(todo)])
    got = data.norm(ask)
    same = collections.defaultdict(set)
    for i, (sk, gi, mi, m) in enumerate(todo):
        if got.get(i) and got[i] == own.get(i):
            same[sk].add((gi, mi))
    for sk, r in res.items():
        rest = 0
        structures = 1
        for gi, v in enumerate(r['groups'][1:], 1):
            left = [m for mi, m in enumerate(v) if (gi, mi) not in same[sk]]
            r['joined'] += len(v) - len(left)
            if left:
                structures += 1
                rest += len(left)
                r['other'] += left
        r['structures'] = structures
        r['agree'] = r['n'] - rest
        main = r['groups'][0]
        vary = [i for i in range(len(main[0]['slots'])) if len({m['slots'][i][1] for m in main if i < len(m['slots'])}) > 1]
        used = {h[1] for _, h in r['how'] if h and h[0] == 'slot'}
        # A varying slot with no place in the form: either the form ignores it, or two slots always agree.
        twin = lambda i: any(j in used and all(m['slots'][i][1] == m['slots'][j][1] for m in main) for j in range(len(main[0]['slots'])))
        r['unresolved'] = any(h is None for _, h in r['how'])
        r['unused'] = [i for i in vary if i not in used and not twin(i)]
        r['slots'] = len(main[0]['slots'])
        r['vary'] = len(vary)
        r['free'] = structures == 1 and not r['unresolved'] and not r['unused']
    return res


def rates(res, least=2):
    v = [r for r in res.values() if r['n'] >= least]
    n = sum(r['n'] for r in v)
    if not v:
        return {'clusters': 0}
    return {'clusters': len(v), 'abilities': n, 'consistent clusters': sum(r['structures'] == 1 for r in v) / len(v),
            'abilities in consistent clusters': sum(r['n'] for r in v if r['structures'] == 1) / n,
            'abilities agreeing with the main form': sum(r['agree'] for r in v) / n,
            'free clusters': sum(r['free'] for r in v) / len(v), 'free count': sum(r['free'] for r in v),
            'abilities in free clusters': sum(r['n'] for r in v if r['free']) / n,
            'consistent by tokens alone': sum(len(r['groups']) == 1 for r in v) / len(v)}


def main(pairs, todo=None):
    out = {'rates': {}}
    body = [p for p in pairs if p['unit'] != 'keyword']
    sets = {'all': pairs, 'all, keywords aside': body, 'T1': [p for p in body if p['tier'] == 'T1'],
            'T2': [p for p in body if p['tier'] == 'T2'], 'T3': [p for p in body if p['tier'] == 'T3'],
            'T1+T2': [p for p in body if p['tier'] != 'T3'],
            'T2, template-written left out': [p for p in body if p['tier'] == 'T2' and not p['template']],
            'all, template-written left out': [p for p in body if not p['template']]}
    kept = {}
    for name, ps in sets.items():
        kept[name] = analyse(clusters(ps))
        out['rates'][name] = rates(kept[name])
    for name in ('all, keywords aside', 'T1', 'all, template-written left out'):
        out['rates'][name + ' (same text, level 0)'] = rates(analyse(clusters(sets[name], 0)))
    # T2 against T1: in clusters with at least one T1 member, T2 members whose form isn't the T1 main form.
    t1 = kept['T1']
    mixed = [p for p in sets['T2, template-written left out'] if p['how'] in ('1:1', '1:n') and T.skeleton(p['ability'], LEVEL)[0] in t1]
    ask, own, info = [], [], []
    tokens_same = 0
    for p in mixed:
        sk, slots = T.skeleton(p['ability'], LEVEL)
        r = t1[sk]
        if not all(p['ir']):
            continue
        # Any T1 form, filled with this card's values, counts as agreement.
        for g in r['groups']:
            t = fill(g[0]['t'], mapping(g), slots)
            if t:
                ask.append((len(ask), p['header'], source(t)))
                own.append((len(own), p['header'], source(flat_toks(p))))
                info.append(id(p))
    a, b = data.norm(ask), data.norm(own)
    good = {info[i] for i in range(len(ask)) if a.get(i) and a[i] == b.get(i)}
    tested = set(info)
    out['T2 against T1'] = {'T2 abilities whose skeleton T1 has': len(mixed), 'testable': len(tested),
                            'disagree with every T1 form': len(tested) - len(good), 'rate': 1 - len(good) / max(1, len(tested))}
    bad_ids = tested - good
    suspects = [(T.skeleton(p['ability'], LEVEL)[0], p) for p in mixed if id(p) in bad_ids]
    # Samples to read: disagreeing clusters, and the T2 suspects.
    rnd = random.Random(5)
    dis = sorted(sk for sk, r in kept['all, keywords aside'].items() if r['n'] >= 2 and r['structures'] > 1)
    out['disagreeing clusters'] = len(dis)
    pick = rnd.sample(dis, min(60, len(dis)))
    with open(os.path.join(data.OUT, 'm5-sample.txt'), 'w') as f:
        for i, sk in enumerate(pick, 1):
            r = kept['all, keywords aside'][sk]
            o = rnd.choice(r['other'])
            a = r['groups'][0][0]
            f.write(f'## {i}. {sk}\n   {r["n"]} members, {r["structures"]} structures, {r["n"] - r["agree"]} off the main form\n')
            for m in (a, o):
                f.write(f'  [{m["tier"]}{"t" if m["template"] else ""}] {m["name"]}: {m["ability"]!r}\n      {" ".join(m["forms"])}\n')
    with open(os.path.join(data.OUT, 'suspect-clusters.tsv'), 'w') as f:
        f.write('# T2 abilities whose form no T1 card with the same skeleton has (measurement 5). Suspects, not errors.\n')
        f.write('skeleton\tcard\tability\tform\tT1 card\tT1 form\n')
        for sk, p in sorted(suspects, key=lambda x: x[0]):
            g = t1[sk]['groups'][0][0]
            f.write('\t'.join([sk, p['card'], p['ability'], ' '.join(p['forms']), g['card'], ' '.join(g['forms'])]).replace('\n', ' / ') + '\n')
    out['suspects'] = {'abilities': len(suspects), 'skeletons': len({s for s, _ in suspects})}
    # Why the clusters that aren't free fail.
    why = collections.Counter()
    for r in kept['all, keywords aside'].values():
        if r['n'] >= 2 and not r['free']:
            why['several structures' if r['structures'] > 1 else 'a literal that is no slot' if r['unresolved'] else 'a slot the form ignores'] += 1
    out['not free because'] = dict(why)
    res = kept['all']
    out['free productions'] = {'all': sum(r['free'] and r['n'] >= 2 for r in res.values()),
                               'with a slot that varies': sum(r['free'] and r['n'] >= 2 and r['vary'] > 0 for r in res.values()),
                               'with 3 members or more': sum(r['free'] and r['n'] >= 3 for r in res.values())}
    if todo:
        t12 = analyse(clusters([p for p in pairs if p['tier'] != 'T3']))
        t1k = analyse(clusters([p for p in pairs if p['tier'] == 'T1']))
        out['free coverage of the unconverted'] = {}
        for label, rs in (('T1', t1k), ('T1+T2', t12)):
            free = {sk for sk, r in rs.items() if r['free'] and r['n'] >= 2}
            once = {sk for sk, r in rs.items() if r['n'] == 1}
            for g, cs in todo.items():
                ab = [(k, T.skeleton(a, LEVEL)[0]) for _, xs in cs for k, a, _ in xs]
                out['free coverage of the unconverted'][f'{g} {label}'] = {
                    'abilities': sum(s in free for _, s in ab) / len(ab),
                    'abilities, keywords aside': sum(s in free and k != 'keyword' for k, s in ab) / max(1, sum(k != 'keyword' for k, _ in ab)),
                    'cards': sum(all(T.skeleton(a, LEVEL)[0] in free for _, a, _ in xs) for _, xs in cs) / len(cs),
                    'cards, once-seen skeletons too': sum(all(T.skeleton(a, LEVEL)[0] in free | once for _, a, _ in xs) for _, xs in cs) / len(cs)}
    return out, kept['all, keywords aside']


if __name__ == '__main__':
    import m2_pairs, m3_m4_coverage
    cs, st = data.corpus_cards()
    T.set_subtypes([c['type_line'] for c in cs])
    ps, _ = m2_pairs.main(data.extracted())
    r, _ = main(ps, m3_m4_coverage.unconverted(cs, st))
    print(json.dumps(r, indent=1))
