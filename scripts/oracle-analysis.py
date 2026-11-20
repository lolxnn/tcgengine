#!/usr/bin/env python3
"""A meta-analysis of all Oracle text in scope: which building blocks does Magic use, how often,
and which do we already cover? (standard library only)

    scripts/oracle-analysis.py [--out DIR] [--top N]

Input: Scryfall's oracle_cards bulk file (scripts/scryfall_bulk.py: cached, git-ignored),
filtered to `game:paper (legal:vintage OR restricted:vintage)`. Every card's Oracle text is split into
ability lines and sentences (reminder text removed, quoted granted abilities analysed as abilities
of their own), normalized (the card's own name and "this creature" -> ~, numbers -> N, mana ->
{M}, colors -> COLOR, card types -> TYPE, subtypes -> SUBTYPE), and decomposed along slots that
mirror the IR:

  kind        keyword / activated / loyalty / triggered / static / spell / chapter / level
  keyword     each keyword (Scryfall's parsed list)
  ability-word  the ability word (207.2c) before an em dash
  trigger     the event of a triggered ability (When/Whenever/At …,)
  condition   as long as … / if … / only if … / unless …
  cost        each part of an activation cost
  target      what a `target …` phrase describes
  verb        the effect verbs (a fixed lexicon) and, for the rest, each clause's first words
  duration    until end of turn / until your next turn / for as long as / this turn …
  rule        restrictions (can't …), requirements (… if able), permissions (may cast … from,
              as though), replacements (would … instead, enters with), prevention
  layer       gets +N/+N, base power and toughness, becomes a …, gains/has/loses …, copy of

Coverage: a slot value is "covered" when a card we play (cards/oracle, plus vanilla and basic
cards in cards/raw) uses it. Output: one TSV per slot (value, cards, covered, examples) and
summary.md, in --out (default target/corpus/).
"""
import collections, glob, os, re, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import scryfall_bulk  # noqa: E402
import corpus  # noqa: E402

_PAPER = None

ROOT = scryfall_bulk.ROOT

COLORS = ['white', 'blue', 'black', 'red', 'green', 'colorless', 'multicolored', 'monocolored']
TYPES = ['artifact', 'battle', 'creature', 'enchantment', 'instant', 'land', 'planeswalker', 'sorcery',
         'kindred', 'tribal', 'permanent', 'spell', 'card']
# Effects, as patterns over a normalized sentence (the IR's verbs and keyword actions).
EFFECTS = [
    ('destroy', r'\bdestroys? '),
    ('exile', r'\bexiles? '),
    ('return to hand', r"\breturns? [^.]*? to (?:its|their|your) (?:owner'?s'? )?hands?"),
    ('return to battlefield', r'\breturns? [^.]*? (?:to|onto) the battlefield'),
    ('put onto battlefield', r'\bputs? [^.]*? onto the battlefield'),
    ('put counters', r'\bputs? [^.]*?counters? on'),
    ('remove counters', r'\bremoves? [^.]*?counters? from'),
    ('put into a zone', r'\bputs? [^.]*? (?:into|on (?:top|the bottom) of) '),
    ('draw', r'\bdraws? '),
    ('discard', r'\bdiscards? '),
    ('mill', r'\bmills? '),
    ('create token', r'\bcreates? '),
    ('deal damage', r'\bdeals? [^.]*?damage'),
    ('gain life', r'\bgains? [^.]*?\blife\b'),
    ('lose life', r'\bloses? [^.]*?\blife\b'),
    ('gain control', r'\bgains? control of|\bexchange control'),
    ('tap', r'\btaps? (?:target|all|each|up to|it|that|~|those|another|n |enchanted|equipped|them)'),
    ('untap', r'\buntaps? (?:target|all|each|up to|it|that|~|those|another|n )'),
    ('search library', r'\bsearch(?:es)? [^.]*?library'),
    ('reveal', r'\breveals? '),
    ('look at', r'\blooks? at '),
    ('shuffle', r'\bshuffles?\b'),
    ('copy spell', r'\bcop(?:y|ies) (?:target|that|it|the next|each)'),
    ('counter spell', r'\bcounter (?:target|that|it|all|each|up to|the next)'),
    ('sacrifice', r'\bsacrifices? '),
    ('regenerate', r'\bregenerate'),
    ('fight', r'\bfights? '),
    ('attach', r'\battach '),
    ('scry', r'\bscry '),
    ('surveil', r'\bsurveil '),
    ('prevent damage', r'\bprevent '),
    ('transform', r'\btransforms? '),
    ('proliferate', r'\bproliferate'),
    ('investigate', r'\binvestigate'),
    ('explore', r'\bexplores?\b'),
    ('add mana', r'\badds? (?:\{|n mana|x mana|one mana|mana|an amount)'),
    ('pay', r'\bpays? '),
    ('cast / play', r'\b(?:you may )?(?:cast|play) (?:it|that|them|target|a copy|cards?|spells?|lands?|the exiled|an additional)'),
    ('copy object', r'\bcopy of '),
    ('double', r'\bdoubles? '),
    ('switch p/t', r'\bswitch '),
    ('skip', r'\bskips? '),
    ('extra turn', r'\bextra turn'),
    ('extra combat', r'\badditional combat'),
    ('phase out', r'\bphases? out'),
    ('vote', r'\bvotes? '),
    ('goad', r'\bgoad'),
    ('monarch / initiative', r'\bthe monarch|\bthe initiative'),
    ('player counters', r'\byou get \{M\}|\bgets? (?:n|an?|x) (?:poison|experience|rad|energy)|\bpoison counters?'),
    ('emblem', r'\bemblem'),
    ('choose', r'\bchooses? '),
    ('flip / roll', r'\bflips? a coin|\brolls? (?:a|n|one) '),
    ('pt change', r'\bgets? [+-]?(?:p/t|n/n|x/x)|\bget [+-]'),
    ('grant ability', r'\b(?:gains?|has|have) (?:quoted|[a-z]+(?: and [a-z]+)?\b(?= until| as long|\.|$|,))'),
    ('lose abilities', r'\bloses? (?:all abilities|[a-z]+(?= until|\.|$|,))'),
]
EFFECT_RXS = [(n, re.compile(r, re.I)) for n, r in EFFECTS]


def in_scope(c):
    """The corpus scope (corpus.SCOPE)."""
    global _PAPER
    if _PAPER is None:
        _PAPER = corpus.paper_ids()
    return corpus.in_scope(c, _PAPER)


def faces(c):
    if c.get('card_faces') and not c.get('oracle_text'):
        return [(f.get('name', c['name']), f.get('oracle_text', ''), f.get('type_line', '')) for f in c['card_faces']]
    return [(c['name'], c.get('oracle_text', ''), c.get('type_line', ''))]


class Normalizer:
    def __init__(self, subtypes):
        st = sorted(subtypes, key=len, reverse=True)
        self.subtype_rx = re.compile(r'\b(?:' + '|'.join(re.escape(s) for s in st) + r')s?\b') if st else None
        self.color_rx = re.compile(r'\b(?:' + '|'.join(COLORS) + r')\b', re.I)
        self.type_rx = re.compile(r'\b(?:non)?(?:' + '|'.join(TYPES) + r')s?\b', re.I)

    def self_refs(self, text, name):
        names = {name}
        if ',' in name:
            names.add(name.split(',')[0])
        if ' of ' in name:
            names.add(name.split(' of ')[0])
        for n in sorted(names, key=len, reverse=True):
            text = text.replace(n, '~')
        text = re.sub(r'\bthis (?:creature|artifact|enchantment|land|permanent|spell|card|planeswalker|'
                      r'equipment|aura|vehicle|token|siege|battle|saga|class|case|room|source|ability)\b',
                      '~', text, flags=re.I)
        return text

    def __call__(self, s):
        s = s.replace('{T}', 'TAPSYM').replace('{Q}', 'UNTAPSYM')
        s = re.sub(r'(?:\{[^}]+\})+', '{M}', s)
        s = re.sub(r'(?<![\w/])[+-]?\d+/[+-]?\d+', 'P/T', s)
        s = re.sub(r'\b\d+\b', 'N', s)
        s = re.sub(r'\b(?:one|two|three|four|five|six|seven|eight|nine|ten|twice|thrice)\b', 'N', s, flags=re.I)
        if self.subtype_rx:
            s = self.subtype_rx.sub('SUBTYPE', s)
        s = self.color_rx.sub('COLOR', s)
        s = self.type_rx.sub(lambda m: 'nonTYPE' if m.group(0).lower().startswith('non') else 'TYPE', s)
        s = re.sub(r'\s+', ' ', s).strip()
        s = s.lower().replace('subtype', 'SUBTYPE').replace('color', 'COLOR').replace('type', 'TYPE')
        return s.replace('tapsym', '{T}').replace('untapsym', '{Q}').replace('{m}', '{M}')


def split_quoted(text):
    """Replace quoted granted abilities by QUOTED; return the text and the quoted abilities."""
    quoted = re.findall(r'"([^"]+)"', text)
    return re.sub(r'"[^"]+"', 'QUOTED', text), quoted


def sentences(line):
    parts = re.split(r'(?<=[.!])\s+(?=[A-Z~•])', line)
    return [p.strip() for p in parts if p.strip()]


TRIGGER_RX = re.compile(r'^(When|Whenever|At)\b([^,]*?)(?:,|$)')
COND_RXS = [
    ('as long as', re.compile(r'\bas long as ([^,.]+)', re.I)),
    ('only if', re.compile(r'\bonly if ([^,.]+)', re.I)),
    ('unless', re.compile(r'\bunless ([^,.]+)', re.I)),
    ('if', re.compile(r'(?:^|[,.] |\b)if (?!able\b)([^,.]+)', re.I)),
]
DURATION_RX = re.compile(r'\b(until end of turn|until your next turn|until the end of your next turn|'
                         r'for as long as [^,.]+|this turn|until [^,.]+ leaves the battlefield|'
                         r'until end of combat|until the beginning of [^,.]+|for the rest of the game|'
                         r'each turn|each combat)\b', re.I)
RULE_RXS = [
    ('restriction', re.compile(r"\bcan't ((?:be )?\w+(?: (?:by|except|unless|or|as|more|more than|another|any|an?|n) [\w/]+)*)", re.I)),
    ('requirement', re.compile(r'\b(\w+(?: \w+)?) (?:each combat |this turn )?if able\b', re.I)),
    ('permission', re.compile(r'\b(you may (?:play|cast) [^,.]* from [^,.]+|as though [^,.]+|'
                              r'any time you could cast an instant)', re.I)),
    ('replacement', re.compile(r"\b(would [^,.]+?)(?:,|\.| instead)", re.I)),
    ('enters-with', re.compile(r'\b(enters? (?:the battlefield )?(?:tapped|with [^,.]+|as a copy of [^,.]+))', re.I)),
    ('prevention', re.compile(r'\b(prevent (?:all|the next N|that) [^,.]+)', re.I)),
    ('cost-change', re.compile(r'\b(costs? \{M\} (?:less|more)[^,.]*)', re.I)),
    ('timing', re.compile(r'\b(activate only [^,.]+|~ triggers only [^,.]+|cast ~ only [^,.]+|'
                          r'activate [^,.]* only [^,.]+)', re.I)),
    ('block-capacity', re.compile(r'\b(can block (?:an additional|any number of|only) [^,.]+)', re.I)),
    ('untap-restriction', re.compile(r"\b(doesn't untap [^,.]+)", re.I)),
    ('spend-restriction', re.compile(r'\b(spend this mana only [^,.]+)', re.I)),
]
LAYER_RXS = [
    ('copy', re.compile(r'\b(copy of [^,.]+)', re.I)),
    ('control', re.compile(r'\b(gain control of [^,.]+)', re.I)),
    ('type', re.compile(r'\b(becomes? (?:a|an) [^,.]+)', re.I)),
    ('ability', re.compile(r'\b((?:gains?|has|have|loses?) (?:quoted|all abilities|[a-z ]+?))(?= until| as long|\.|,|$| and )', re.I)),
    ('pt', re.compile(r'\b(gets? [+-]n/[+-]n|base power and toughness [^,.]+|power and toughness (?:are )?each equal to [^,.]+|'
                      r'gets? \+n/\+n for each [^,.]+|get [+-]n/[+-]n)', re.I)),
]
TARGET_RX = re.compile(r"\b((?:up to n |any number of |another |n )?target [^,.]+?)(?=,| and | or |\.|$| gets? | gains? | has | to | from | deals? | can't | with | until | on | onto | into | phases | becomes? | loses? | fights? | blocks | attacks )", re.I)


def analyse_ability(text, type_line, kw, norm, out, quoted_ok=True):
    """Fill `out` (slot -> set of values) from one ability's text."""
    text, quoted = split_quoted(text)
    if quoted_ok:
        for q in quoted:
            analyse_ability(q, type_line, kw, norm, out, quoted_ok=False)
    m = re.match(r'^([A-Z][\w\' ]+?) — (.*)$', text)
    if m and not re.match(r'^(?:Choose|[IVX]+)\b', m.group(1)):
        out['ability-word'].add(m.group(1).lower())
        text = m.group(2)
    words = [w.strip().lower() for w in re.split(r',\s*', text.rstrip('.'))]
    if words and all(any(w == k or w.startswith(k + ' ') for k in kw) for w in words):
        out['kind'].add('keyword')
        return
    if re.match(r'^[IVX]+(?:, [IVX]+)* — ', text):
        out['kind'].add('chapter')
        text = text.split(' — ', 1)[1]
    elif re.match(r'^LEVEL ', text):
        out['kind'].add('level')
        return
    elif re.match(r'^[+−-]?(?:\d+|X): ', text):
        out['kind'].add('loyalty')
        text = text.split(': ', 1)[1]
    elif TRIGGER_RX.match(text):
        out['kind'].add('triggered')
        t = TRIGGER_RX.match(text)
        event = norm(t.group(1) + t.group(2))
        out['trigger'].add(re.sub(r',? if .*$', '', event))
        text = text[t.end():]
    elif ': ' in text and not text.lower().startswith(('choose', 'as long as')) \
            and not re.search(r'\b(?:when|whenever|if)\b', text.split(': ', 1)[0], re.I):
        out['kind'].add('activated')
        cost, text = text.split(': ', 1)
        for part in re.split(r',\s*(?:and\s+)?', cost):
            out['cost'].add(norm(part))
    elif re.search(r'\b(?:Instant|Sorcery)\b', type_line):
        out['kind'].add('spell')
    else:
        out['kind'].add('static')
    for s in sentences(text):
        n = norm(s)
        before = sum(len(v) for v in out.values())
        for name, rx in COND_RXS:
            for c in rx.findall(n):
                out['condition'].add(f'{name} {c.strip()}')
        for d in DURATION_RX.findall(n):
            out['duration'].add(d.lower())
        for name, rx in RULE_RXS:
            for r in rx.findall(n):
                out['rule'].add(f'{name}: {r.strip()}')
        for name, rx in LAYER_RXS:
            for r in rx.findall(n):
                r = r.strip()
                if name == 'ability' and re.search(r'\b(?:life|control|counters?|mana|cards?)\b', r):
                    continue
                r = re.sub(r'^(?:have|has)\b', 'has', re.sub(r'^gain\b', 'gains', re.sub(r'^lose\b', 'loses', r)))
                r = re.sub(r'^get\b', 'gets', r)
                out['layer'].add(f'{name}: {r}')
        for t in TARGET_RX.findall(n):
            out['target'].add(t.strip())
        found = False
        # A keyword action written as a sentence (Amass 2., Populate., Monstrosity 3.).
        first = n.split(' ', 1)[0].rstrip('.')
        if first in kw:
            out['verb'].add(f'keyword action: {first}')
            found = True
        for name, rx in EFFECT_RXS:
            if rx.search(n):
                out['verb'].add(name)
                found = True
        if not found and sum(len(v) for v in out.values()) == before:
            head = ' '.join(n.split()[:4])
            out['verb'].add(f'? {head}')


def main():
    args = sys.argv[1:]
    out_dir = args[args.index('--out') + 1] if '--out' in args else os.path.join(ROOT, 'target/corpus')
    top = int(args[args.index('--top') + 1]) if '--top' in args else 40
    os.makedirs(out_dir, exist_ok=True)
    cards = [c for c in scryfall_bulk.records('oracle_cards') if in_scope(c)]
    subtypes = set()
    for c in cards:
        for _, _, tl in faces(c):
            if '—' in tl:
                subtypes.update(w for w in tl.split('—', 1)[1].split() if w[:1].isupper())
    norm = Normalizer(subtypes)

    # What we play: converted cards (by oracle id) and vanilla/basic cards in cards/raw.
    ours = {os.path.basename(f).split('--')[1][:-5] for f in glob.glob(os.path.join(ROOT, 'cards/oracle/*.card'))}
    for f in glob.glob(os.path.join(ROOT, 'cards/raw/*.txt')):
        t = open(f).read()
        if 'oracle_text: (none)' in t or re.search(r'oracle_text:\n  \(\{T\}: Add \{[WUBRG]\}\.\)\n', t):
            ours.add(os.path.basename(f).split('--')[1][:-4])

    slots = collections.defaultdict(lambda: collections.defaultdict(lambda: [0, False, []]))
    lines_total = 0
    unclassified = collections.Counter()
    for c in cards:
        mine = c.get('oracle_id') in ours
        kw = [k.lower() for k in c.get('keywords') or []]
        card_vals = collections.defaultdict(set)
        for k in kw:
            card_vals['keyword'].add(k)
        for name, text, tl in faces(c):
            text = re.sub(r'\s*\([^)]*\)', '', text)
            text = norm.self_refs(text, name)
            for line in text.split('\n'):
                line = line.strip()
                if not line:
                    continue
                lines_total += 1
                analyse_ability(line, tl, kw, norm, card_vals)
        for slot, vals in card_vals.items():
            for v in vals:
                e = slots[slot][v]
                e[0] += 1
                e[1] |= mine
                if len(e[2]) < 3:
                    e[2].append(c['name'])
                if v.startswith('? '):
                    unclassified[v] += 1

    # Write the tables and the summary.
    md = [f'# Oracle corpus analysis\n',
          f'Scope `game:paper (legal:vintage OR restricted:vintage)`: **{len(cards)} cards**, {lines_total} ability lines. '
          f'We play {sum(1 for c in cards if c.get("oracle_id") in ours)} of them.\n',
          'Counts are cards using the value at least once. "covered": a card we play uses it.\n']
    for slot in ['kind', 'keyword', 'ability-word', 'trigger', 'condition', 'cost', 'target', 'verb', 'duration',
                 'rule', 'layer']:
        vals = sorted(slots[slot].items(), key=lambda kv: -kv[1][0])
        with open(os.path.join(out_dir, f'{slot}.tsv'), 'w') as f:
            f.write('# value\tcards\tcovered\texamples\n')
            for v, (n, cov, ex) in vals:
                f.write(f'{v}\t{n}\t{"yes" if cov else ""}\t{"; ".join(ex)}\n')
        total = sum(n for _, (n, _, _) in vals)
        covered = sum(n for _, (n, cov, _) in vals if cov)
        singles = sum(1 for _, (n, _, _) in vals if n == 1)
        md.append(f'\n## {slot}\n\n{len(vals)} distinct values; {singles} used by one card only; '
                  f'covered values account for {100 * covered / max(total, 1):.0f}% of uses.\n\n'
                  f'| value | cards | covered |\n|---|---:|:---:|')
        for v, (n, cov, _) in vals[:top]:
            md.append(f'| `{v}` | {n} | {"✓" if cov else ""} |')
    open(os.path.join(out_dir, 'summary.md'), 'w').write('\n'.join(md) + '\n')
    print(f'{len(cards)} cards, {lines_total} lines -> {out_dir}', file=sys.stderr)


if __name__ == '__main__':
    main()
