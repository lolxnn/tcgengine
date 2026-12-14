"""Runs every measurement and writes out/results.json and REPORT.md (REPORT.template.md with its numbers filled in).
`./run.sh` builds the helper, extracts the corpus and calls this."""
import collections, json, math, os, re, subprocess

import data, text as T
import m1_comments, m2_pairs, m3_m4_coverage as m34, m5_m6_clusters as m56, m7_m8


def wilson(k, n, z=1.96):
    p, d = k / n, 1 + z * z / n
    c, w = (p + z * z / (2 * n)) / d, z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / d
    return f'{100 * max(0, c - w):.1f}–{100 * min(1, c + w):.1f}%'


def pc(x, d=1):
    return f'{100 * x:.{d}f}%'


def labels(clusters):
    """The hand labels against the clusters that disagree now; a cluster without a label is an error."""
    got = {}
    for l in open(os.path.join(T.HERE, 'labels.tsv'), encoding='utf-8'):
        if not l.startswith('#'):
            s, a, w = l.rstrip('\n').split('\t')
            got[s] = (a, w)
    dis = {sk for sk, r in clusters.items() if r['n'] >= 2 and r['structures'] > 1}
    key = lambda s: re.sub(r'\s+', ' ', s)
    missing = [s for s in dis if key(s) not in got]
    if missing:
        raise SystemExit(f'labels.tsv has no label for: {missing}')
    return {s: got[key(s)] for s in dis}


def reference_labels():
    """The hand labels of out/m7-sample.txt: exactly the abilities sampled now, or an error."""
    sample = [re.match(r'## \d+\. \[\w+\] (.+?): ', l)[1] for l in open(os.path.join(data.OUT, 'm7-sample.txt'), encoding='utf-8') if l.startswith('## ')]
    got = dict(l.rstrip('\n').split('\t')[:2] for l in open(os.path.join(T.HERE, 'reference-labels.tsv'), encoding='utf-8') if not l.startswith('#'))
    if sorted(sample) != sorted(got):
        raise SystemExit(f'reference-labels.tsv and the sample differ: {sorted(set(sample) ^ set(got))}')
    return collections.Counter(got.values())


def table(head, rows):
    return '\n'.join(['| ' + ' | '.join(head) + ' |', '|' + '|'.join(['---'] + ['---:'] * (len(head) - 1)) + '|']
                     + ['| ' + ' | '.join(map(str, r)) + ' |' for r in rows])


def main():
    cards, state = data.corpus_cards()
    T.set_subtypes([c['type_line'] for c in cards])
    ex = data.extracted()
    r1, _ = m1_comments.main(ex)
    pairs, r2 = m2_pairs.main(ex)
    r34 = m34.main(pairs, cards, state)
    todo = m34.unconverted(cards, state)
    r56, body = m56.main(pairs, todo)
    r7 = m7_m8.references(pairs, body, todo)
    r8, r8b, r9 = m7_m8.drafter(ex), m7_m8.drafter_today(cards, state), m7_m8.names(pairs, cards)
    lab = labels(body)
    with open(os.path.join(data.OUT, 'results.json'), 'w') as f:
        json.dump({'m1': r1, 'm2': r2, 'm3 m4': r34, 'm5 m6': r56, 'm7': r7, 'm8': r8, 'm8 today': r8b, 'm9 names': r9},
                  f, indent=1, ensure_ascii=False)
    v = {}
    # 1
    c = r1['cards']
    n = sum(c.values()) - c['no raw file']
    full = c['exact'] + c['exact, plus other text']
    v.update(m1_n=f'{n:,}', m1_full=pc(full / n), m1_exact=f'{c["exact"]:,}', m1_notes=c['exact, plus other text'],
             m1_bad=c.get('mismatch', 0) + c.get('near', 0), m1_lines=f'{r1["lines"]:,}', m1_missing=r1['lines not found'],
             m1_line=pc(1 - r1['lines not found'] / r1['lines'], 2), m1_classes=', '.join(f'{k} {x}' for k, x in r1['line classes'].items()),
             m1_noraw=c['no raw file'], m1_store=f'{r1["raw vs corpus store"]["same"]:,}', m1_store_diff=r1['raw vs corpus store'].get('differs', 0))
    # 2
    per = r2['pairs per tier']
    v['m2_table'] = table(['Tier', 'Cards', 'Sentences', 'Abilities', 'with a form of their own', 'one sentence, own form', 'keywords', 'abilities from drafter-written cards'],
                          [[t, f'{r2["cards per tier"][t]:,}'] + [f'{p[k]:,}' for k in ('sentences', 'abilities', 'abilities with a form of their own',
                            'one sentence, own form', 'keywords', 'from template-written cards')] for t, p in per.items()])
    a = r2['alignment']
    total = sum(p['abilities'] for p in per.values())
    own = sum(p['abilities with a form of their own'] for p in per.values())
    v.update(m2_own=pc(own / total), m2_orphans=a['forms with no comment above (first on the face)'], m2_dangling=a['comments with no form below'],
             m2_one_n=a['alignment 1:n'], m2_n1=a['alignment n:1'], m2_nn=a['alignment n:n'], m2_forms=f'{a["forms"]:,}', m2_blocks=f'{a["blocks"]:,}',
             m2_sent=f'{sum(p["sentences"] for p in per.values()):,}', m2_alone=r2['forms refused when compiled alone'],
             m2_why='; '.join(f'{k} {x:,}' for k, x in sorted(r2['why'].items()) if k.startswith('T3')),
             m2_scen=f'{r2["why"]["T1: scenario"]:,}', m2_t1=f'{r2["cards per tier"]["T1"]:,}')
    # 3
    L = r34['levels']
    v['m3_table'] = table(['Abstraction', 'Skeletons', '50%', '80%', '90%', '95%', 'Skeletons seen once', 'Sentences in those'],
                          [[e['label'], f'{e["skeletons"]:,}'] + [f'{e["curve"][k]:,}' for k in (50, 80, 90, 95)] +
                           [pc(e['singleton skeletons'], 0), pc(e['sentences in singletons'], 0)] for e in L.values()])
    e3 = L[3]
    v.update(m3_body=' / '.join(f'{e3["without keywords"]["curve"][k]:,}' for k in (50, 80, 95)),
             m3_clause=' / '.join(f'{e3["clauses"]["curve"][k]:,}' for k in (50, 80, 95)))
    # 4
    cov = lambda l, g, t: L[l]['cover'][f'{g} {t}']
    rows = []
    for g, label in (('no-gap', 'No known gap'), ('gap', 'Known gap')):
        for t in ('T1', 'T1+T2'):
            x = cov(3, g, t)
            m = x['unmatched per card']
            rows.append([f'{label} ({r34["group sizes"][g]:,}), {t}', f'**{pc(x["cards"])}**'] + [pc(m[k], 0) for k in '123'] +
                        [pc(x['sentences, keywords aside'], 0), pc(x['cards, whole abilities']), pc(x['cards, clauses'])])
    v['m4_table'] = table(['Cards', 'every sentence matched', '1 unmatched', '2', '3+', 'non-keyword sentences matched', 'every whole ability matched', 'every clause matched'], rows)
    v['m4_levels'] = table(['Abstraction', 'No known gap, T1', 'No known gap, T1+T2', 'Known gap, T1+T2'],
                           [[e['label'], pc(cov(l, 'no-gap', 'T1')['cards']), pc(cov(l, 'no-gap', 'T1+T2')['cards']), pc(cov(l, 'gap', 'T1+T2')['cards'])] for l, e in L.items()])
    ng, tw = r34['group sizes']['no-gap'], r8['template-written cards']
    v.update(m4_t1=pc(cov(3, 'no-gap', 'T1')['cards']), m4_t12=pc(cov(3, 'no-gap', 'T1+T2')['cards']), m4_gap=pc(cov(3, 'gap', 'T1+T2')['cards']),
             m4_gap1=pc(cov(3, 'gap', 'T1')['cards']), m4_one=pc(cov(3, 'no-gap', 'T1+T2')['unmatched per card']['1'], 0),
             m4_back=pc((cov(3, 'no-gap', 'T1+T2')['cards'] * ng + tw) / (ng + tw), 0), m4_l0=pc(cov(0, 'no-gap', 'T1+T2')['cards']),
             m4_l4=pc(cov(4, 'no-gap', 'T1+T2')['cards']), m4_clause=pc(cov(3, 'no-gap', 'T1+T2')['cards, clauses'], 0))
    ns, nc = e3['needed by the unconverted, sentences'], e3['needed by the unconverted, clauses']
    v['need_table'] = table(['Unit', 'Uses', 'Distinct skeletons', '50%', '80%', '95%', 'uses not in T1+T2'],
                            [[k, f'{x["uses"]:,}', f'{x["skeletons"]:,}'] + [f'{x["curve"][q]:,}' for q in (50, 80, 95)] + [pc(x['uses not in T1+T2'], 0)]
                             for k, x in (('whole sentences', ns), ('clauses (rough split)', nc))])
    v.update(need_s=' / '.join(f'{ns["curve"][q]:,}' for q in (50, 80, 95)), need_c=' / '.join(f'{nc["curve"][q]:,}' for q in (50, 80, 95)),
             need_single=pc(ns['singletons'], 0))
    # 5
    R = r56['rates']
    names = ['all, keywords aside', 'T1', 'T2', 'T3', 'T1+T2', 'T2, template-written left out', 'all, template-written left out',
             'all, keywords aside (same text, level 0)']
    v['m5_table'] = table(['Members', 'Clusters', 'Abilities', 'Consistent clusters', 'weighted by abilities', 'abilities on the main form', 'pure substitution'],
                          [[k.replace('template-written', 'drafter-written'), f'{R[k]["clusters"]:,}', f'{R[k]["abilities"]:,}', pc(R[k]['consistent clusters']),
                            pc(R[k]['abilities in consistent clusters']), pc(R[k]['abilities agreeing with the main form']), pc(R[k]['free clusters'])] for k in names])
    k = collections.Counter(a for a, _ in lab.values())
    why = collections.Counter(w for a, w in lab.values() if a == 'equivalent')
    d, nd = r56['disagreeing clusters'], len(lab)
    nc2 = R['all, keywords aside']['clusters']
    v.update(m5_c=pc(R['all, keywords aside']['consistent clusters']), m5_t1=pc(R['T1']['consistent clusters']), m5_t2=pc(R['T2']['consistent clusters']),
             m5_t3=pc(R['T3']['consistent clusters']), m5_dis=d, m5_eq=k['equivalent'], m5_diff=k['different'], m5_ct=k['cant-tell'],
             m5_fp=pc(k['equivalent'] / nd, 0), m5_fp_hi=pc((k['equivalent'] + k['cant-tell']) / nd, 0), m5_why=', '.join(f'{w} {x}' for w, x in why.most_common()),
             m5_real=f'{pc(k["different"] / nc2)}–{pc((k["different"] + k["cant-tell"]) / nc2)}', m5_clusters=f'{nc2:,}')
    out = []
    for s, (a, w) in sorted(lab.items()):
        if a != 'equivalent':
            o = body[s]['other']
            out.append([f'`{s[:110]}`', a, w, '; '.join(sorted({m['name'] for m in o})[:4])])
    v['m5_review'] = '\n'.join(['| Skeleton | Label | Why | Off the main form |', '|---|---|---|---|'] + ['| ' + ' | '.join(x) + ' |' for x in out])
    t = r56['T2 against T1']
    v.update(t2_tested=f'{t["testable"]:,}', t2_dis=t['disagree with every T1 form'], t2_rate=pc(t['rate']), t2_sk=r56['suspects']['skeletons'],
             t2_ci=wilson(1, 100), t2_auto=wilson(0, t['testable']))
    # 6
    f = r56['free productions']
    g = r56['free coverage of the unconverted']
    v.update(m6_all=f'{f["all"]:,}', m6_body=f'{R["all, keywords aside"]["free count"]:,}', m6_vary=f['with a slot that varies'], m6_three=f['with 3 members or more'],
             m6_notfree=', '.join(f'{a}: {b}' for a, b in r56['not free because'].items()), m6_rate=pc(R['all, keywords aside']['free clusters']))
    v['m6_table'] = table(['Cards', 'abilities covered', 'keywords aside', 'whole cards', 'whole cards if once-seen skeletons worked too'],
                          [[a.replace('no-gap', 'No known gap,').replace('gap T', 'Known gap, T') if a.startswith('gap') else a.replace('no-gap', 'No known gap,'),
                            pc(x['abilities']), pc(x['abilities, keywords aside']), f'**{pc(x["cards"])}**', pc(x['cards, once-seen skeletons too'])] for a, x in g.items()])
    v.update(m6_cards=pc(g['no-gap T1+T2']['cards']), m6_ab=pc(g['no-gap T1+T2']['abilities, keywords aside'], 0), m6_cards1=pc(g['no-gap T1']['cards']))
    # 7
    v['m7_table'] = '\n'.join(['| Class | Converted | Unconverted | Resolved by (share of abilities) | Distinct combinations | Repeated clusters with one resolution | Abilities seen once |',
                               '|---|---:|---:|---|---:|---:|---:|'] + [
        f'| {a} | {pc(x["of converted abilities"])} | {pc(x["of unconverted abilities"])} | ' + ', '.join(f'{b} {pc(y, 0)}' for b, y in list(x['resolved by'].items())[:4])
        + f' | {x["distinct combinations"]} | {pc(x["clusters with one combination"], 0)} of {x["clusters"]} | {pc(x["abilities whose skeleton is seen once"], 0)} |'
        for a, x in r7['classes'].items()])
    v.update(m7_none=pc(r7['abilities with no reference class']['converted'], 0), m7_none_un=pc(r7['abilities with no reference class']['unconverted'], 0),
             commit=subprocess.run(['git', 'rev-parse', '--short=8', 'HEAD'], cwd=T.HERE, capture_output=True, text=True).stdout.strip())
    k7 = reference_labels()
    for a in ('self', 'bound', 'local', 'beyond'):
        v[f'm7_{a}'], v[f'm7_{a}_ci'] = k7[a], wilson(k7[a], sum(k7.values()))
    v['m2_scen_pc'] = pc(r2['why']['T1: scenario'] / r2['cards per tier']['T1'], 0)
    # 8
    ch = r8['checks']
    def bad(x):
        return x.get('wrong', 0) + x.get('both-wrong', 0)
    tb, ab = ch['template blind'], ch['agent blind']
    ab_n = sum(x for q, x in ab.items() if q not in ('blind-refused', 'not-written', 'differs'))
    tb_n = sum(x for q, x in tb.items() if q not in ('blind-refused', 'not-written', 'differs'))
    v['m8_table'] = table(['Written by', 'Cards', 'T1', 'T2', 'T3', 'blind verdicts', 'found wrong', '95% interval', '`differs`, not judged'],
                          [['the drafter', f'{sum(r8["tiers"]["template"].values()):,}'] + [f'{r8["tiers"]["template"].get(q, 0):,}' for q in ('T1', 'T2', 'T3')]
                           + [tb_n, f'{bad(tb)} ({pc(bad(tb) / tb_n)})', wilson(bad(tb), tb_n), tb.get('differs', 0)],
                           ['agents', f'{sum(r8["tiers"]["agent"].values()):,}'] + [f'{r8["tiers"]["agent"].get(q, 0):,}' for q in ('T1', 'T2', 'T3')]
                           + [f'{ab_n:,}', f'{bad(ab)} ({pc(bad(ab) / ab_n)})', wilson(bad(ab), ab_n), ab.get('differs', 0)]])
    v.update(m8_learned=f'{r8b["ability texts learned"]:,}', m8_shapes=r8b['shape templates'], m8_whole=pc(r8b['no-gap']['whole cards']),
             m8_fill=pc(r8b['no-gap']['abilities filled in'], 0), m8_n=f'{tw:,}', m8_share=pc(tw / len(ex), 0),
             m8_t2=pc(r8['tiers']['template']['T2'] / r2['cards per tier']['T2'], 0), m8_audit=f'{ch["template audit"].get("wrong", 0)} of {sum(ch["template audit"].values())}')
    # 9
    v.update(m9_uses=r9['uses'], m9_names=r9['names'], m9_known=r9['names of a card in scope'], m9_other=len(r9['others']), m9_raw=f'{r2["cards per tier"]["T1"]:,}')
    text = open(os.path.join(T.HERE, 'REPORT.template.md'), encoding='utf-8').read()
    unknown = set(re.findall(r'\{\{(\w+)\}\}', text)) - set(v)
    if unknown:
        raise SystemExit(f'the template asks for unknown numbers: {sorted(unknown)}')
    text = re.sub(r'\{\{(\w+)\}\}', lambda m: str(v[m[1]]), text)
    with open(os.path.join(T.HERE, 'REPORT.md'), 'w', encoding='utf-8') as f:
        f.write(text)
    print(f'REPORT.md written; {len(v)} numbers')


if __name__ == '__main__':
    main()
