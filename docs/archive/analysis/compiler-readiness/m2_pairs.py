"""Measurement 2: sentence -> form pairs, trust tiers, alignment failures. Writes out/pairs.jsonl."""
import collections, json, os

import data, text as T
from m1_comments import flat


def units(block, face_text, name):
    """The block's abilities [(kind, text)]: the face's Oracle lines its comments hold (a comment may wrap over
    several lines, or carry a note), else the comments as written."""
    joined = flat(T.strip_reminder('\n'.join(block['comments'])))
    found = []
    for l in T.strip_lines(face_text).split('\n'):
        if l and flat(l) in joined:
            joined = joined.replace(flat(l), '\x00', 1)
            found.append(l)
    return T.abilities('\n'.join(found) if found else '\n'.join(block['comments']), name)


def align(abil, forms):
    """[(abilities, forms, how)]: one ability with its own forms where the block allows it."""
    if len(abil) == len(forms) and all(k == 'keyword' for k, _ in abil):
        return [([a], [f], 'keyword') for a, f in zip(abil, forms)]
    if len(abil) == 1:
        return [(abil, forms, '1:1' if len(forms) == 1 else '1:n')]
    if not abil:
        return []
    return [(abil, forms, 'n:1' if len(forms) == 1 else 'n:n')]


def build(cards):
    rec, tmpl = data.latest(data.record()), data.template_written()
    pairs, fail = [], collections.Counter()
    why, tiers = collections.Counter(), collections.Counter()
    for c in cards:
        stem = c['stem']
        t, reason = data.tier(c['hash'], rec.get(stem, []))
        c['tier'] = t
        tiers[t] += 1
        why[f'{t}: {reason}'] += 1
        faces = dict(data.raw(stem) or [])
        bs, orphans, dangling = data.blocks(c)
        fail['forms'] += sum(len(f['forms']) for f in c['faces'])
        fail['blocks'] += len(bs)
        fail['forms with no comment above (first on the face)'] += sum(len(o['forms']) for o in orphans)
        fail['comments with no form below'] += len(dangling)
        fail['comments inside a form'] += sum(b['inner'] for b in bs)
        for b in bs:
            name = b['face'] or c['faces'][0]['name']
            for abil, forms, how in align(units(b, faces.get(name, ''), name), b['forms']):
                fail[f'alignment {how}'] += 1
                for i, (kind, s) in enumerate(abil):
                    pairs.append({'card': stem, 'oracle_id': stem.rsplit('--', 1)[1], 'hash': c['hash'], 'tier': t,
                                  'template': tmpl.get(stem), 'name': name, 'header': b['header'], 'how': how, 'unit': kind,
                                  'ability': s, 'sentences': [s] if kind == 'keyword' else T.sentences(s),
                                  'kind': forms[0]['head'], 'forms': [f['src'] for f in forms],
                                  'toks': [f['toks'] for f in forms], 'ir': [f['ir'] for f in forms]})
    return pairs, {'cards per tier': dict(tiers), 'why': dict(why), 'alignment': dict(fail),
                   'forms refused when compiled alone': sum(bool(f['err']) for c in cards for x in c['faces'] for f in x['forms'])}


def main(cards):
    pairs, r = build(cards)
    with open(os.path.join(data.OUT, 'pairs.jsonl'), 'w') as f:
        for p in pairs:
            for s in p['sentences']:
                f.write(json.dumps({'oracle_id': p['oracle_id'], 'hash': p['hash'], 'tier': p['tier'], 'align': p['how'],
                                    'sentences_in_ability': len(p['sentences']), 'sentence': s, 'kind': p['kind'],
                                    'form': ' '.join(p['forms']), 'template': bool(p['template'])}, ensure_ascii=False) + '\n')
    per = collections.defaultdict(collections.Counter)
    for p in pairs:
        own = p['how'] in ('1:1', '1:n', 'keyword')
        per[p['tier']]['sentences'] += len(p['sentences'])
        per[p['tier']]['abilities'] += 1
        per[p['tier']]['abilities with a form of their own'] += own
        per[p['tier']]['one sentence, own form'] += own and len(p['sentences']) == 1
        per[p['tier']]['keywords'] += p['unit'] == 'keyword'
        per[p['tier']]['from template-written cards'] += bool(p['template'])
    r['pairs per tier'] = {k: dict(v) for k, v in sorted(per.items())}
    return pairs, r


if __name__ == '__main__':
    cs, _ = data.corpus_cards()
    T.set_subtypes([c['type_line'] for c in cs])
    p, r = main(data.extracted())
    print(json.dumps(r, indent=1))
