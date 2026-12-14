"""One record per card, split in two files. Prints counts only, never text."""
import collections, json, os
from common import BUILD, SPLIT, bulk, in_scope, manifest, oracle_id, write_jsonl
from lexicon import LIST, faces
from oracle_text import Words, back_reference, units
from split import side as assign


def main():
    words = Words(json.load(open(LIST)))
    split = dict(l.rstrip('\n').split('\t') for l in open(SPLIT))
    out = {'train': [], 'heldout': []}
    for c in sorted((c for c in bulk() if in_scope(c)), key=oracle_id):
        us = []
        for f, (name, tl, text) in enumerate(faces(c)):
            for u in units(text, name, tl, words):
                us.append(dict(face=f, **u, back_reference=back_reference(u['text'])))
        out[split[oracle_id(c)]].append(dict(
            oracle_id=oracle_id(c), name=c['name'], types=[tl for _, tl, _ in faces(c)], oracle_text='\n//\n'.join(t for _, _, t in faces(c)), units=us))
    # train = work + dev. Grammar work reads work only; dev is for blind checks while developing.
    dev = manifest()['dev']
    name = lambda r: 'dev' if assign(r['oracle_id'], dev['salt'], dev['dev_percent']) == 'heldout' else 'work'
    for part in ('work', 'dev'):
        out[part] = [r for r in out['train'] if name(r) == part]
    for side, rows in out.items():
        write_jsonl(os.path.join(BUILD, side + '.jsonl'), rows)
        n = collections.Counter(u['kind'] for r in rows for u in r['units'])
        print(side, len(rows), 'cards', dict(n))


if __name__ == '__main__':
    main()
