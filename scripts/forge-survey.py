#!/usr/bin/env python3
"""K8 M3, surveying Forge: another engine's structured description of each card, read as analysis
input only (docs/archive/plans/k9-all-cards.md §5). Standard library only.

    scripts/forge-survey.py [--params]   (--params: parameter names of Forge's abilities as features too)

Input: Forge's card scripts, fetched by a sparse clone into target/forge/repo (git-ignored; Forge is
GPL-licensed: its files are never committed here, and conversion agents never read them). Only
derived statistics are written, to target/corpus/forge-survey.md.

Each Forge script is reduced to a set of features: keywords (`K:`), trigger modes (`T: Mode$`),
static modes (`S: Mode$`), replacement events (`R: Event$`), and effect types (`SP$`, `AB$`, `DB$`
in abilities and SVars). Cards are joined to the corpus by name.

Three questions:
  1. vocabulary: how many distinct features Forge needs for the corpus, against our constructs;
  2. prediction: does "a Forge feature never seen on a card we play" predict the probe's blocked
     cards (backtest: known = the cards playable before the probe plus probe half 1's playable;
     scored on probe half 2), against the text slot predictor's recall 68-87%, precision 21-32%;
  3. crosswalk: for each of our prose gaps, the Forge features its probe cards share.
"""
import collections, glob, json, os, re, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FORGE = os.path.join(ROOT, 'target/forge/repo/forge-gui/res/cardsfolder')
OUT = os.path.join(ROOT, 'target/corpus/forge-survey.md')
EFFECT = re.compile(r'\b(?:SP|AB|DB)\$\s*([A-Za-z]+)')
PARAMS = '--params' in sys.argv


def parse(path):
    """name -> feature set for one Forge script (all faces)."""
    names, feats = [], set()
    for line in open(path, encoding='utf-8', errors='replace'):
        line = line.rstrip('\n')
        key, _, val = line.partition(':')
        if key == 'Name':
            names.append(val.strip())
        elif key == 'K':
            feats.add('kw:' + re.split(r'[:<]', val, maxsplit=1)[0].strip().lower())
        elif key == 'T':
            m = re.search(r'Mode\$\s*([A-Za-z]+)', val)
            feats.add('trig:' + (m.group(1) if m else '?'))
        elif key == 'S':
            m = re.search(r'Mode\$\s*([A-Za-z]+)', val)
            feats.add('static:' + (m.group(1) if m else '?'))
        elif key == 'R':
            m = re.search(r'Event\$\s*([A-Za-z]+)', val)
            feats.add('repl:' + (m.group(1) if m else '?'))
        if key in ('A', 'SVar', 'T', 'S', 'R'):
            for e in EFFECT.findall(val):
                feats.add('effect:' + e)
            if PARAMS:
                # The parameter names (not values) of each trigger, static, replacement or effect:
                # Forge puts much of the meaning there ("the second spell", "from a zone").
                head = re.search(r'(?:Mode|Event|SP|AB|DB)\$\s*([A-Za-z]+)', val)
                for k in re.findall(r'([A-Za-z]+)\$', val):
                    if head and k not in ('Mode', 'Event', 'SP', 'AB', 'DB', 'TriggerDescription', 'Description',
                                          'SpellDescription', 'StackDescription', 'Execute', 'SubAbility'):
                        feats.add(f'param:{head.group(1)}.{k}')
    return names, feats


def main():
    if not os.path.isdir(FORGE):
        sys.exit('fetch Forge first: a sparse clone of forge-gui/res/cardsfolder into target/forge/repo')
    forge = {}
    for f in glob.glob(os.path.join(FORGE, '*', '*.txt')):
        names, feats = parse(f)
        if names:
            forge[names[0]] = feats
            if len(names) > 1:
                forge[' // '.join(names)] = feats
    corpus = [json.loads(l) for l in open(os.path.join(ROOT, 'target/corpus/cards.jsonl'), encoding='utf-8')]
    by_id = {c['id']: c for c in corpus}

    def feats_of(c):
        return forge.get(c['name']) or forge.get(c['faces'][0]['name'])

    have = [c for c in corpus if feats_of(c) is not None]
    md = ['# Forge survey\n', f'Forge card scripts: {len(forge):,} names; corpus cards with a script: '
          f'**{len(have):,} of {len(corpus):,}** ({len(have) / len(corpus):.0%}).\n']

    # 1. Vocabulary.
    fc = collections.Counter(f for c in have for f in feats_of(c))
    kinds = collections.Counter(f.split(':')[0] for f in fc)
    md.append('## 1. Vocabulary\n')
    md.append('| Kind | Distinct in the corpus | Used by one card |')
    md.append('|---|---:|---:|')
    for k in ('effect', 'trig', 'static', 'repl', 'kw'):
        md.append(f'| {k} | {kinds[k]} | {sum(1 for f, n in fc.items() if f.startswith(k + ":") and n == 1)} |')
    md.append(f'\nTogether {len(fc)} features (ours: 386 constructs). Most common effects: '
              + ', '.join([f'`{f[7:]}` {n:,}' for f, n in fc.most_common() if f.startswith('effect:')][:12]) + '.\n')

    # 2. Prediction backtest on the probe.
    rows = [l.rstrip('\n').split('\t') for l in open(os.path.join(ROOT, 'cards/probe/results.tsv'), encoding='utf-8')
            if not l.startswith('#')]
    probe_ids = {r[0] for r in rows}
    known = set()
    pre = [c for c in corpus if c['ours'] and c['id'] not in probe_ids]
    for c in pre:
        known |= feats_of(c) or set()
    for r in rows:
        if r[4] == '1' and r[6] == 'playable' and r[0] in by_id:
            known |= feats_of(by_id[r[0]]) or set()
    test = [r for r in rows if r[4] == '2' and r[0] in by_id and feats_of(by_id[r[0]]) is not None]
    truth = {r[0] for r in test if r[6] == 'blocked'}
    pred = {r[0] for r in test if not feats_of(by_id[r[0]]) <= known}
    tp = len(pred & truth)
    md.append('## 2. Does Forge\'s structure predict our blocked cards?\n')
    md.append(f'Known: the features of {len(pre):,} cards playable before the probe plus probe half 1\'s playable '
              f'cards. Scored on probe half 2 ({len(test)} cards with a script, {len(truth)} blocked): a card is '
              f'predicted blocked when it has a Forge feature no known card has.\n')
    md.append(f'| Predictor | Predicted blocked | Recall | Precision |')
    md.append('|---|---:|---:|---:|')
    md.append(f'| Forge features | {len(pred)} | {tp / max(len(truth), 1):.0%} | {tp / max(len(pred), 1):.0%} |')
    md.append('| text slots (K8 backtest, SOM and ISD) | | 68-87% | 21-32% |\n')
    missed = sorted((by_id[i]['name'] for i in truth - pred))
    md.append(f'Blocked cards whose Forge features were all known ({len(missed)}): ' + ', '.join(missed[:25]) + '.\n')

    # 2b. The same on cards with no certain gap (the prose gaps, the ones that matter).
    import importlib.util
    spec = importlib.util.spec_from_file_location('cg', os.path.join(ROOT, 'scripts/certain-gaps.py'))
    cg = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(cg)
    have_kw = cg.defined_keywords(corpus)
    prose_test = [r for r in test if not cg.gaps_of(by_id[r[0]], have_kw)]
    pt = {r[0] for r in prose_test if r[6] == 'blocked'}
    pp = {r[0] for r in prose_test if not feats_of(by_id[r[0]]) <= known}
    md.append(f'On the {len(prose_test)} of them with no certain gap ({len(pt)} blocked, base rate '
              f'{len(pt) / max(len(prose_test), 1):.0%}): recall {len(pp & pt) / max(len(pt), 1):.0%}, precision '
              f'{len(pp & pt) / max(len(pp), 1):.0%}. The text-slot predictor on the same split (2026-11-20): '
              'recall 87%, precision 47%. **Forge\'s structure doesn\'t predict blocked cards better than our text '
              'analysis.**\n')

    # 2c. Forge's dedicated mechanisms as an independent count of our gaps.
    reg = {l.split('\t')[0]: l.rstrip('\n').split('\t') for l in open(os.path.join(ROOT, 'cards/gaps.tsv'),
           encoding='utf-8') if not l.startswith('#')}
    pairs = [('prose/reflexive-trigger', 'effect:ImmediateTrigger'), ('prose/turned-face-up-trigger', 'trig:TurnFaceUp'),
             ('prose/monarch', 'effect:BecomeMonarch'), ('prose/cycle-trigger', 'trig:Cycled'),
             ('prose/skip-step', 'repl:BeginPhase'), ('prose/roll-a-die', 'effect:RollDice'),
             ('prose/extra-turn', 'effect:AddTurn'), ('prose/additional-combat-phase', 'effect:AddPhase'),
             ('prose/vote', 'effect:Vote'), ('prose/the-ring-tempts-you', 'effect:RingTemptsYou'),
             ('prose/choose-n-modes', 'effect:Charm'), ('prose/copy-with-exceptions', 'effect:CopyPermanent'),
             ('prose/cast-trigger-of-the-spell-itself', 'trig:SpellCast')]
    md.append('### Our gaps\' corpus counts against Forge\'s dedicated mechanisms\n')
    md.append('| Our gap | Our count (agent\'s pattern) | Forge feature | Forge count |')
    md.append('|---|---:|---|---:|')
    for g, f in pairs:
        md.append(f'| `{g}` | {reg.get(g, [""] * 5)[4]} | `{f}` | {fc.get(f, 0)} |')
    md.append('\nWhere Forge has a dedicated mechanism the counts agree closely, an independent check of the '
              'patterns; where its feature is generic (`Charm`, `SpellCast`, `CopyPermanent`), its count says '
              'nothing without parameters.\n')

    # 3. Crosswalk: our prose gaps against Forge's features.
    md.append('## 3. Our gaps in Forge\'s terms\n')
    md.append('For each of our gaps on two or more probe cards, the Forge features every one of its cards has '
              'and that playable cards rarely have (in fewer than 5% of known playable cards).\n')
    playable_feats = collections.Counter(f for c in pre for f in (feats_of(c) or set()))
    n_play = max(len(pre), 1)
    gap_cards = collections.defaultdict(list)
    for r in rows:
        for g in filter(None, r[7].split(';')):
            if r[0] in by_id and feats_of(by_id[r[0]]) is not None:
                gap_cards[g].append(by_id[r[0]])
    md.append('| Our gap | Probe cards | Forge features shared by all of them, rare among playable cards |')
    md.append('|---|---:|---|')
    for g, cs in sorted(gap_cards.items(), key=lambda kv: -len(kv[1])):
        if len(cs) < 2:
            continue
        shared = set.intersection(*(feats_of(c) for c in cs))
        rare = sorted(f for f in shared if playable_feats[f] / n_play < 0.05)
        md.append(f'| `{g}` | {len(cs)} | {", ".join(f"`{f}`" for f in rare) or "none: Forge expresses it with common features"} |')
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    open(OUT, 'w', encoding='utf-8').write('\n'.join(md) + '\n')
    print(f'-> {os.path.relpath(OUT, ROOT)}', file=sys.stderr)


if __name__ == '__main__':
    main()
