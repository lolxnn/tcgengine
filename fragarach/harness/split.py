"""Fix the held-out split, once. Refuses to change an existing split file."""
import hashlib, os
from common import SPLIT, bulk, in_scope, manifest, oracle_id


def side(oid, salt, percent):
    return 'heldout' if int(hashlib.sha256(f'{salt}:{oid}'.encode()).hexdigest(), 16) % 100 < percent else 'train'


def main():
    m = manifest()['split']
    ids = sorted({oracle_id(c) for c in bulk() if in_scope(c)})
    out = ''.join(f'{i}\t{side(i, m["salt"], m["heldout_percent"])}\n' for i in ids)
    if os.path.exists(SPLIT):
        if open(SPLIT).read() != out:
            raise SystemExit('inputs/split.tsv differs from the manifest definition: never regenerate it')
    else:
        open(SPLIT, 'w').write(out)
    print(f'{len(ids)} cards, {out.count("heldout")} held out')


if __name__ == '__main__':
    main()
