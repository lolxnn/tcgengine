"""Measurements 3 and 4: skeletons of the converted corpus, and what they cover of the unconverted cards."""
import collections, json, os, random

import data, text as T

LEVELS = {0: '~ only', 1: '+ numbers, X, mana, P/T', 2: '+ colors, subtypes, counter kinds, named cards',
          3: '+ card types', 4: '+ keywords inside sentences'}
CUTS = (50, 80, 90, 95)


def curve(counts, cuts=CUTS):
    """How many of the most frequent keys are needed for each share of the total."""
    total, run, out, want = sum(counts.values()), 0, {}, list(cuts)
    for i, (_, n) in enumerate(counts.most_common(), 1):
        run += n
        while want and run >= total * want[0] / 100:
            out[want.pop(0)] = i
    return out


def unconverted(cards, state):
    """{group: [(id, [(unit kind, ability, [sentences])])]}"""
    out = {'no-gap': [], 'gap': []}
    for c in cards:
        if state[c['id']] in out:
            ab = [a for f in c['faces'] for a in T.abilities(f['oracle_text'] or '', f['name'])]
            out[state[c['id']]].append((c['id'], [(k, s, [s] if k == 'keyword' else T.sentences(s)) for k, s in ab]))
    return out


def main(pairs, cards, state):
    todo = unconverted(cards, state)
    r = {'levels': {}, 'group sizes': {g: len(v) for g, v in todo.items()}}
    memo = {}

    def sk(s, l):
        if (s, l) not in memo:
            memo[s, l] = T.skeleton(s, l)[0]
        return memo[s, l]
    for l, label in LEVELS.items():
        n = collections.Counter(sk(s, l) for p in pairs for s in p['sentences'])
        body = collections.Counter(sk(s, l) for p in pairs if p['unit'] != 'keyword' for s in p['sentences'])
        cl = collections.Counter(sk(x, l) for p in pairs if p['unit'] != 'keyword' for s in p['sentences'] for x in T.clauses(s))
        known = {t: {sk(s, l) for p in pairs if p['tier'] in t for s in p['sentences']} for t in (('T1',), ('T1', 'T2'), ('T1', 'T2', 'T3'))}
        known_ab = {t: {sk(p['ability'], l) for p in pairs if p['tier'] in t} for t in known}
        known_cl = {t: {sk(x, l) for p in pairs if p['tier'] in t for s in p['sentences'] for x in T.clauses(s)} for t in known}
        e = {'label': label, 'sentences': sum(n.values()), 'skeletons': len(n), 'curve': curve(n),
             'singleton skeletons': sum(v == 1 for v in n.values()) / len(n),
             'sentences in singletons': sum(v == 1 for v in n.values()) / sum(n.values()),
             'without keywords': {'sentences': sum(body.values()), 'skeletons': len(body), 'curve': curve(body)},
             'clauses': {'clauses': sum(cl.values()), 'skeletons': len(cl), 'curve': curve(cl)}, 'cover': {}}
        for g, cs in todo.items():
            for t in known:
                miss = collections.Counter()
                full_ab = full_cl = sents = hit = bodies = body_hit = 0
                for _, ab in cs:
                    ss = [(k, s) for k, _, xs in ab for s in xs]
                    m = [s for _, s in ss if sk(s, l) not in known[t]]
                    miss[min(len(m), 3)] += 1
                    sents += len(ss)
                    hit += len(ss) - len(m)
                    bodies += sum(k != 'keyword' for k, _ in ss)
                    body_hit += sum(k != 'keyword' and sk(s, l) in known[t] for k, s in ss)
                    full_ab += all(sk(a, l) in known_ab[t] for _, a, _ in ab)
                    full_cl += all(sk(x, l) in known_cl[t] for _, s in ss for x in T.clauses(s))
                e['cover'][f'{g} {"+".join(t)}'] = {
                    'cards': len(cs) and miss[0] / len(cs), 'unmatched per card': {str(k): miss[k] / len(cs) for k in range(4)},
                    'sentences': hit / sents, 'sentences, keywords aside': body_hit / bodies,
                    'cards, whole abilities': full_ab / len(cs), 'cards, clauses': full_cl / len(cs)}
        # The productions the unconverted corpus itself needs.
        for key, f in (('sentence', lambda s: [s]), ('clause', T.clauses)):
            need = collections.Counter(sk(x, l) for cs in todo.values() for _, ab in cs for k, _, ss in ab if k != 'keyword'
                                       for s in ss for x in f(s))
            have = known if key == 'sentence' else known_cl
            new = collections.Counter({k: v for k, v in need.items() if k not in have['T1', 'T2']})
            e[f'needed by the unconverted, {key}s'] = {
                'uses': sum(need.values()), 'skeletons': len(need), 'curve': curve(need, (50, 80, 95)),
                'singletons': sum(v == 1 for v in need.values()) / len(need), 'uses not in T1+T2': sum(new.values()) / sum(need.values()),
                'new skeletons': len(new)}
        r['levels'][l] = e
    # A random look at what isn't matched.
    known3 = {sk(s, 3) for p in pairs for s in p['sentences']}
    miss = [(g, s, sk(s, 3)) for g, cs in todo.items() for _, ab in cs for _, _, ss in ab for s in ss
            if sk(s, 3) not in known3]
    random.Random(2).shuffle(miss)
    with open(os.path.join(data.OUT, 'm4-unmatched-sample.tsv'), 'w') as f:
        f.writelines('\t'.join(m) + '\n' for m in miss[:200])
    return r


if __name__ == '__main__':
    import m2_pairs
    cs, st = data.corpus_cards()
    T.set_subtypes([c['type_line'] for c in cs])
    ps, _ = m2_pairs.main(data.extracted())
    r = main(ps, cs, st)
    print(json.dumps(r, indent=1))
