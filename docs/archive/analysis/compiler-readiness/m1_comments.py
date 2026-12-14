"""Measurement 1: do the `;` comments say the Oracle text of cards/raw?"""
import collections, difflib, json, os, random, re

import data, text as T


def flat(s):
    return re.sub(r'\s+', ' ', s).strip()


def classify(want, have):
    """Why an Oracle line isn't in the comments: (class, best similarity, the nearest text)."""
    words = want.split()
    best, near = 0, ''
    for h in have:
        r = difflib.SequenceMatcher(None, words, h.split(), autojunk=False).ratio()
        if r > best:
            best, near = r, h
    if best < 0.5:
        return 'missing', best, near
    a = re.sub(r'[^\w{}+/]', '', want.lower())
    b = re.sub(r'[^\w{}+/]', '', near.lower())
    if a == b:
        return 'punctuation', best, near
    if a in b or b in a:
        return 'split, merged or part missing', best, near
    errata = lambda s: re.sub(r' the battlefield(?= (?:tapped|under|with|,|$))|\b[Tt]his \w+\b|~|\bonto\b', '', s)
    if flat(errata(want)) == flat(errata(near)):
        return 'old wording', best, near
    return ('near: small wording change' if best >= 0.85 else 'paraphrase'), best, near


def main(cards):
    n = collections.Counter()
    classes, lines, line_bad, samples = collections.Counter(), 0, 0, []
    status = {}
    for c in cards:
        r = data.raw(c['stem'])
        if r is None:
            n['no raw file'] += 1
            continue
        want = [flat(l) for _, t in r for l in T.strip_lines(t).split('\n') if l]
        texts = [x['text'] for x in c['comments'] if not data.note(x['text'])]
        joined = flat(T.strip_reminder('\n'.join(texts)))
        have = [flat(l) for l in T.strip_reminder('\n'.join(texts)).split('\n') if l.strip()]
        rest, missing = joined, []
        for l in sorted(want, key=len, reverse=True):
            if l in rest:
                rest = rest.replace(l, ' ', 1)
            else:
                missing.append(l)
        lines += len(want)
        rest = flat(rest)
        if not missing:
            k = 'exact' if not rest else 'exact, plus other text'
        else:
            found = [classify(l, have) for l in missing]
            line_bad += len(missing)
            for l, f in zip(missing, found):
                classes[f[0]] += 1
                samples.append((c['stem'], f[0], round(f[1], 2), l, f[2]))
            k = 'near' if all(f[1] >= 0.85 for f in found) else 'mismatch'
        n[k] += 1
        status[c['stem']] = k
    # Is cards/raw itself current? Against the newer cached bulk text (the corpus store).
    bulk = {c['id']: c for c in T.corpus.load()}
    stale = collections.Counter()
    for c in cards:
        b, r = bulk.get(c['stem'].rsplit('--', 1)[1]), data.raw(c['stem'])
        if b and r:
            a = flat(' '.join(T.strip_lines(t) for _, t in r))
            stale['same' if a == flat(' '.join(T.strip_lines(f['oracle_text']) for f in b['faces'])) else 'differs'] += 1
    random.Random(1).shuffle(samples)
    with open(os.path.join(data.OUT, 'm1-mismatches.tsv'), 'w') as f:
        f.write('card\tclass\tsimilarity\toracle\tnearest comment\n')
        f.writelines('\t'.join(map(str, s)) + '\n' for s in samples)
    return {'cards': dict(n), 'lines': lines, 'lines not found': line_bad, 'line classes': dict(classes),
            'raw vs corpus store': dict(stale)}, status


if __name__ == '__main__':
    r, _ = main(data.extracted())
    print(json.dumps(r, indent=1))
