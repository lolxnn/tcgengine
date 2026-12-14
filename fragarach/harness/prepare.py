"""One record per card, split in two files. Prints counts only, never text."""
import collections, json, os
from common import BUILD, bulk, in_scope, oracle_id, side, write_jsonl
from lexicon import LIST, faces
from oracle_text import Words, back_reference, units


def main():
    words = Words(json.load(open(LIST)))
    out = {'train': [], 'heldout': []}
    for c in sorted((c for c in bulk() if in_scope(c)), key=oracle_id):
        us = []
        for f, (name, tl, text) in enumerate(faces(c)):
            for u in units(text, name, tl, words):
                us.append(dict(face=f, **u, back_reference=back_reference(u['text'])))
        out['heldout' if side(oracle_id(c)) == 'heldout' else 'train'].append(dict(
            oracle_id=oracle_id(c), name=c['name'], types=[tl for _, tl, _ in faces(c)], oracle_text='\n//\n'.join(t for _, _, t in faces(c)), units=us))
    # train = work + dev. Grammar work reads work only; dev is for blind checks while developing.
    for part in ('work', 'dev'):
        out[part] = [r for r in out['train'] if side(r['oracle_id']) == part]
    for part, rows in out.items():
        write_jsonl(os.path.join(BUILD, part + '.jsonl'), rows)
        n = collections.Counter(u['kind'] for r in rows for u in r['units'])
        print(part, len(rows), 'cards', dict(n))


if __name__ == '__main__':
    main()
