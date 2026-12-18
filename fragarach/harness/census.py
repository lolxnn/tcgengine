"""Clause census over every card (the work side): pattern counts, coverage curve, back-references."""
import collections, csv, json, os
from common import BUILD, RESULTS, jsonl, write_json
from lexicon import LIST
from oracle_text import Words, clauses
from patterns import Slots


def main():
    lex = json.load(open(LIST))
    words = Words(lex)
    slots = Slots(words, lex)
    units = [u for c in jsonl(os.path.join(BUILD, 'work.jsonl')) for u in c['units']]
    sents = [u for u in units if u['kind'] not in ('keyword', 'frame')]
    count, klass = collections.Counter(), collections.Counter()
    free, sent = collections.Counter(), collections.Counter()
    for u in sents:
        sent[slots.pattern(u['text'])] += 1
        for k, c in clauses(u['text']):
            key = (k, slots.pattern(c))
            count[key] += 1
            klass[k] += 1
            if not u['back_reference']:
                free[key] += 1

    def curve(cnt):
        total, acc, out, marks = sum(cnt.values()), 0, {}, [.1, .2, .3, .4, .5, .6, .7, .8, .9]
        at = {}
        for i, (_, n) in enumerate(sorted(cnt.items(), key=lambda x: (-x[1], x[0])), 1):
            acc += n
            while marks and acc >= marks[0] * total:
                out[f'{marks.pop(0):.0%}'] = i
            if i in (10, 25, 50, 100, 200, 500, 1000, 2000, 5000):
                at[str(i)] = round(acc / total, 4)
        return dict(uses=total, patterns=len(cnt), once=sum(1 for n in cnt.values() if n == 1),
                    patterns_needed_for_share=out, share_covered_by_top=at)
    back = sum(u['back_reference'] for u in sents)
    summary = dict(
        side='work', units=dict(collections.Counter(u['kind'] for u in units)),
        sentences=len(sents), back_reference_sentences=back, back_reference_share=round(back / len(sents), 4),
        clause_classes=dict(klass.most_common()),
        clause_curve_all=curve(count), clause_curve_without_back_references=curve(free),
        whole_sentence_curve=curve(sent))
    write_json(os.path.join(RESULTS, 'census.json'), summary)
    with open(os.path.join(RESULTS, 'clause_patterns.tsv'), 'w') as f:
        w = csv.writer(f, delimiter='\t', lineterminator='\n', quoting=csv.QUOTE_NONE, quotechar=None, escapechar='\\')
        w.writerow(['uses', 'uses_without_back_reference', 'class', 'pattern'])
        for k, n in sorted(count.items(), key=lambda x: (-x[1], x[0]))[:2000]:
            w.writerow([n, free[k], *k])
    print(json.dumps(summary, indent=1))


if __name__ == '__main__':
    main()
