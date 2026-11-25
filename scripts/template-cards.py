#!/usr/bin/env python3
"""Write the cards whose every line is an exact known template (standard library only).

    scripts/template-cards.py [--write] [--list NAME]

Considers the in-scope cards (target/corpus/cards.jsonl) not played, not named by an open or
quarantined gap, with the normal layout. A card qualifies when its text, reminder text removed, is
empty or only keywords of the tables below; anything else is refused, never guessed. Reports
what it would write and what refused the rest; --write imports the raw files (Scryfall's cached
bulk file), writes cards/oracle/*.card (a vanilla card stays raw only) and runs `tcg check` on
them: a file that isn't playable is deleted and reported.
"""
import collections, glob, importlib.util, os, re, subprocess, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import corpus, scryfall_bulk  # noqa: E402

ROOT = corpus.ROOT
spec = importlib.util.spec_from_file_location('imp', os.path.join(ROOT, 'scripts/scryfall-import.py'))
imp = importlib.util.module_from_spec(spec)
spec.loader.exec_module(imp)

PLAIN = {'flying', 'trample', 'vigilance', 'haste', 'reach', 'first strike', 'double strike', 'lifelink',
         'defender', 'deathtouch', 'flash', 'menace', 'prowess', 'hexproof', 'shroud', 'indestructible',
         'swampwalk', 'forestwalk', 'islandwalk', 'mountainwalk', 'plainswalk', 'convoke', 'cascade',
         'changeling', 'wither', 'infect', 'exalted', 'intimidate', 'shadow', 'devoid', 'fear', 'persist',
         'undying', 'storm', 'delve', 'battle cry', 'split second', 'mentor', 'soulbond', 'rebound'}
MANA = r'((?:\{(?:\d+|[WUBRGC]|[WUBRG2]/[WUBRG])\})+)'
NUMBERED = ('toxic', 'bushido', 'annihilator', 'afterlife', 'crew', 'saddle')
MANA_ARG = ('cycling', 'madness', 'unearth', 'ninjutsu', 'evoke', 'dash', 'ward', 'morph', 'megamorph',
            'disguise', 'cumulative upkeep', 'flashback')
COST_ARG = ('echo', 'blitz', 'foretell', 'plot')
COLORS = ('white', 'blue', 'black', 'red', 'green')
TYPES = {'artifacts': 'artifact', 'creatures': 'creature', 'enchantments': 'enchantment', 'lands': 'land'}


def keyword(k):
    """A keyword's code, or None."""
    k = k.strip()
    low = k.lower()
    if low in PLAIN:
        return [f'(keyword {low.replace(" ", "-")})']
    if m := re.fullmatch(rf'({"|".join(NUMBERED)}) (\d+)', low):
        return [f'(keyword {m[1]} {m[2]})']
    if m := re.fullmatch(rf'(?i:({"|".join(MANA_ARG)})) {MANA}', k):
        return [f'(keyword {m[1].lower().replace(" ", "-")} {m[2]})']
    if m := re.fullmatch(rf'(?i:({"|".join(COST_ARG)})) {MANA}', k):
        return [f'(keyword {m[1].lower()} (cost {m[2]}))']
    if m := re.fullmatch(rf'(?i:(plains|island|swamp|mountain|forest)cycling) {MANA}', k):
        return [f'(keyword typecycling (subtype {m[1].lower()}) {m[2]})']
    if m := re.fullmatch(rf'(?i:basic landcycling) {MANA}', k):
        return [f'(keyword typecycling (and land (supertype basic)) {m[1]})']
    if m := re.fullmatch(r'affinity for (artifacts|enchantments)', low):
        return [f'(keyword affinity {TYPES[m[1]]})']
    if m := re.fullmatch(r'protection (from [a-z ,]+)', low):
        out = []
        for q in re.split(r',? and from |, from ', m[1].removeprefix('from ')):
            if q in COLORS:
                out.append(f'(protection (color {q}))')
            elif q in TYPES:
                out.append(f'(protection {TYPES[q]})')
            elif q in ('multicolored', 'monocolored'):
                out.append(f'(protection {q})')
            else:
                return None
        return [f'(static (affect this {" ".join(out)}))']
    return None


def split(line):
    """A keyword line's keywords: commas and semicolons, but not those inside a protection list."""
    out = []
    for p in re.split(r'[,;]\s*', line):
        if out and re.match(r'(and )?from ', p):
            out[-1] += ', ' + p
        else:
            out.append(p)
    return out


def code(text):
    """The card's abilities as lines of code under their text, or (None, what refused it)."""
    out = []
    for line in text.split('\n'):
        bare = re.sub(r'\s*\([^()]*\)', '', line).strip()
        if not bare:
            continue
        out.append(f'  ; {line}')
        for k in split(bare):
            c = keyword(k)
            if c is None:
                return None, k
            out += ['  ' + x for x in c]
    return out, None


def fields(c):
    left, _, right = c['type_line'].partition(' — ')
    sup = [w.lower() for w in left.split() if w in ('Legendary', 'Snow', 'Basic', 'World')]
    types = [w.lower() for w in left.split() if w.lower() not in sup]
    right = right.replace('Time Lord', 'Time-Lord').lower()
    out = [f'(card "{c["name"]}"', f'  (oracle-id "{c["oracle_id"]}")']
    if c.get('mana_cost'):
        out.append(f'  (cost {c["mana_cost"]})')
    if sup:
        out.append(f'  (supertypes {" ".join(sup)})')
    out.append(f'  (types {" ".join(types)})')
    if right:
        out.append(f'  (subtypes {right})')
    if c.get('color_indicator'):
        names = dict(zip('WUBRG', COLORS))
        out.append(f'  (colors {" ".join(names[x] for x in c["color_indicator"])})')
    if 'power' in c:
        if not (c['power'].isdigit() and c['toughness'].isdigit()):
            return None
        out.append(f'  (pt {c["power"]} {c["toughness"]})')
    return out


def main():
    blocked = set()
    for l in open(os.path.join(ROOT, 'cards/gaps.tsv')):
        f = l.rstrip('\n').split('\t')
        if len(f) > 6 and f[1] != 'built':
            blocked |= set(f[6].split(','))
    have = {os.path.basename(p).rsplit('--', 1)[1][:-5] for p in glob.glob(os.path.join(ROOT, 'cards/oracle/*.card'))}
    want = {c['id'] for c in corpus.load() if not c['ours'] and c['id'] not in have and c['id'] not in blocked
            and c['layout'] == 'normal' and len(c['faces']) == 1}
    picked, refused, other = [], collections.Counter(), 0
    for c in scryfall_bulk.records('oracle_cards'):
        if c.get('oracle_id') not in want or c['layout'] != 'normal':
            continue
        body, why = code(c.get('oracle_text', ''))
        head = fields(c)
        # {S} costs aren't supported (a vanilla card's reminder text explains one).
        if body is None or head is None or 'loyalty' in c or 'defense' in c or '{S}' in c.get('mana_cost', ''):
            if body is None and len(why) < 30 and not why.endswith('.'):
                refused[re.sub(r'\{.*|\d+', '#', why.lower())] += 1
            other += 1
            continue
        text = '\n'.join(head + body) + ')\n'
        # A vanilla card the raw parser reads exactly needs no .card file.
        vanilla = not body and 'Time Lord' not in c['type_line']
        picked.append((c, None if vanilla else text))
    picked.sort(key=lambda x: x[0]['name'])
    n = sum(t is None for _, t in picked)
    print(f'{len(picked)} cards: {n} vanilla (raw only), {len(picked) - n} with a .card file; {other} refused')
    print('refused by:', ', '.join(f'{k} {v}' for k, v in refused.most_common(60)))
    if '--write' not in sys.argv:
        return
    rulings = imp.rulings_by_oracle_id()
    files = []
    for c, text in picked:
        stem = f'{imp.slug(c["name"])}--{c["oracle_id"]}'
        with open(os.path.join(ROOT, f'cards/raw/{stem}.txt'), 'w') as f:
            f.write(imp.raw_text(c))
        rs = sorted(rulings.get(c['oracle_id'], []), key=lambda r: (r['published_at'], r['comment']))
        if rs:
            with open(os.path.join(ROOT, f'cards/rulings/{stem}.txt'), 'w') as f:
                f.write(f'name: {c["name"]}\noracle_id: {c["oracle_id"]}\nsource: Scryfall rulings API\n\n')
                f.writelines(f'- {r["published_at"]} ({r["source"]}): {r["comment"]}\n' for r in rs)
        if text:
            files.append(f'cards/oracle/{stem}.card')
            with open(os.path.join(ROOT, files[-1]), 'w') as f:
                f.write(text)
    bad = 0
    for f in files:
        r = subprocess.run(['./target/release/tcg', 'check', f], cwd=ROOT, capture_output=True, text=True, timeout=60)
        if r.returncode or not r.stdout.strip().endswith(': playable'):
            bad += 1
            os.remove(os.path.join(ROOT, f))
            print('not playable, deleted:', (r.stdout + r.stderr).strip()[:200])
    print(f'{len(files) - bad} .card files written, {bad} deleted')
    if '--list' in sys.argv:
        name = sys.argv[sys.argv.index('--list') + 1]
        with open(os.path.join(ROOT, f'cards/sets/{name}.tsv'), 'w') as f:
            f.write('# n\toracle_id\tname\n')
            f.writelines(f'{i}\t{c["oracle_id"]}\t{c["name"]}\n' for i, (c, _) in enumerate(picked, 1))


main()
