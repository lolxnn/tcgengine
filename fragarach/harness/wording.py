"""Is what `say` renders the wording that Oracle prints? `wording.py SAID CARDS SAMPLE` (work only: it reads card text).

SAID is the OUT of `say` run on every work ability; CARDS is build/cards_work.tsv. Abilities are grouped by their IR (the
canonical program `say` prints), and the rendering is compared with the wordings printed for that IR. Prints numbers only;
SAMPLE gets 40 random renderings that no work card prints, to be read.
"""
import collections, random, sys


def blocks(path):
    """(verdict, printed text, rendered text or None, IR) per ability."""
    text = open(path).read()
    for b in text.split('\n## ')[0:]:
        lines = b.strip('\n').split('\n')
        verdict = lines[0].lstrip('# ').strip()
        was = ' '.join(l.split('| ', 1)[1] for l in lines if l.startswith('  was | '))
        now = next((l.split('| ', 1)[1] for l in lines if l.startswith('  now | ')), None)
        ir = '\n'.join(l.strip() for l in lines if l.startswith('      '))
        yield verdict, was, now, ir


def sentences(t):
    """A text split after each full stop that ends a sentence (outside quotation marks)."""
    out, cur, quoted = [], [], False
    for w in t.split():
        cur.append(w)
        quoted ^= w.count('"') % 2 == 1 or w in ('“', '”')
        if w == '.' and not quoted:
            out.append(' '.join(cur)); cur = []
    if cur:
        out.append(' '.join(cur))
    return out


def main():
    said, cards, sample = sys.argv[1:]
    printed = {line.rstrip('\n').split('\t')[8] for line in open(cards)}
    rows = [r for r in blocks(said) if r[3]]
    by_ir = collections.defaultdict(collections.Counter)
    for _, was, _, ir in rows:
        by_ir[ir][was] += 1
    n = collections.Counter()
    unseen = []
    for _, was, now, ir in rows:
        n['abilities with a full IR'] += 1
        if now is None:
            continue
        n['rendered'] += 1
        ws = by_ir[ir]
        top = max(ws.values())
        n['the same words as its own card'] += now == was
        n['the most common printed wording of its IR'] += ws.get(now, 0) == top
        n['a wording printed for its IR'] += now in ws
        if len(ws) > 1:
            n['IR printed in more than one wording'] += 1
            n['... and rendered as the most common'] += ws.get(now, 0) == top
        ss = sentences(now)
        n['rendered sentences'] += len(ss)
        miss = [s for s in ss if s not in printed]
        n['rendered sentences that no work card prints'] += len(miss)
        n['abilities with such a sentence'] += bool(miss)
        if miss:
            unseen.append((was, now))
    for k, v in n.items():
        print(f'{k}\t{v}')
    random.seed(4)
    with open(sample, 'w') as f:
        for was, now in random.sample(unseen, min(40, len(unseen))):
            f.write(f'was | {was}\nnow | {now}\n\n')


if __name__ == '__main__':
    main()
