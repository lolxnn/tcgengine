"""The tracker's data: build.py. Reads the pinned bulk file, build/tracker/facts.tsv (`say cards`), build/engine/work.tsv and
work_ir.tsv (what the engine compiled of each card it accepted; harness/convert.py).

Every card is `work` since the split was retired (arch: fragarach.measure.split). Writes build/tracker/: the page, data.js with all
that filters need, and ir/N.js with the programs, which the page loads only for the rows on screen. Opens without a server.
"""
import collections, json, os, re, shutil, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, 'harness'))
from common import BUILD, bulk, in_scope, oracle_id  # noqa: E402

OUT = os.path.join(BUILD, 'tracker')
CHUNK = 200
# what the compiler says, in plain words; the kind is g (gap) or b (possible bug)
GAPS = {
    'frame': ('Card frame not supported', 'A level or class line of the card frame is not handled yet.'),
    'reference Unbound': ('Reference with no match', 'A word like "it" or "that card" points at something the compiler could not find.'),
    'reference Ambiguous': ('Ambiguous reference', 'A word like "it" or "that card" could mean more than one thing, so it was not guessed.'),
    'reference Blocked': ('Reference to an unread sentence', 'A word like "it" probably points into a sentence that was not read.'),
}


def scryfall():
    """What the page needs of each work card."""
    work = {json.loads(l)['oracle_id'] for l in open(os.path.join(BUILD, 'work.jsonl'))}
    for c in bulk():
        if not in_scope(c) or oracle_id(c) not in work:
            continue
        faces = c.get('card_faces') or [c]
        images = []
        for f in ([c] if 'image_uris' in c else faces):
            images.append(f['image_uris']['normal'])
        colors = c.get('colors')
        if colors is None:
            colors = sorted({x for f in faces for x in f.get('colors', [])})
        yield oracle_id(c), dict(
            name=c['name'], type=c.get('type_line') or ' // '.join(f.get('type_line', '') for f in faces),
            cost=' // '.join(x for x in (f.get('mana_cost', '') for f in faces) if x) or c.get('mana_cost', ''),
            mv=c.get('cmc', 0), colors=''.join(x for x in 'WUBRG' if x in colors), rarity=c['rarity'], set=c['set'].upper(), year=c['released_at'][:4],
            text=c['oracle_text'] if 'oracle_text' in c else '\n//\n'.join(f['name'] + '\n' + f.get('oracle_text', '') for f in faces), images=images, url=c['scryfall_uri'].split('?')[0])


def plain(s):
    """A sentence as a person writes it, from the compiler's separated words. "~" stays: it is the card's own name."""
    s = re.sub(r'# (?=[\dx])', '', s)
    s = re.sub(r'([+-]) (?=[\dx])', r'\1', s)
    s = re.sub(r'(?<=[\dx]) / (?=[+\-\dx])', '/', s)
    s = re.sub(r"\{ ?(\S+?) ?\}", r'{\1}', s)
    s = re.sub(r"\} (?=\{)", '}', s)
    s = re.sub(r" (?=[,.:;”]|'s\b|'(?= |$))", '', s)
    return s.replace('“ ', '“')


def unescape(s):
    return s.replace('\\n', '\n').strip('\n')


def engine_card(o):
    """What the converter wrote for the engine, if it could."""
    p = os.path.join(BUILD, 'engine', 'work', o + '.card')
    return open(p).read().strip() if os.path.exists(p) else ''


def rust(s):
    """The engine's IR, a value as Rust prints it, laid out on lines. Fields that hold nothing (None, false, [], all zeros) are left out."""
    toks = re.findall(r'"(?:[^"\\]|\\.)*"|[A-Za-z_]\w*(?:::\w+)*|-?\d+|[{}()\[\],:]', s)
    i = 0

    def value():
        nonlocal i
        t = toks[i]; i += 1
        if t == '[':
            return ('[', '', items(']'))
        if i < len(toks) and toks[i] in '{(' and t[0].isalpha():
            o = toks[i]; i += 1
            return (o, t, items('}' if o == '{' else ')'))
        return t

    def items(close):
        nonlocal i
        out = []
        while toks[i] != close:
            if toks[i] != ',' and i + 1 < len(toks) and toks[i + 1] == ':' and toks[i][0].isalpha():
                k = toks[i]; i += 2; out.append((k, value()))
            elif toks[i] == ',':
                i += 1
            else:
                out.append((None, value()))
        i += 1
        return out

    def empty(v):
        return v in ('None', 'false') or (isinstance(v, tuple) and v[0] == '[' and all(x == '0' for _, x in v[2]))

    def flat(v):
        if isinstance(v, str):
            return v
        o, n, xs = v
        xs = [(k, x) for k, x in xs if not (k and empty(x))]
        inner = ', '.join((k + ': ' if k else '') + flat(x) for k, x in xs)
        return {'[': f'[{inner}]', '(': f'{n}({inner})', '{': f'{n} {{ {inner} }}' if xs else n}[o]

    def lay(v, ind):
        f = flat(v)
        if isinstance(v, str) or len(f) + len(ind) <= 70:
            return f
        o, n, xs = v
        xs = [(k, x) for k, x in xs if not (k and empty(x))]
        body = ',\n'.join(ind + '  ' + (k + ': ' if k else '') + lay(x, ind + '  ') for k, x in xs)
        a, b = {'[': ('[', ']'), '(': (n + '(', ')'), '{': (n + ' {', '}')}[o]
        return f'{a}\n{body}\n{ind}{b}'

    return lay(value(), '')


def compiled():
    """What the engine compiled of each card it accepted (harness/convert.py)."""
    p = os.path.join(BUILD, 'engine', 'work_ir.tsv')
    if not os.path.exists(p):
        return {}
    return dict(l.rstrip('\n').split('\t', 1) for l in open(p))


def engine():
    out = {}
    p = os.path.join(BUILD, 'engine', 'work.tsv')
    for l in open(p) if os.path.exists(p) else []:
        o, why, verdict, same, _ = l.rstrip('\n').split('\t')
        m = re.search(r'message: "((?:[^"\\]|\\.)*)"', verdict)
        if why not in ('ok', 'not compiled'):
            out[o] = ['e', 'No engine form yet', f'The IR is complete, but the converter to the engine has no case for: {why}']
        elif verdict.startswith('error') or m:
            out[o] = ['e', 'Engine rejects it', 'The engine refuses the converted card: ' + (m[1].replace('\\"', '"') if m else verdict)]
        elif same == 'different':
            out[o] = ['c', "Differs from the engine's card", 'The engine project has its own version of this card and its normal form is different. Either one may be right.']
    return out


def main():
    os.makedirs(os.path.join(OUT, 'ir'), exist_ok=True)
    facts = collections.defaultdict(list)
    for l in open(os.path.join(OUT, 'facts.tsv')):
        c = l.rstrip('\n').split('\t')
        facts[c[0]].append(c[1:])
    unread = collections.defaultdict(list)
    for l in open(os.path.join(BUILD, 'cards_work.tsv')):
        c = l.rstrip('\n').split('\t')
        if c[7] == '-' and c[5] != 'frame':
            unread[c[0]].append(c[8])
    verdicts, built = engine(), compiled()
    cards, programs, tally = [], [], collections.Counter()
    for o, c in sorted(scryfall(), key=lambda x: (x[1]['name'], x[0])):
        reasons, abilities, missing = [], [], False
        for text in dict.fromkeys(unread[o]):
            reasons.append(['g', 'Sentence not read', plain(text)])
        for f in facts[o]:
            if f[0] == 'gap':
                missing = True
                if f[2] != 'not parsed':
                    label, detail = GAPS.get(f[2], ('Construction not compiled', f'The sentence was read, but not turned into a program: {f[2]}.'))
                    reasons.append(['g', label, detail])
            elif f[0] == 'ability':
                # a "?" stands for something already reported above
                holes = [h for h in f[2].split('|') if h and '?' not in h]
                missing |= bool(f[2])
                reasons += [['g', 'Word without an IR form', f'The IR has no form yet for {h.split(" ", 1)[1].split("/")[0]} (expected: {h.split(" ", 1)[0]}).'] for h in holes]
                if '\n' in unescape(f[3]) or f[3].startswith('keyword'):
                    abilities.append([int(f[1]), unescape(f[3]), unescape(f[4])])
            elif f[0] == 'refused':
                missing = True
                reasons.append(['b', 'Types do not fit', f'The type checker refuses the program ({f[2].replace("type: ", "")}). Usually a reference bound to the wrong thing.'])
                abilities.append([int(f[1]), unescape(f[3]), ''])
            elif f[0] == 'back' and f[1] != 'said':
                reasons.append(['b', 'Comes back with another meaning', 'Said in English again, every attempt compiles to another IR: ' + plain(f[2])] if 'other' in f[1]
                               else ['g', 'Cannot be said back', 'The generator finds no English for the IR of: ' + plain(f[2])])
        if o in verdicts:
            reasons.append(verdicts[o])
        reasons = [list(x) for x in dict.fromkeys(map(tuple, reasons))]
        # reminder text alone is no rules text: the compiler gets nothing to read
        status = 'blank' if not facts[o] else 'none' if not abilities else 'partial' if missing else 'complete'
        tally[status] += 1
        cards.append([c['name'], c['type'], c['cost'], c['mv'], c['colors'], c['rarity'], c['set'], c['year'], c['text'], c['images'], c['url'], status, reasons])
        programs.append([abilities, engine_card(o), rust(built[o]) if o in built else ""])
    for i in range(0, len(programs), CHUNK):
        with open(os.path.join(OUT, 'ir', f'{i // CHUNK}.js'), 'w') as f:
            f.write(f'irChunk({i // CHUNK},' + json.dumps(programs[i:i + CHUNK], ensure_ascii=False, separators=(',', ':')) + ')')
    head = lambda *a: subprocess.run(['git', '-C', ROOT, *a], capture_output=True, text=True).stdout.strip()
    meta = dict(commit=head('rev-parse', '--short', 'HEAD'), date=head('log', '-1', '--format=%cs'), chunk=CHUNK)
    with open(os.path.join(OUT, 'data.js'), 'w') as f:
        f.write('window.META=' + json.dumps(meta) + ';window.CARDS=' + json.dumps(cards, ensure_ascii=False, separators=(',', ':')))
    shutil.copy(os.path.join(ROOT, 'tracker', 'index.html'), OUT)
    print(dict(tally))
    n = collections.Counter((r[0], r[1]) for c in cards for r in {(x[0], x[1]): x for x in c[12]}.values())
    for (k, label), v in n.most_common():
        print(f'{k} {label}\t{v}')
    print('cards with no reason at all\t', sum(not c[12] for c in cards))


if __name__ == '__main__':
    main()
