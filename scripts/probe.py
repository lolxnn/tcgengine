#!/usr/bin/env python3
"""K8 T5, the probe runner: a stratified random sample of the corpus, converted by agents that
can't change the language, as the measurement of what the engine supports.
(standard library only; docs/archive/plans/k8-corpus-analysis.md §2, §3)

    scripts/probe.py draw [--seed N]        draw the sample (once): cards/probe/sample.tsv
    scripts/probe.py import                 write cards/raw and cards/rulings for the sample
    scripts/probe.py prompt BATCH [--dup]   the instructions for the agent converting BATCH (--dup:
                                            a second, independent conversion, for agreement)
    scripts/probe.py agreement              how far two conversions of the same batch agree (M1)
    scripts/probe.py collect                check every sample card, read the reports, validate,
                                            write cards/probe/results.tsv and target/corpus/probe.tsv
    scripts/probe.py cost BATCH TOKENS SECONDS   record what converting BATCH cost
    scripts/probe.py status                 progress by half, probe and era

The sample (plan §3). Probe A: 320 cards with no certain gap, in proportion to the corpus by era,
at least 30 per era. Probe B: 85 cards with a certain gap (scripts/certain-gaps.py), at least 8
per era, to see how often they also have prose gaps. Cards we play and quarantined cards are
left out. Within each stratum (probe, era) the cards are shuffled with the seed and split into
half 1 and half 2: half 1's estimates are predictions for half 2. Each half is cut into batches
of about 20 similar cards (by card type, then mana cost), one agent each.

Files (cards/probe/, committed: they are the truth the estimates are measured on):
  sample.tsv      oracle_id, name, probe, era, half, batch (the seed is in the header)
  reports/BATCH.json   an agent's report (the format is in `prompt`)
  results.tsv     per card: outcome (playable | blocked | missing), gap ids (separated by `;`: an id
                  may contain spaces, keyword/cumulative upkeep), checked status
  costs.tsv       per batch: tokens, seconds, cards
"""
import collections, importlib.util, json, os, random, re, subprocess, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import corpus  # noqa: E402

ROOT = corpus.ROOT
DIR = os.path.join(ROOT, 'cards/probe')
SAMPLE = os.path.join(DIR, 'sample.tsv')
RESULTS = os.path.join(DIR, 'results.tsv')
COSTS = os.path.join(DIR, 'costs.tsv')
REPORTS = os.path.join(DIR, 'reports')
TCG = os.path.join(ROOT, 'target/release/tcg')
SIZE = {'A': (320, 30), 'B': (85, 8)}  # (cards, floor per era)
BATCH = 20


def _load(name, path):
    spec = importlib.util.spec_from_file_location(name, os.path.join(ROOT, path))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def stem(card):
    return f'{re.sub(r"[^a-z0-9]+", "-", card["name"].lower()).strip("-")}--{card["id"]}'


def read_sample():
    if not os.path.exists(SAMPLE):
        sys.exit('no sample yet: scripts/probe.py draw')
    rows = []
    for line in open(SAMPLE, encoding='utf-8'):
        if line.startswith('#') or not line.strip():
            continue
        oid, name, probe, era, half, batch = line.rstrip('\n').split('\t')
        rows.append({'id': oid, 'name': name, 'probe': probe, 'era': era, 'half': int(half), 'batch': batch})
    return rows


def allocate(counts, total, floor):
    """Proportional allocation with a floor per stratum, summing to `total`."""
    n = sum(counts.values())
    alloc = {k: max(floor, round(total * v / n)) for k, v in counts.items()}
    while sum(alloc.values()) != total:  # take from or give to the largest stratum
        big = max(alloc, key=lambda k: counts[k])
        alloc[big] += 1 if sum(alloc.values()) < total else -1
    return alloc


def draw(seed):
    if os.path.exists(SAMPLE):
        sys.exit(f'{os.path.relpath(SAMPLE, ROOT)} exists: the sample is drawn once (plan §3)')
    cg = _load('certain_gaps', 'scripts/certain-gaps.py')
    gaps = _load('gaps', 'scripts/gaps.py')
    cards = corpus.load()
    have = cg.defined_keywords(cards)
    quarantined = {oid for r in gaps.read().values() if r['status'] == 'quarantine'
                   for oid in r['blocked'].split(',') if oid}
    pool = collections.defaultdict(list)
    for c in cards:
        if c['ours'] or c['id'] in quarantined:
            continue
        pool[('B' if cg.gaps_of(c, have) else 'A', c['era'])].append(c)
    rng = random.Random(seed)
    rows = []
    for probe, (total, floor) in SIZE.items():
        alloc = allocate({e: len(v) for (p, e), v in pool.items() if p == probe}, total, floor)
        for era, k in sorted(alloc.items()):
            picked = rng.sample(sorted(pool[(probe, era)], key=lambda c: c['id']), k)
            for i, c in enumerate(picked):
                rows.append({'card': c, 'probe': probe, 'era': era, 'half': 1 if i < (k + 1) // 2 else 2})

    def similar(r):
        t = r['card']['type_line'].split('—')[0]
        main = next((x for x in ('Creature', 'Planeswalker', 'Instant', 'Sorcery', 'Artifact', 'Enchantment',
                                 'Land', 'Battle') if x in t), 'Other')
        return (main, r['card']['mana_cost'], r['card']['name'])
    for half in (1, 2):
        mine = sorted((r for r in rows if r['half'] == half), key=similar)
        n_batches = max(1, round(len(mine) / BATCH))
        for i, r in enumerate(mine):
            r['batch'] = f'h{half}-{1 + i * n_batches // len(mine):02d}'
    os.makedirs(REPORTS, exist_ok=True)
    with open(SAMPLE, 'w', encoding='utf-8') as f:
        f.write(f'# K8 probe sample, seed {seed} (scripts/probe.py draw; docs/archive/plans/k8-corpus-analysis.md §3)\n')
        f.write('# oracle_id\tname\tprobe\tera\thalf\tbatch\n')
        for r in sorted(rows, key=lambda r: (r['batch'], r['card']['name'])):
            c = r['card']
            f.write(f'{c["id"]}\t{c["name"]}\t{r["probe"]}\t{r["era"]}\t{r["half"]}\t{r["batch"]}\n')
    print(f'{len(rows)} cards, seed {seed} -> {os.path.relpath(SAMPLE, ROOT)}', file=sys.stderr)
    status()


def import_sample():
    imp = _load('scryfall_import', 'scripts/scryfall-import.py')
    want = {r['id'] for r in read_sample()}
    bulk = {imp.oracle_id(c): c for c in corpus.scryfall_bulk.records('oracle_cards') if imp.oracle_id(c) in want}
    rulings = imp.rulings_by_oracle_id()
    by_id = {c['id']: c for c in corpus.load() if c['id'] in want}
    written = kept = 0
    for oid in sorted(want):
        s = stem(by_id[oid])
        raw = os.path.join(ROOT, 'cards/raw', s + '.txt')
        if os.path.exists(raw):
            kept += 1
            continue
        with open(raw, 'w', encoding='utf-8') as f:
            f.write(imp.raw_text(bulk[oid]))
        rs = sorted(rulings.get(oid, []), key=lambda r: (r['published_at'], r['comment']))
        if rs:
            with open(os.path.join(ROOT, 'cards/rulings', s + '.txt'), 'w', encoding='utf-8') as f:
                f.write(f'name: {by_id[oid]["name"]}\noracle_id: {oid}\nsource: Scryfall rulings API\n\n')
                for r in rs:
                    f.write(f'- {r["published_at"]} ({r["source"]}): {r["comment"]}\n')
        written += 1
    print(f'{written} raw files written, {kept} already there (0 API requests)', file=sys.stderr)


PROMPT = """You are a batch conversion agent for the K8 probe (docs/archive/plans/k8-corpus-analysis.md). Your
conversions measure what the card language supports today, so the rules below matter more than
converting every card.

Read `.claude/skills/card-conversion/SKILL.md` first and follow it. In particular:
- **Never change the language**: don't edit cards/prelude.card, Rust code, or any file except the
  .card files of your batch and your report. Other agents work in parallel.
- **Never approximate.** A card you can't express exactly is blocked, not written.
- Check each file with `./target/release/tcg check {out_dir}/<stem>.card` (already built). Don't
  build anything (no `cargo build`, `cargo test`, `cargo run`); `cargo cr` for rules lookups is
  fine and expected. A card counts as converted only when it reports `playable`. If it doesn't,
  delete the file and report the card blocked.{dup_note}
- Find how to say things with `scripts/constructs.py --find NAME`, `target/corpus/constructs.tsv`,
  and by grepping converted cards' Oracle comments.

Your batch, {batch} ({n} cards). The input of each is `cards/raw/<stem>.txt` (rulings, when there
are any, in `cards/rulings/<stem>.txt`); the output is `{out_dir}/<stem>.card`:
{cards}

For a blocked card, name **every** missing construct, not only the first one you hit: once you
find one, keep reading the card as if that construct existed, and list every further gap the same
way. A card marked "known gap" below is blocked by it for sure: report that id, don't try to
write the card, and spend your effort on finding its *other* gaps (none is a valid answer).
Whenever you say part of a blocked card *can* be written, prove it: write that part in a scratch
file under `target/probe-scratch/{report}/` and check it with `tcg check` (a claim that a part
composes, unchecked, is how gaps get missed). Use the id
from `cards/gaps.tsv` (`scripts/gaps.py list`) when one fits; otherwise `"id": "NEW"`, with:
- `proposed_id`: `prose/<rules-concept-in-kebab-case>`, named after the rules concept (not the
  card), so the same gap found by another agent can be merged;
- `construct`: what's missing, in rules terms; `rule`: its CR rule (look it up with `cargo cr`);
- `pattern`: a case-insensitive regex over Oracle text matching cards with the same template.
  Check it against the whole corpus, not only `cards/raw`: count the matches in
  `target/corpus/cards.jsonl` (one JSON card per line, its text in `faces[].oracle_text`), and
  look at a few to see that they really share the gap. Put the count in `corpus_matches`.

When you're done, write `cards/probe/reports/{report}.json`, exactly in this shape:
{{
  "batch": "{batch}",
  "cards": [
    {{"oracle_id": "…", "name": "…", "outcome": "playable"}},
    {{"oracle_id": "…", "name": "…", "outcome": "blocked",
     "gaps": [{{"id": "keyword/cycling", "sentence": "the Oracle sentence it blocks"}},
              {{"id": "NEW", "proposed_id": "prose/…", "construct": "…", "rule": "…", "pattern": "…",
               "corpus_matches": 0, "sentence": "…"}}]}}
  ],
  "prelude_proposals": ["(defverb …) — cards that would use it"],
  "doubts": ["Card Name: the reading of the rules a reviewer should check"]
}}
Every card of the batch appears once. Your final message: the counts (playable, blocked) and the
gaps you found most often.
"""


DUP_NOTE = """
- **You are the second, independent conversion of this batch** (it measures how far two agents
  agree, plan M1). Write your files only in `{out_dir}/`, never in `cards/oracle/`, and don't
  look at `cards/oracle/` files or `cards/probe/reports/` for the cards of this batch. When you
  grep converted cards for phrasing, exclude this batch's stems (`grep … | grep -v -f` a list of
  them): earlier second runs saw the first run's files by accident that way."""


def dup_dir(batch):
    return os.path.join(ROOT, 'target/probe-dup', batch)


def prompt(batch, dup=False):
    rows = [r for r in read_sample() if r['batch'] == batch]
    if not rows:
        sys.exit(f'no batch {batch}')
    cards = corpus.load()
    by_id = {c['id']: c for c in cards}
    cg = _load('certain_gaps', 'scripts/certain-gaps.py')
    have = cg.defined_keywords(cards)

    def line(r):
        known = ', '.join(f'{k}/{n}' for k, n in cg.gaps_of(by_id[r['id']], have))
        return f'- {r["name"]}: `{stem(by_id[r["id"]])}`' + (f' (known gap: {known})' if known else '')
    out_dir = os.path.relpath(dup_dir(batch), ROOT) if dup else 'cards/oracle'
    if dup:
        os.makedirs(dup_dir(batch), exist_ok=True)
    print(PROMPT.format(batch=batch, n=len(rows), cards='\n'.join(line(r) for r in rows), out_dir=out_dir,
                        report=batch + ('-dup' if dup else ''),
                        dup_note=DUP_NOTE.format(out_dir=out_dir) if dup else ''))


def check(stems, where=None):
    """stem -> `playable`, `gated: …` or an error, from `tcg check` on the files that exist."""
    files = [os.path.join(where or os.path.join(ROOT, 'cards/oracle'), s + '.card') for s in stems]
    files = [f for f in files if os.path.exists(f)]
    out = {}
    if not files:
        return out
    if not os.path.exists(TCG):
        sys.exit('build first: cargo build --release -p tcg-cli')
    run = subprocess.run([TCG, 'check', *files], capture_output=True, text=True, cwd=ROOT)
    for line in run.stdout.splitlines():
        path, _, rest = line.partition(': ')
        s = os.path.basename(path)[:-5]
        status = rest.split(': ', 1)[1] if rest.count(': ') and not rest.startswith('error') else rest
        if s not in out or not out[s].startswith(('error', 'gated')):
            out[s] = status
    return out


def vanilla(s):
    """`playable (vanilla)` for a card with no rules text: it needs no .card file."""
    raw = os.path.join(ROOT, 'cards/raw', s + '.txt')
    text = open(raw, encoding='utf-8').read() if os.path.exists(raw) else ''
    if 'layout: normal' in text and 'oracle_text: (none)' in text \
            and not os.path.exists(os.path.join(ROOT, 'cards/oracle', s + '.card')):
        return 'playable (vanilla)'
    return ''


def collect():
    sample = read_sample()
    by_id = {c['id']: c for c in corpus.load()}
    gapreg = _load('gaps', 'scripts/gaps.py')
    gaps, al = gapreg.read(), gapreg.aliases()
    reports, problems = {}, []
    for f in sorted(os.listdir(REPORTS)) if os.path.isdir(REPORTS) else []:
        if f.endswith('.json') and not f.endswith('-dup.json'):
            try:
                rep = json.load(open(os.path.join(REPORTS, f), encoding='utf-8'))
            except json.JSONDecodeError as e:
                problems.append(f'{f}: not valid JSON ({e})')
                continue
            for c in rep.get('cards', []):
                reports[c.get('oracle_id')] = c
    checked = check([stem(by_id[r['id']]) for r in sample])
    rows = []
    for r in sample:
        s = stem(by_id[r['id']])
        rep = reports.get(r['id'])
        chk = checked.get(s, '') or vanilla(s)
        if rep is None:
            outcome, ids = 'missing', []
        else:
            outcome = rep.get('outcome', '')
            # A new gap is named by its proposed id; a report from before proposed ids (the
            # pilot) by its description, made one token (the results file splits on spaces).
            # Canonical registry ids (cards/gap-aliases.tsv); a new gap not merged yet is NEW:key.
            ids = list(dict.fromkeys(gapreg.canonical(g, al) if gapreg.canonical(g, al) in gaps
                                     else 'NEW:' + gapreg.canonical(g, al) for g in rep.get('gaps', [])))
            if outcome == 'playable' and chk not in ('playable', 'playable (vanilla)'):
                problems.append(f'{r["name"]}: reported playable, but tcg check says {chk or "no file"}')
            if outcome == 'blocked':
                if chk:
                    problems.append(f'{r["name"]}: reported blocked, but {s}.card exists ({chk})')
                if not ids:
                    problems.append(f'{r["name"]}: blocked with no gap named')
                for g in rep.get('gaps', []):
                    if g.get('id') != 'NEW' and gapreg.canonical(g, al) not in gaps:
                        problems.append(f'{r["name"]}: gap id {g.get("id")!r} is not in cards/gaps.tsv')
                    if g.get('id') == 'NEW' and not g.get('pattern'):
                        problems.append(f'{r["name"]}: NEW gap without a pattern')
            if outcome not in ('playable', 'blocked'):
                problems.append(f'{r["name"]}: outcome {outcome!r}')
        rows.append((r, outcome, ids, chk))
    with open(RESULTS, 'w', encoding='utf-8') as f:
        f.write('# oracle_id\tname\tprobe\tera\thalf\tbatch\toutcome\tgaps\tchecked  (scripts/probe.py collect)\n')
        for r, outcome, ids, chk in rows:
            f.write(f'{r["id"]}\t{r["name"]}\t{r["probe"]}\t{r["era"]}\t{r["half"]}\t{r["batch"]}\t{outcome}\t'
                    f'{";".join(ids)}\t{chk}\n')
    os.makedirs(corpus.OUT, exist_ok=True)
    with open(os.path.join(corpus.OUT, 'probe.tsv'), 'w', encoding='utf-8') as f:
        f.write(open(RESULTS, encoding='utf-8').read())
    for p in problems:
        print('problem:', p)
    print(f'{len(rows)} sample cards, {len(reports)} reported, {len(problems)} problems -> '
          f'{os.path.relpath(RESULTS, ROOT)}', file=sys.stderr)
    status()
    return not problems


def agreement():
    """M1, instrument check: for each batch converted twice, how far the two agents agree.
    Outcome agreement and Cohen's kappa on playable versus blocked; for cards both call blocked,
    the share with the same set of gap ids (NEW gaps compared by proposed id). The second
    conversion's playable claims are checked with `tcg check` on its own files."""
    def load(name):
        path = os.path.join(REPORTS, name + '.json')
        return {c['oracle_id']: c for c in json.load(open(path, encoding='utf-8')).get('cards', [])} \
            if os.path.exists(path) else None
    gapreg = _load('gaps', 'scripts/gaps.py')
    al = gapreg.aliases()

    def ids(c):
        # Canonical ids (cards/gap-aliases.tsv): two names for one gap aren't a disagreement.
        return {gapreg.canonical(g, al) for g in c.get('gaps', [])}
    by_id = {c['id']: c for c in corpus.load()}
    pairs = []
    for f in sorted(os.listdir(REPORTS)):
        if not f.endswith('-dup.json'):
            continue
        batch = f[:-len('-dup.json')]
        a, b = load(batch), load(batch + '-dup')
        if a is None or b is None:
            continue
        checked = check([stem(by_id[o]) for o in b if o in by_id], where=dup_dir(batch))
        for o in a.keys() & b.keys():
            ok = b[o].get('outcome') != 'playable' or checked.get(stem(by_id[o])) == 'playable' or vanilla(stem(by_id[o]))
            if not ok:
                print(f'problem: {b[o].get("name")}: the second conversion says playable, tcg check disagrees')
            pairs.append((batch, a[o], b[o]))
    if not pairs:
        print('no batch converted twice yet')
        return
    n = len(pairs)
    pa = [x[1].get('outcome') == 'playable' for x in pairs]
    pb = [x[2].get('outcome') == 'playable' for x in pairs]
    agree = sum(x == y for x, y in zip(pa, pb)) / n
    p1, p2 = sum(pa) / n, sum(pb) / n
    chance = p1 * p2 + (1 - p1) * (1 - p2)
    kappa = (agree - chance) / (1 - chance) if chance < 1 else 1.0
    both = [(x, y) for _, x, y in pairs if x.get('outcome') == 'blocked' and y.get('outcome') == 'blocked']
    same = sum(ids(x) == ids(y) for x, y in both)
    print(f'{n} cards converted twice: outcome agreement {agree:.0%}, kappa {kappa:.2f} (stop below about 0.6)')
    if both:
        print(f'{len(both)} blocked by both: same gap ids for {same} ({same / len(both):.0%}; stop below about 70%)')
    for batch, x, y in pairs:
        if x.get('outcome') != y.get('outcome') or (x.get('outcome') == 'blocked' and ids(x) != ids(y)):
            print(f'  {batch} {x.get("name")}: {x.get("outcome")} {sorted(ids(x))} | {y.get("outcome")} {sorted(ids(y))}')


def cost(batch, tokens, seconds):
    n = sum(1 for r in read_sample() if r['batch'] == batch.removesuffix('-dup'))
    have = open(COSTS, encoding='utf-8').read().splitlines() if os.path.exists(COSTS) else \
        ['# batch\ttokens\tseconds\tcards']
    have = [l for l in have if not l.startswith(batch + '\t')] + [f'{batch}\t{tokens}\t{seconds}\t{n}']
    open(COSTS, 'w', encoding='utf-8').write('\n'.join(have) + '\n')


def status():
    sample = read_sample()
    outcome = {}
    if os.path.exists(RESULTS):
        for line in open(RESULTS, encoding='utf-8'):
            if not line.startswith('#') and line.strip():
                f = line.rstrip('\n').split('\t')
                outcome[f[0]] = f[6]
    table = collections.defaultdict(collections.Counter)
    for r in sample:
        table[(r['half'], r['probe'], r['era'])][outcome.get(r['id'], 'missing')] += 1
    print('half probe era         cards  playable blocked missing')
    for k in sorted(table):
        c = table[k]
        print(f'{k[0]:>4} {k[1]:>5} {k[2]:12} {sum(c.values()):5} {c["playable"]:9} {c["blocked"]:7} {c["missing"]:7}')
    batches = collections.Counter(r['batch'] for r in sample)
    print(f'{len(batches)} batches: ' + ', '.join(f'{b} ({n})' for b, n in sorted(batches.items())))


def main():
    a = sys.argv[1:]
    if not a:
        sys.exit(__doc__)
    if a[0] == 'draw':
        draw(int(a[a.index('--seed') + 1]) if '--seed' in a else 20261119)
    elif a[0] == 'import':
        import_sample()
    elif a[0] == 'prompt':
        prompt(a[1], dup='--dup' in a)
    elif a[0] == 'agreement':
        agreement()
    elif a[0] == 'collect':
        sys.exit(0 if collect() else 1)
    elif a[0] == 'cost':
        cost(a[1], a[2], a[3])
    elif a[0] == 'status':
        status()
    else:
        sys.exit(__doc__)


if __name__ == '__main__':
    main()
