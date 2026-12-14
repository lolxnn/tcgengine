"""Where do back-references point? Classifies every referring expression in set-aside sentences of the
work set by the nearest place that holds a fitting antecedent, and by how many candidates fit there.

A heuristic over noun phrases, for sizing only: it does not resolve anything. Output:
results/references.json, and build/references.tsv for reading samples."""
import collections, json, os, re
from common import BUILD, RESULTS, jsonl, write_json
from lexicon import LIST
from oracle_text import BACKREF, Words

lex = json.load(open(LIST))
words = Words(lex)
alt = lambda xs: '|'.join(map(re.escape, sorted(set(xs), key=len, reverse=True)))
TYPES = {t.lower(): t.lower() for t in lex['types']}
TYPES |= {(t[:-1] + 'ies' if t.endswith('y') else t + 's'): t for t in list(TYPES)}
HEAD = {**TYPES, 'permanent': 'permanent', 'permanents': 'permanent', 'spell': 'spell', 'spells': 'spell',
        'card': 'card', 'cards': 'card', 'token': 'token', 'tokens': 'token', 'copy': 'spell', 'ability': 'ability',
        'player': 'player', 'players': 'player', 'opponent': 'player', 'opponents': 'player',
        **{w: 'subtype' for w in words.subtypes if ' ' not in w}}
DET = (r"(?:up to # \d+ (?:other )?target|any number of (?:other )?target|another target|# \d+ (?:other )?target|target|another|an?|each other|each|all other|all|"
       r"# \d+ or more(?: other)?|# \d+|x|enchanted|equipped|the top(?: # \d+)?|other|any)")
NP = re.compile(rf"(?<![\w'])(?:(?P<self>~)|(?P<det>{DET}) (?P<body>(?:(?!(?:on|from|of|to|with|in|into|onto|that|and|or|for) )[\w'/+*-]+ ){{0,6}}?)(?P<head>{alt(HEAD)})(?P<more>(?: (?:{alt(HEAD)}))*)(?![\w']))")
BARE = re.compile(rf"(?<![\w'])(?:{alt(h for h in HEAD if h.endswith('s') and h not in words.subtypes or h in words.subtypes and words.subtypes[h][1] == 'pl')})(?![\w'])")
EVENT = {'do', 'does', "didn't", "if you don't", 'this way', 'do so', 'does so', 'did so', 'otherwise', 'instead',
         'that many', 'that much', 'that damage', 'the damage', 'the same', 'then (opening)'}
FALSE = {'the first', 'the second', 'the last', 'the other', 'the others', 'the player', 'the creature', 'such'}
PLURAL = {'they', 'them', 'their', 'those', 'themselves', 'each of them', 'one of them', 'the rest', 'the cards', 'the tokens', 'the copies'}


def phrases(t):
    """Noun phrases of a tokenized text: (position, text, head sort, plural?)"""
    out = []
    for m in NP.finditer(t):
        if m['self']:
            out.append((m.start(), '~', 'self', False))
        else:
            h = (m['more'].split() or [m['head']])[-1]
            plural = bool(re.search(r'# |^all|^any number|^x$|^other$', m['det'])) and not re.search(r'# 1 (?:other )?target', m['det'])
            out.append((m.start(), m[0], HEAD[h], plural))
    for m in BARE.finditer(t):           # plurals without a determiner: "creatures you control"
        if not any(p <= m.start() < p + len(x) for p, x, *_ in out):
            out.append((m.start(), m[0], HEAD[m[0]], True))
    return sorted(out)


VALUES = {'name', 'type', 'color', 'number', 'kind', 'quality', 'mana', 'source', 'turn', 'combat', 'choice', 'pile', 'step', 'result'}
VERB = {'chosen': 'choose|chose|chosen', 'exiled': 'exile|exiles|exiled', 'sacrificed': 'sacrifice|sacrifices', 'revealed': 'reveal|reveals',
        'discarded': 'discard|discards', 'milled': 'mill|mills', 'returned': 'return|returns', 'destroyed': 'destroy', 'copy': 'copy|copies', 'copies': 'copy|copies',
        'token': 'create|creates|created', 'tokens': 'create|creates|created', 'noted': 'note|notes', 'named': 'name'}


def mentions(expr, t):
    """For "that color" and "the chosen creature": the words that introduce such a thing, or None."""
    w = expr.split()[1] if ' ' in expr else ''
    if expr.startswith('that ') and w in VALUES:
        return len(set(re.findall(rf"(?<![\w'])(?:an?|any|each|the|chosen|different|# \d+) (?:[\w-]+ )?{w}s?(?![\w'])", t)))
    if expr.startswith('the ') and w in VERB:
        return len(set(re.findall(rf"(?<![\w'])(?:{VERB[w]})(?![\w'])", t)))
    return None


def fits(expr, np):
    sort, plural = np[2], np[3]
    if expr in ('it', 'its', 'itself', 'he', 'him', 'his', 'she', 'her'):
        return sort != 'player' and not plural
    if expr in PLURAL:
        return plural or sort == 'player' and expr in ('they', 'them', 'their', 'themselves') or expr == 'the rest'
    m = re.match(r"(?:that|the) (\w+)", expr)
    noun = HEAD.get(m[1]) if m else None
    if noun == 'player':
        return sort == 'player' and not np[1].startswith('you')
    if noun in ('card', 'spell', 'token'):
        # an object that changed zones is called a card; a permanent spell becomes a permanent
        return sort == noun or noun == 'card' and sort not in ('player', 'ability') and not plural
    if noun:     # that creature / permanent / land: objects, not cards elsewhere
        return sort not in ('player', 'ability', 'self') and not plural
    return sort not in ('player',)     # "the exiled card", "the chosen creature"


def classify(expr, at, sentence, earlier):
    """(kind, place, number of distinct candidates there)"""
    kind = 'event' if expr in EVENT else 'object or player'
    if expr in FALSE:
        return 'not a reference, or ordinal', 'none', 0
    if expr == 'instead' and re.search(r"(?<![\w'])would(?![\w'])", sentence):
        return 'replacement effect, not a reference', 'none', 0
    if expr == "didn't" and 'as though' in sentence[:at]:
        return 'not a reference, or ordinal', 'none', 0
    if kind == 'event':
        if expr in ('this way', 'that many', 'that much', 'that damage', 'the damage', 'the same') and re.search(r' (?:,|then|:|and) ', sentence[:at]):
            return kind, 'same sentence', 1
        return kind, 'earlier in the ability' if earlier else 'outside the ability', 1
    if mentions(expr, '') is not None:
        if n := mentions(expr, sentence[:at]):
            return kind, 'same sentence', n
        n = sum(mentions(expr, s) for s in earlier)
        return kind, 'earlier in the ability' if n else 'outside the ability', n
    here = {p[1] for p in phrases(sentence) if p[0] < at and fits(expr, p)}
    if here:
        return kind, 'same sentence', len(here)
    for s in reversed(earlier):
        there = {p[1] for p in phrases(s) if fits(expr, p)}
        if there:
            return kind, 'earlier in the ability', len(there)
    return kind, 'outside the ability', 0


ORDER = ['none', 'same sentence', 'earlier in the ability', 'outside the ability']


def main():
    by_expr, sent, rows, n_sent = collections.Counter(), collections.Counter(), [], 0
    amb = collections.Counter()
    for c in jsonl(os.path.join(BUILD, 'work.jsonl')):
        groups = collections.defaultdict(list)
        for u in c['units']:
            g = groups[u['face'], u['ability']]
            if u['back_reference'] and u['kind'] not in ('keyword', 'frame'):
                n_sent += 1
                found = [(m[0], m.start()) for m in BACKREF.finditer(u['text'])] or [('then (opening)', 0)]
                res = [(e, *classify(e, at, u['text'], g)) for e, at in found]
                for r in res:
                    by_expr[r[1], r[2]] += 1
                    if r[1] == 'object or player' and r[3]:
                        amb[r[2], 'one candidate' if r[3] == 1 else 'several candidates'] += 1
                    rows.append((*r, ' || '.join(g), u['text']))
                far = max((r[2] for r in res), key=ORDER.index)
                event = any(r[1] == 'event' for r in res)
                several = any(r[3] > 1 for r in res)
                sent[far, 'with event' if event else 'objects and players only', 'several' if several else 'one'] += 1
            g.append(u['text'])
    sh = lambda c, n: {' / '.join(k): [v, round(v / n, 4)] for k, v in sorted(c.items(), key=lambda x: -x[1])}
    out = dict(side='work', sentences_set_aside=n_sent, expressions=len(rows),
               expressions_by_kind_and_place=sh(by_expr, len(rows)), candidates=sh(amb, sum(amb.values())),
               sentences_by_farthest_reference=sh(sent, n_sent))
    write_json(os.path.join(RESULTS, 'references.json'), out)
    with open(os.path.join(BUILD, 'references.tsv'), 'w') as f:
        f.writelines('\t'.join(map(str, r)) + '\n' for r in rows)
    print(json.dumps(out, indent=1))


if __name__ == '__main__':
    main()
