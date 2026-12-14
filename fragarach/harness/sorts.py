"""Exploration: could the core programs be typed? Infers one sort per word and per argument place from use alone, by
majority, starting from the places whose sort the language fixes. Then counts the uses and the programs that disagree."""
import collections, sys
SEED = {'kind': 'Kind', 'number': 'Number', 'event': 'Event', 'would': 'Event', 'cond': 'Condition', 'change': 'Change', 'keyword': 'Keyword',
        'duration': 'Duration', 'act': 'Act', 'fact': 'Fact', 'player': 'Player', 'subject': 'Object', 'limit': 'Limit', 'each': 'Kind'}
LEAF = {'#number/0': 'Number', '#ability/0': 'Ability'}
SKIP = {'#name/0', '#some/1', '#every/1'}          # a name, "some" and "every" take the sort of what they stand for
uses = collections.Counter(); cards = collections.defaultdict(set)
for l in sys.stdin:
    c, w, f = l.rstrip('\n').split('\t')
    if f not in SKIP and not f.startswith(('and/', 'or/', 'not/')): uses[w, f] += 1; cards[int(c)].add((w, f))
    else: cards[int(c)]
word, place = dict(LEAF), dict(SEED)
for _ in range(30):
    vote = collections.defaultdict(collections.Counter)
    for (w, f), n in uses.items():
        if w in place: vote[f][place[w]] += n * (5 if w in SEED else 1)
    new = {**{f: min(v, key=lambda s: (-v[s], s)) for f, v in vote.items()}, **LEAF}
    vote = collections.defaultdict(collections.Counter)
    for (w, f), n in uses.items():
        if f in new: vote[w][new[f]] += n
    pl = {**{w: min(v, key=lambda s: (-v[s], s)) for w, v in vote.items()}, **SEED}
    if (new, pl) == (word, place): break
    word, place = new, pl
# places that only ever meet words of their own ("stepOf", "size") have no seed and nothing to disagree with
apart = {k for k in uses if k[1] not in word and k[0] not in place}
bad = {k for k in uses if word.get(k[1]) != place.get(k[0])} - apart
total = sum(uses.values()); nbad = sum(uses[k] for k in bad)
ok = sum(not (u & bad) for u in cards.values())
print(f'words {len(word)} of {len({f for _, f in uses})} got a sort; sorts: {dict(collections.Counter(word.values()).most_common())}')
print(f'uses that agree {total - nbad} of {total} = {1 - nbad / total:.1%}; programs without any disagreement {ok} of {len(cards)} = {ok / len(cards):.1%}')
pairs = collections.Counter()
ex = collections.defaultdict(collections.Counter)
for k in bad:
    p = (place.get(k[0], '?'), word.get(k[1], '?')); pairs[p] += uses[k]; ex[p][k] += uses[k]
print(f'uses in groups without a sort, counted as agreeing: {sum(uses[k] for k in apart)}')
print('place wants / word is: uses, commonest')
for p, n in pairs.most_common(28):
    print(f'  {p[0]:10}{p[1]:10}{n:6}  ' + ', '.join(f'{w}<-{f}:{m}' for (w, f), m in ex[p].most_common(5)))
