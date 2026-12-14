"""Parse, count parses and check the round trip: `measure.py train` or `measure.py heldout`.

heldout prints and writes numbers only. It writes no text, so that its failures cannot be read.
"""
import collections, hashlib, inspect, json, os, re, selectors, shutil, statistics, subprocess, sys, time
from pathlib import Path
import pgf
from common import BUILD, RESULTS, jsonl, sha256, write_json
from lexicon import LIST
from oracle_text import Words
from patterns import Slots

PGF = os.path.join(BUILD, 'gf/Oracle.pgf')
CAP = 200          # parses counted per sentence
MEMORY = 2 << 30   # bytes a parser process may use; a sentence that needs more is "too costly" (parse_worker.py)
COSTLY = -1.0      # the seconds recorded for a sentence too costly to parse: it counts as not parsed
CANONICAL = os.path.join(BUILD, 'gf/canonical')   # the rules of the grammar, written by bin/build-grammar
_lang = None


def init():
    global _lang
    _lang = pgf.readPGF(PGF).languages['OracleEng']


def analyse(text):
    """(number of parses, some parse renders the input, every parse does, first tree, its rendering, seconds, the
    other trees that render the input).

    The last is the ambiguity outcome (arch: fragarach.grammar.parse): a sentence with more than one tree that
    renders it is not settled by parser order; its readings are kept so that the draft is flagged with them named."""
    t0 = time.time()
    try:
        trees = {}                      # distinct trees: the parser can derive one tree twice
        for _, t in _lang.parse(text):
            trees.setdefault(str(t), t)
            if len(trees) == CAP:
                break
        trees = list(trees.values())
    except pgf.ParseError:
        return text, (0, False, False, None, None, time.time() - t0, [])
    back = [_lang.linearize(t) for t in trees]
    same = [b == text for b in back]
    best = same.index(True) if any(same) else 0
    others = [str(t) for i, t in enumerate(trees) if same[i] and i != best]
    return text, (len(trees), any(same), all(same), str(trees[best]), back[best], time.time() - t0, others)


def parse_all(texts):
    """Parse in WORKERS processes (env.sh), each limited to MEMORY. A process that fails on a sentence is replaced by
    another; the sentence is COSTLY only if it fails as the first sentence of a fresh process. A process that has parsed
    others holds memory from them, so whether a sentence near the limit fits would depend on which sentences came before
    it in that process: that varies from run to run."""
    worker = [sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), 'parse_worker.py'), str(MEMORY)]
    queue, out, sel = list(reversed(texts)), {}, selectors.DefaultSelector()

    def start():
        p = subprocess.Popen(worker, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, bufsize=1,
                             cwd=os.path.dirname(os.path.abspath(__file__)))
        sel.register(p.stdout, selectors.EVENT_READ, [p, None, 0])   # process, its sentence, how many it parsed
        give(sel.get_key(p.stdout).data)

    def give(slot):
        p = slot[0]
        if queue:
            slot[1] = queue.pop()
            p.stdin.write(json.dumps(slot[1]) + '\n')
        else:
            slot[1] = None
            p.stdin.close()

    for _ in range(min(int(os.environ.get('WORKERS', '0')) or os.cpu_count(), len(texts))):
        start()
    while sel.get_map():
        for key, _ in sel.select():
            slot = key.data
            line = key.fileobj.readline()
            if line:
                out[slot[1]] = tuple(json.loads(line))
                slot[2] += 1
                give(slot)
                continue
            sel.unregister(key.fileobj)
            slot[0].wait()
            if slot[1] is not None:  # it failed on this sentence
                if slot[2]:  # after others: a fresh process takes it first
                    queue.append(slot[1])
                else:
                    out[slot[1]] = (0, False, False, None, None, COSTLY, [])
                if queue:
                    start()
    return out


def affected(texts, old):
    """The texts whose parse a grammar change can alter, from the rules of the old and new grammar (grammar_diff.py);
    None if every text can be."""
    from grammar_diff import compare
    changed, sets, everything = compare(Path(BUILD) / 'parsed.canonical', Path(CANONICAL))
    if everything:
        return None
    return [t for t in texts if t not in old or (old[t][0] and set(re.findall(r'\w+', old[t][3])) & changed)
            or any(s <= set(t.split()) for s in sets)]


def analyse_all(texts, side):
    """Analyse every text once per grammar: results are kept in build/parsed.jsonl, whose first line names the grammar
    and the parsing code, with build/parsed.canonical the rules of that grammar. The held-out side neither reads nor
    writes them.

    With PARSE=changed (bin/gates run), a grammar change parses again only the texts it can affect (grammar_diff.py) and
    takes the rest from the last results. Such results are marked, and a run without PARSE=changed (run.sh) parses every
    text again."""
    code = ''.join(inspect.getsource(f) for f in (init, analyse)) + f'{CAP} {MEMORY}'
    path = os.path.join(BUILD, 'parsed.jsonl')
    key = [sha256(PGF), hashlib.sha256(code.encode()).hexdigest()]
    changed_mode = os.environ.get('PARSE') == 'changed' and side != 'heldout'
    kept, old, old_key, derived = {}, {}, None, False
    if side != 'heldout' and os.path.exists(path):
        with open(path) as f:
            old_key = json.loads(f.readline() or 'null')
            old = {t: tuple(x) for t, x in map(json.loads, f)}
        if old_key == key or (changed_mode and old_key == key + ['changed']):
            kept, derived = old, old_key != key
    todo = [t for t in texts if t not in kept]
    how = 'parsed now'
    if todo and changed_mode and not kept and old_key and old_key[1:2] == key[1:2] and os.path.isdir(os.path.join(BUILD, 'parsed.canonical')):
        some = affected(sorted(set(texts) | set(old)), old)
        if some is not None:
            kept = {t: x for t, x in old.items() if t not in set(some)}
            todo = [t for t in texts if t not in kept]   # this side's; the other side's affected texts wait for its run
            how = 'parsed now (the rest unchanged by the grammar change)'
            derived = True
    if todo:
        kept.update(parse_all(todo))
        if side != 'heldout':
            mark = key + ['changed'] if derived else key
            with open(path + '.new', 'w') as f:
                for line in [mark, *sorted(kept.items())]:
                    f.write(json.dumps(line) + '\n')
            os.replace(path + '.new', path)
    if side != 'heldout' and kept:  # the rules of the grammar whose results build/parsed.jsonl now holds
        shutil.rmtree(os.path.join(BUILD, 'parsed.canonical'), ignore_errors=True)
        shutil.copytree(CANONICAL, os.path.join(BUILD, 'parsed.canonical'))
    if side != 'heldout':  # which texts this run parsed: bin/gates compiles only their cards
        with open(os.path.join(BUILD, f'parsed_now_{side}.txt'), 'w') as f:
            f.write(''.join(t + '\n' for t in todo))
    costly = sum(kept[t][5] == COSTLY for t in texts)
    print(f'{len(todo)} of {len(texts)} texts {how}; {costly} too costly to parse', file=sys.stderr)
    return {t: kept[t] for t in texts}


def rates(us, res):
    n = len(us)
    # a tree with a hole ("?") lost an argument: a grammar fault, reported and not hidden
    if not n:
        return dict(sentences=0)
    r = [res[u['text']] for u in us]
    parsed = [x for x in r if x[0]]
    k = sorted(x[0] for x in parsed)
    share = lambda m: round(m / n, 4)
    return dict(
        sentences=n, parsed=len(parsed), too_costly=sum(x[5] == COSTLY for x in r), trees_with_holes=sum('?' in x[3] for x in parsed), parsed_share=share(len(parsed)),
        round_trip=sum(x[1] for x in r), round_trip_share=share(sum(x[1] for x in r)),
        ambiguous=sum(bool(x[6]) for x in r),   # more than one tree renders the sentence
        ambiguous_share_of_round_trip=round(sum(bool(x[6]) for x in r) / max(1, sum(x[1] for x in r)), 4),
        round_trip_share_of_parsed=round(sum(x[1] for x in r) / max(1, len(parsed)), 4),
        parses_per_parsed_sentence=dict(
            one=round(sum(x == 1 for x in k) / max(1, len(k)), 4), mean=round(statistics.mean(k), 3) if k else 0,
            median=k[len(k) // 2] if k else 0, max=k[-1] if k else 0, at_cap=sum(x == CAP for x in k)))


def novelty(us, reference, res):
    """Rates split by whether the sentence, or its slot pattern, occurs in the reference units."""
    lex = json.load(open(LIST))
    slots = Slots(Words(lex), lex)
    texts = {u['text'] for u in reference}
    pats = {slots.pattern(t) for t in texts}
    groups = {'same_text_in_training': [], 'same_pattern_in_training': [], 'pattern_not_in_training': []}
    for u in us:
        k = ('same_text_in_training' if u['text'] in texts else
             'same_pattern_in_training' if slots.pattern(u['text']) in pats else 'pattern_not_in_training')
        groups[k].append(u)
    return {k: rates(v, res) for k, v in groups.items()}


def main():
    side = sys.argv[1]
    assert side in ('work', 'dev', 'train', 'heldout')
    cards = jsonl(os.path.join(BUILD, side + '.jsonl'))
    units = [u for c in cards for u in c['units']]
    texts = sorted({u['text'] for u in units})
    t0 = time.time()
    res = analyse_all(texts, side)
    sents = [u for u in units if u['kind'] not in ('keyword', 'frame')]
    free = [u for u in sents if not u['back_reference']]
    seen = {}
    for u in free:
        seen.setdefault(u['text'], u)
    ok = {t for t, x in res.items() if x[1]}
    # One line per unit, grouped by ability, for the Haskell reference pass.
    with open(os.path.join(BUILD, f'abilities_{side}.tsv'), 'w') as f:
        for c in cards:
            for u in c['units']:
                f.write(f"{c['oracle_id']}/{u['face']}/{u['ability']}\t{int(u['back_reference'])}\t{res[u['text']][3] or '-'}\t{u['text']}\n")
    # One line per unit with what the compiler needs to know about its card. Not for the held-out side.
    if side in ('work', 'dev'):
        with open(os.path.join(BUILD, f'cards_{side}.tsv'), 'w') as f:
            for c in cards:
                for u in c['units']:
                    f.write('\t'.join([c['oracle_id'], c['name'], str(u['face']), c['types'][u['face']], str(u['ability']), u['kind'],
                                       u['label'] or '', res[u['text']][3] or '-', u['text']]) + '\n')
    with_text = [c for c in cards if c['units']]
    whole = sum(all(u['text'] in ok and not u['back_reference'] for u in c['units']) for c in with_text)
    out = dict(
        side=side, grammar_sha256=sha256(PGF), all_sentences=len(sents),
        set_aside_back_reference=len(sents) - len(free),
        every_sentence=rates(sents, res), set_aside_sentences=rates([u for u in sents if u['back_reference']], res),
        in_scope_sentences=rates(free, res), distinct_in_scope_sentences=rates(list(seen.values()), res),
        keywords=rates([u for u in units if u['kind'] == 'keyword' and not u['back_reference']], res),
        frames=rates([u for u in units if u['kind'] == 'frame' and not u['back_reference']], res),
        parsed_share_of_all_sentences=round(sum(res[u['text']][0] > 0 for u in free) / len(sents), 4),
        cards_with_text=len(with_text), cards_fully_round_tripped=whole,
        cards_fully_round_tripped_share=round(whole / len(with_text), 4))
    if side in ('heldout', 'dev'):
        train = [u for c in jsonl(os.path.join(BUILD, 'train.jsonl' if side == 'heldout' else 'work.jsonl')) for u in c['units']
                 if u['kind'] not in ('keyword', 'frame')]
        out['in_scope_sentences_by_novelty'] = novelty(free, train, res)
    write_json(os.path.join(RESULTS, f'measure_{side}.json'), out)
    print(json.dumps(out, indent=1))
    print(f'{len(texts)} distinct texts in {time.time() - t0:.0f} s', file=sys.stderr)
    if side in ('train', 'work'):
        uses = collections.Counter(u['text'] for u in units)
        with open(os.path.join(BUILD, f'parses_{side}.tsv'), 'w') as f:
            for t in texts:
                n, rt, every, tree, back, sec, others = res[t]
                f.write(f'{uses[t]}\t{n}\t{int(rt)}\t{t}\t{back or ""}\t{tree or ""}\n')
        print('slowest', max(x[5] for x in res.values()), file=sys.stderr)
    if side == 'work':  # the readings of every ambiguous work sentence: text, uses, then one tree a column
        uses = collections.Counter(u['text'] for u in units)
        with open(os.path.join(BUILD, 'ambiguous_work.tsv'), 'w') as f:
            for t in texts:
                if res[t][6]:
                    f.write('\t'.join([t, str(uses[t]), res[t][3], *res[t][6]]) + '\n')


if __name__ == '__main__':
    main()
