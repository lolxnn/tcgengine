"""One record per card, in build/work.jsonl. Every card is work: the blind split is retired (arch:
fragarach.measure.split). Prints counts only."""
import collections, json, os
from common import BUILD, bulk, in_scope, oracle_id, write_jsonl
from lexicon import LIST, faces
from oracle_text import Words, back_reference, units


def main():
    words = Words(json.load(open(LIST)))
    rows = []
    for c in sorted((c for c in bulk() if in_scope(c)), key=oracle_id):
        us = []
        for f, (name, tl, text) in enumerate(faces(c)):
            for u in units(text, name, tl, words):
                us.append(dict(face=f, **u, back_reference=back_reference(u['text'])))
        rows.append(dict(oracle_id=oracle_id(c), name=c['name'], types=[tl for _, tl, _ in faces(c)],
                         oracle_text='\n//\n'.join(t for _, _, t in faces(c)), units=us))
    write_jsonl(os.path.join(BUILD, 'work.jsonl'), rows)
    n = collections.Counter(u['kind'] for r in rows for u in r['units'])
    print('work', len(rows), 'cards', dict(n))


if __name__ == '__main__':
    main()
