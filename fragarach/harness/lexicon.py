"""Generate the word lists and the GF lexicon from the bulk data (common.input_path).

Types, supertypes, subtypes and keyword names come from structured fields (type line, keywords) of
all in-scope cards: closed lists, not rules text. What needs Oracle text to find (keyword classes,
counter kinds, irregular plurals, symbols) is read from the work side only: the dev side is seen as
numbers only, so its text must not shape the grammar (arch: fragarach.measure.split).
"""
import collections, json, os, re, sys
from common import GENERATED, bulk, in_scope, oracle_id, side, write_json
from oracle_text import strip_reminder

SUPERTYPES = {'Basic', 'Legendary', 'Snow', 'World', 'Ongoing', 'Host', 'Elite'}
LIST = os.path.join(GENERATED, 'lexicon.json')


def faces(c):
    if c.get('card_faces') and 'oracle_text' not in c:
        return [(f['name'], f.get('type_line', ''), f.get('oracle_text', '')) for f in c['card_faces']]
    return [(c['name'], c.get('type_line', ''), c.get('oracle_text', ''))]


def plural_candidates(s):
    yield s + 's'
    if s.endswith('y'):
        yield s[:-1] + 'ies'
    if s.endswith('f'):
        yield s[:-1] + 'ves'
    if s.endswith('fe'):
        yield s[:-2] + 'ves'
    if s.endswith('us'):
        yield s[:-2] + 'i'
    if s.endswith('man'):
        yield s[:-3] + 'men'
    yield s + 'es'
    yield s


def build():
    types, supers, subs, names = collections.Counter(), collections.Counter(), collections.Counter(), collections.Counter()
    work = []
    for c in bulk():
        if c['layout'] in ('token', 'double_faced_token') and c['set_type'] not in ('funny', 'memorabilia'):
            for _, tl, _ in faces(c):       # subtypes that only tokens have (Treasure, Saproling, ...)
                right = tl.partition(' — ')[2].replace('Time Lord', 'Time_Lord')
                subs.update(w.replace('_', ' ') for w in right.split())
        if not in_scope(c):
            continue
        names.update(c['keywords'])
        for _, tl, _ in faces(c):
            left, _, right = tl.partition(' — ')
            for w in left.split():
                (supers if w in SUPERTYPES else types)[w] += 1
            right = right.replace('Time Lord', 'Time_Lord')
            subs.update(w.replace('_', ' ') for w in right.split())
        if side(oracle_id(c)) == 'work':
            work += [strip_reminder(t) for _, _, t in faces(c) if t]
    text = '\n'.join(work)
    # Keyword names by how work text uses them. An ability word is followed by a spaced dash; a
    # keyword ability starts a line that is not a sentence, or is followed by an unspaced dash.
    dash, starts = collections.Counter(), collections.Counter()
    lower = {k.lower() for k in names}
    for line in text.split('\n'):
        line = line.removeprefix('•').strip()
        if ' — ' in line:
            dash[line.split(' — ')[0].lower()] += 1
        if '—' in line:
            starts[line.split('—')[0].lower()] += 1
        if not line.endswith('.') and ':' not in line and '"' not in line:
            for p in re.split(r'[,;] ', line):
                ws = p.lower().split(' ')
                starts.update(k for k in {' '.join(ws[:i]) for i in range(1, 6)} if k in lower)
    # Some keyword abilities are only ever given: "a token with decayed".
    given = collections.Counter(m.lower() for m in re.findall(
        r'\b(?:with|has|have|gains?) (' + '|'.join(sorted(map(re.escape, lower), key=len, reverse=True)) + r')(?=[.,"]| and | until )', text))
    starts.update({k: n for k, n in given.items() if not starts[k] and not dash[k]})
    word, abil, action = [], [], []
    for k, n in sorted(names.items()):
        w, a = dash[k.lower()], starts[k.lower()]
        # Names on one or two cards are flavor words: a label before a dash, without rules meaning.
        (word if w > a or n < 3 and w else abil if a and (n >= 3 or given[k.lower()] >= 3) else action).append(k)
    words = collections.Counter(re.findall(r"[A-Z][\w'-]*", text))
    plurals = {}
    for s in sorted(subs):
        cands = list(dict.fromkeys(plural_candidates(s)))
        best = max(cands[:-1], key=lambda p: words[p])
        # No plural form seen, but the bare word stands where only a plural can: "number of Equipment", "other Merfolk you".
        bare = re.search(r'(?:[Nn]umber of|[Aa]ll|or more|[Tt]wo|[Tt]hree) (?:\w+ )?' + re.escape(s) + r'\b(?! (?:card|creature|permanent|token|spell|artifact|land|enchantment))'
                         r'|(?:^|\. |[Oo]ther )' + re.escape(s) + r' you control (?:have|get|are|gain)\b', text, re.M)
        plurals[s] = best if words[best] else (s if s.endswith('s') or bare else cands[0])
    stop = set('additional s a an the that those more of each another any no all its one two three four five many other '
               'with to then would remove put and had has have this x such your is fewer by were was than get '
               'or if spells can spell target gets'.split())
    counters = collections.Counter(
        m for m in re.findall(r"\b([a-z]+(?: strike)?) counters?\b(?! (?:target|that|it|all|up)\b)", text) if m not in stop)
    counters = collections.Counter({k: v for k, v in counters.items() if v >= 2})
    symbols = collections.Counter(s for s in re.findall(r'\{([^}]+)\}', text) if not s.isdigit())
    return dict(types=sorted(types), supertypes=sorted(supers), subtypes=plurals, ability_words=word,
                keyword_abilities=abil, keyword_actions=action, counters=sorted(counters), symbols=sorted(symbols))


def main():
    lex = build()
    write_json(LIST, lex)
    print({k: len(v) for k, v in lex.items()})


if __name__ == '__main__':
    main()
