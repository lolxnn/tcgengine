"""What the IR forgets, which the round-trip law cannot see: lost.py SAID_TXT [EXAMPLES]. Work set only: it prints text.

For abilities said in other words, count the words that carry meaning (types, colors, numbers, zones, negations) that the
card has and the new sentence lacks, or the other way round. A repeated word counts once, as references may repeat it.
`meaning` is also how a draft's tier sees lost words (draft.py, arch: fragarach.tiers).
"""
import collections
import random
import re
import sys

small = set('''creature creatures permanent permanents artifact artifacts enchantment enchantments land lands planeswalker planeswalkers
    battle instant instants sorcery sorceries card cards token tokens spell spells ability abilities
    white blue black red green colorless multicolored basic legendary snow nonland noncreature nontoken nonbasic
    opponent opponents each any all other another only once twice first not no never unless until tapped untapped
    attacking blocking graveyard hand library battlefield exile top bottom random combat noncombat'''.split())


def meaning(text):
    ws = set()
    for w in text.split():
        if w in small:
            ws.add(re.sub('ies$', 'y', w) if w.endswith('ies') else w.rstrip('s') if w not in ('unless',) else w)
        elif re.fullmatch(r'\d+|[A-Z][A-Za-z\'-]+', w):
            ws.add(w)
    return ws


def main():
    said = open(sys.argv[1]).read().split('\n## ')
    show = int(sys.argv[2]) if len(sys.argv) > 2 else 0
    lost, found, n, where = collections.Counter(), collections.Counter(), 0, collections.defaultdict(list)
    for x in said:
        lines = x.split('\n')
        if not lines[0].endswith('other words'):
            continue
        was = ' '.join(l[8:] for l in lines if l.startswith('  was | '))
        now = ' '.join(l[8:] for l in lines if l.startswith('  now | '))
        a, b = meaning(was), meaning(now)
        n += a != b
        for w in a - b:
            lost[w] += 1
            where['-' + w].append((was, now))
        for w in b - a:
            found[w] += 1
            where['+' + w].append((was, now))
    print('reworded, with a different set of such words\t', n)
    print('only on the card:', ', '.join(f'{w} {k}' for w, k in lost.most_common(40)))
    print('only in the new sentence:', ', '.join(f'{w} {k}' for w, k in found.most_common(40)))
    random.seed(3)
    for w, xs in sorted(where.items(), key=lambda t: -len(t[1])):
        for was, now in random.sample(xs, min(show, len(xs))):
            print(f'{w}\n  was | {was[:260]}\n  now | {now[:260]}')


if __name__ == '__main__':
    main()
