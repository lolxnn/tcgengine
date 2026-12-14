"""Oracle text to the typed IR, for other software: `bin/oracle read < CARDS`.

CARDS: Scryfall card objects, as a JSON list or one object a line (the fields used: name, oracle_id, type_line,
oracle_text, card_faces). Each card goes the way of the measured cards (prepare.py, measure.py): split into sentences,
normalized, parsed (one process per sentence at a time, limited in memory), then compiled and typed by `ir read`. Every
card gets an IR: an ability that a stage refused is `(unread stage (reasons) text)` (docs/ir-format.md). Nothing is guessed.
"""
import json, subprocess, sys
from common import oracle_id
from lexicon import LIST, faces
from oracle_text import Words, units
import measure


def cards_in(s):
    s = s.strip()
    if s.startswith('['):
        return json.loads(s)
    return [json.loads(line) for line in s.splitlines() if line.strip()]


def main():
    exe = sys.argv[1]   # the fragarach binary
    cs = cards_in(sys.stdin.read())
    words = Words(json.load(open(LIST)))
    rows = []   # (card, face, types, ability, kind, label, text): the columns of build/cards_*.tsv but the tree
    for c in cs:
        for f, (name, tl, text) in enumerate(faces(c)):
            for u in units(text, name, tl, words):
                rows.append((c, f, tl, u))
    trees = measure.parse_all(sorted({u['text'] for _, _, _, u in rows}))
    lines = ['\t'.join([oracle_id(c), c['name'], str(f), tl, str(u['ability']), u['kind'], u['label'] or '', trees[u['text']][3] or '-',
                        u['text']]) + '\n' for c, f, tl, u in rows]
    out = subprocess.run([exe, 'ir', 'read'], input=''.join(lines), capture_output=True, text=True, check=True).stdout
    sys.stdout.write(out)
    done = {oracle_id(c) for c, _, _, _ in rows}
    for c in cs:   # a card with no text to read (a vanilla creature) has no units
        if oracle_id(c) not in done:
            print(f'(card {json.dumps(c["name"])} (oracle-id {json.dumps(oracle_id(c))}))')


if __name__ == '__main__':
    main()
