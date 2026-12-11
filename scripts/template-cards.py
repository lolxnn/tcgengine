#!/usr/bin/env python3
"""Write the cards whose every line is an exact known template (standard library only).

    scripts/template-cards.py [--reuse] [--top N] [--write] [--list NAME]
    scripts/template-cards.py --selftest
    scripts/template-cards.py --draft NAME… | --draft --file NAMES   drafts for an agent (target/drafts/)
    scripts/template-cards.py --line-selftest    drafts of converted abilities: coverage and precision
    scripts/template-cards.py --draft-selftest   whole drafts of converted cards: the card's own IR?
    scripts/template-cards.py --two-ways         ability texts converted cards say with different code

Drafts (toolchain step 6): each ability whose code is known is filled in under its Oracle text, the
others are a `; TODO` line, in target/drafts/, never cards/oracle. A text is known when it is a keyword
of the tables, when two converted cards or more have it and all say it the same way, or from its
shape's template (three cards or more, all given back by it); never from one example, never a text
linked to another ability (607). Filled-in lines are reviewed like the rest: they stay in the blind
check.

Considers the in-scope cards (target/corpus/cards.jsonl) not played, not named by an open or
quarantined gap, with the normal layout (--top: of EDHREC rank N or better). A card qualifies when
its text, reminder text removed, is empty or only keywords of the tables below; with --reuse, also
abilities whose text is word for word one of a converted card's, with a block of code of its own
there (not linked to another ability, 607); anything else is refused, never guessed.
--selftest writes each converted card again from the other cards' lines, and reports those whose
compiled form differs. Reports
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
         'undying', 'storm', 'delve', 'battle cry', 'split second', 'mentor', 'soulbond', 'rebound',
         'flanking', 'horsemanship'}
MANA = r'((?:\{(?:\d+|[WUBRGC]|[WUBRG2]/[WUBRG])\})+)'
NUMBERED = ('toxic', 'bushido', 'annihilator', 'afterlife', 'crew', 'saddle', 'soulshift')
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


# Text or code that another ability of the same card completes (607): never reused alone.
# "The following ability" names the card's own next ability, and so does backup's (its reminder text,
# which says so, is removed before matching): Scorn-Blade Berserker came out granting another backup
# card's double strike (2026-11-30).
LINKED = re.compile(
    r'\b(chosen|exiled with|exiled cards?|noted|that color|that type|that name|the last|following|backup)\b', re.I)
LINKED_CODE = re.compile(r'\((linked|chosen|remember|grant-own|hidden|exile-linked|noted)\b|\(additional-cost\b')


LEARNED_BY_SHAPE = collections.defaultdict(set)
# (ability text, code) -> the card files that say it so: for the report of texts written two ways.
WHERE = collections.defaultdict(list)


def groups(text):
    """The abilities of an Oracle text: its lines, a modal one with its bullets."""
    out = []
    for line in text.split('\n'):
        if line.startswith('•') and out:
            out[-1].append(line)
        elif line.strip():
            out.append([line])
    return out


def normal(lines, name):
    """What an ability says, whichever card has it: no reminder text, its own name as ~."""
    s = re.sub(r'\s*\([^()]*\)', '', ' '.join(x.strip() for x in lines))
    s = s.replace(name, '~')
    if ',' in name:
        s = re.sub(r'\b' + re.escape(name.split(',')[0]) + r'\b', '~', s)
    s = re.sub(r'\b[Tt]his (creature|artifact|enchantment|land|Aura|Equipment|Vehicle|permanent)\b', '~', s)
    return re.sub(r'\s+', ' ', s).strip()


def blocks(path):
    """A card file's (comment lines, code lines) pairs."""
    out = []
    for line in open(path).read().rstrip().split('\n')[1:]:
        if line.startswith('  ; '):
            if not out or out[-1][1]:
                out.append(([], []))
            out[-1][0].append(line[4:])
        elif out:
            out[-1][1].append(line)
    return out


def learn():
    """The code of each ability text that a converted card has as one of its abilities, word for
    word, with a block of code of its own."""
    cards = {c['id']: c for c in corpus.load()}
    found = collections.defaultdict(collections.Counter)
    for path in glob.glob(os.path.join(ROOT, 'cards/oracle/*.card')):
        c = cards.get(os.path.basename(path).rsplit('--', 1)[1][:-5])
        if not c or c['layout'] != 'normal' or len(c['faces']) != 1:
            continue
        whole = {normal(g, c['name']) for g in groups(c['faces'][0].get('oracle_text') or '')}
        bs = blocks(path)
        # Every ability under its own text: else a block could hold a second one's code too.
        if {normal(t, c['name']) for t, b in bs if b} != whole - {''}:
            continue
        for i, (text, body) in enumerate(bs):
            key = normal(text, c['name'])
            b = '\n'.join(body).rstrip()
            if i == len(bs) - 1 and b.endswith(')'):
                b = b[:-1].rstrip()  # the card's own
            if (key not in whole or not b or b.count('(') != b.count(')') or c['name'] in b
                    or LINKED.search(key) or LINKED_CODE.search(b)):
                continue
            found[key][b] += 1
            WHERE[(key, b)].append(os.path.basename(path))
    for key in found:
        LEARNED_BY_SHAPE[shape(key)[0]].add(key)
    return found


WORDS = {'two': 2, 'three': 3, 'four': 4, 'five': 5, 'six': 6, 'seven': 7, 'eight': 8, 'nine': 9, 'ten': 10}
SLOT = re.compile(r'(?P<mana>(?:\{(?:\d+|[WUBRGCX]|[WUBRG2]/[WUBRGP])\})+)|(?P<num>\d+)|\b(?P<word>'
                  + '|'.join(WORDS) + r')\b|\b(?P<color>white|blue|black|red|green)\b')


def shape(key):
    """An ability text with its numbers, mana and colors as slots, and their values in code."""
    values = []

    def put(m):
        kind = m.lastgroup
        values.append(str(WORDS[m['word']]) if kind == 'word' else m[0])
        return f'<{kind}>'
    return SLOT.sub(put, key), values


def fill(template, values):
    return re.sub(r'⟨(\d+)⟩', lambda m: values[int(m[1])], template)


def abstract(body, values):
    """The code with each slot's value marked; None when it isn't clear which is which."""
    if len(set(values)) != len(values):
        return None
    for i, v in enumerate(values):
        pat = re.escape(v) if v.startswith('{') else rf'(?<![\w/{{⟨]){re.escape(v)}(?![\w/}}⟩])'
        body, n = re.subn(pat, f'⟨{i}⟩', body)
        if n == 0:
            return None
    return body


def templates(learned, but=None):
    """shape -> (template, the values each slot has had): those that give back the code of every
    card with the shape, at least three of them (`but`: not counting one (key, code))."""
    by = collections.defaultdict(list)
    for key, bodies in learned.items():
        sh, values = shape(key)
        if values:
            body = collections.Counter(bodies)
            if but and but[0] == key and but[1] in body:
                body[but[1]] -= 1
            top = body.most_common(1)[0]
            if top[1] > 0:
                by[sh].append((values, top[0]))
    out = {}
    for sh, have in by.items():
        if len(have) < 3:
            continue
        for values, body in have:
            t = abstract(body, values)
            if t and all(fill(t, v) == b for v, b in have):
                out[sh] = (t, [set(col) for col in zip(*(v for v, _ in have))])
                break
    return out


def pick(learned, key, but=None, shapes=None):
    """The code most cards have for an ability text (`but`: one card's own block doesn't count); else
    what the template of its shape gives, where a slot's value is one it has had, or the slot has had
    at least three."""
    have = collections.Counter((learned or {}).get(key, {}))
    if but in have:
        have[but] -= 1
    best = have.most_common(1)
    if best and best[0][1] > 0:
        return best[0][0]
    sh, values = shape(key)
    if not shapes or not values or sh not in shapes:
        return None
    t, seen = shapes[sh]
    if any(v not in s and len(s) < 3 for v, s in zip(values, seen)):
        return None
    return fill(t, values)


def pick_strict(learned, key, but=None, shapes=None):
    """`pick` as a draft for an agent may use it (toolchain step 6): a text is filled in only when at
    least two converted cards have it and every one says it with the same code (one example could be
    the wrong one), or from its shape's template (three cards or more, every one given back by it).
    `but`: one card's own block doesn't count (the self-test)."""
    have = collections.Counter((learned or {}).get(key, {}))
    if but in have:
        have[but] -= 1
    codes = [b for b, n in have.items() if n > 0]
    if len(codes) == 1 and have[codes[0]] >= 2:
        return codes[0]
    if codes:
        return None
    return pick(None, key, None, shapes)


def nearest(texts):
    """For each Oracle text, the converted cards that say it (`tcg-lsp --nearest`, the language server's
    sentence search): ('exact' | 'near' | 'none', [up to three card names]). Nothing when the server
    isn't built."""
    exe = os.path.join(ROOT, 'target/release/tcg-lsp')
    if not texts or not os.path.exists(exe):
        return [('none', [])] * len(texts)
    r = subprocess.run([exe, '--nearest', '--root', ROOT], input='\n'.join(t.replace('\n', ' ') for t in texts) + '\n',
                       capture_output=True, text=True, timeout=120)
    out = [(f[0], f[1:]) for f in (l.split('\t') for l in r.stdout.splitlines())]
    return out if len(out) == len(texts) else [('none', [])] * len(texts)


# What a line does that another ability of the same card may refer back to (607): when the card has a
# linked text anywhere, a line doing one of these is never filled in (Nautiloid Ship's "exile up to …" is
# plain alone; its third ability's "exiled with this" makes it `exile-linked`, 2026-12-01).
LINKS_TO = re.compile(r'\b(exiles?|choose|chooses|note|notes|secretly)\b', re.I)


def draft(c, learned, shapes, own=None, hints=True):
    """A draft of a card for an agent to complete: the fields, then each ability's Oracle text, with its
    code under it when a keyword or `pick_strict` knows it, else a TODO line naming the converted cards
    that say it, or the nearest ones (never filled in from them: one example could be the wrong one).
    Whole-card rules a line alone can't see (`--draft-selftest`, 2026-12-01):
    - a power or toughness that isn't a number (`*`, `1+*`) gets no (pt) field: a TODO says so;
    - when any ability of the card is linked (607), no line that exiles, chooses or notes is filled in;
    - an instant's or sorcery's lines are one (spell …), joined in the order written (608.2c): when they
      can't all be filled and joined, none is.
    `own`: {ability text: the card's own code}, left out (the self-test); `hints`: name the cards that
    say a TODO's text (one language-server search). (lines, known, total)."""
    head = fields(c)
    if head is None:
        head = (fields({k: v for k, v in c.items() if k not in ('power', 'toughness')}) or []) + [
            f'  ; TODO: power/toughness {c["power"]}/{c["toughness"]} is not a number: no (pt) field; say it as '
            'converted cards with such a P/T do']
    gs = [g for g in groups(c.get('oracle_text') or '') if re.sub(r'\s*\([^()]*\)', '', g[0]).strip()]
    linked = any(LINKED.search(normal(g, c['name'])) for g in gs)
    entries = []  # [Oracle lines, code lines or None]
    for g in gs:
        bare = re.sub(r'\s*\([^()]*\)', '', g[0]).strip()
        ks = [keyword(k) for k in split(bare)] if len(g) == 1 else [None]
        body = ['  ' + x for k in ks for x in k] if all(ks) else None
        if body is None:
            key = normal(g, c['name'])
            mine = (own or {}).get(key)
            use = shapes
            if mine and (learned.get(key) or {}).get(mine):
                near = {k: v for k, v in learned.items() if k in LEARNED_BY_SHAPE.get(shape(key)[0], ())}
                use = templates(near, (key, mine))
            refuse = LINKED.search(key) or (linked and LINKS_TO.search(key))
            b = None if refuse else pick_strict(learned, key, mine, use)
            body = b.split('\n') if b else None
        entries.append([g, body])
    # One (spell …): joined when every spell line is known, else every one is left to the agent.
    spells = [e for e in entries if e[1] is None or e[1][0].startswith('  (spell')]
    if len(spells) > 1 and any(e[1] and e[1][0].startswith('  (spell') for e in spells):
        lines = [x for e in entries for x in [f'  ; {l}' for l in e[0]] + (e[1] or [])]
        joined = one_spell(lines) if all(e[1] for e in entries) else None
        if joined is None:
            for e in spells:
                e[1] = None
        else:
            return finish(head + joined, [], len(entries), len(entries), c)
    out = list(head)
    known = 0
    todo = []  # (line of out, the ability's Oracle text)
    for g, body in entries:
        out += [f'  ; {line}' for line in g]
        if body:
            known += 1
            out += body
        else:
            todo.append((len(out), ' '.join(g)))
            out.append('  ; TODO: write this ability')
    # An instant or sorcery whose lines are all keywords (cascade, suspend) still has its spell ability,
    # one with no effect (Into the Time Vortex).
    spell_card = re.search(r'\b(Instant|Sorcery)\b', c['type_line'].partition(' — ')[0])
    if spell_card and not todo and not any(l.startswith('  (spell') for l in out):
        out.append('  (spell)')
    return finish(out, todo if hints else [], known, len(entries), c)


def finish(out, todo, known, total, c):
    """The TODO lines named with the converted cards that say their text, or the nearest."""
    # One search for all the TODO lines; the card itself doesn't count (a redraft of a converted one).
    said = {'exact': 'said so by', 'near': 'nearest'}
    for (i, _), (kind, cards) in zip(todo, nearest([t for _, t in todo])):
        cards = [x for x in cards if x != c['name']]
        out[i] += f' ({said[kind]}: {", ".join(cards)})' if cards and kind in said else ' (no converted card says it)'
    return out, known, total


def same_meaning(a, b, types='instant'):
    """Whether two blocks of ability code compile to the same IR (binding names and prelude selectors
    don't count), each as the one ability of a test card of these types."""
    tmp = os.path.join(ROOT, 'target/template-selftest')
    os.makedirs(tmp, exist_ok=True)
    out = []
    for i, body in enumerate((a, b)):
        p = os.path.join(tmp, f'meaning-{i}.card')
        with open(p, 'w') as f:
            f.write(f'(card "Test" (types {types})\n{body})\n')
        r = subprocess.run(['./target/release/tcg', 'ir', p], cwd=ROOT, capture_output=True, text=True, timeout=60)
        out.append(r.stdout if 'error' not in r.stdout[:200] else None)
    return out[0] is not None and out[0] == out[1]


def line_selftest():
    """Each ability of each converted card drafted from the other cards' lines: how many a draft fills
    in (coverage), and how many of those are the card's own code (precision; each one that isn't is
    listed)."""
    learned = learn()
    shapes = templates(learned)
    cards = {c['id']: c for c in corpus.load()}
    filled = right = total = 0
    wrong = []
    for path in sorted(glob.glob(os.path.join(ROOT, 'cards/oracle/*.card'))):
        c = cards.get(os.path.basename(path).rsplit('--', 1)[1][:-5])
        if not c or c['layout'] != 'normal' or len(c['faces']) != 1:
            continue
        bs = blocks(path)
        for i, (text, body) in enumerate(bs):
            b = '\n'.join(body).rstrip()
            if i == len(bs) - 1 and b.endswith(')'):
                b = b[:-1].rstrip()
            key = normal(text, c['name'])
            if not b or LINKED.search(key) or all(keyword(k) for k in split(key)):
                continue
            total += 1
            use = shapes
            if (learned.get(key) or {}).get(b):
                near = {k: v for k, v in learned.items() if k in LEARNED_BY_SHAPE.get(shape(key)[0], ())}
                use = templates(near, (key, b))
            got = pick_strict(learned, key, b, use)
            if got is None:
                continue
            filled += 1
            types = ' '.join(w.lower() for w in c['type_line'].partition(' — ')[0].split()
                             if w.lower() in ('artifact', 'creature', 'enchantment', 'land', 'planeswalker',
                                              'instant', 'sorcery', 'battle'))
            if got == b or same_meaning(got, b, types or 'instant'):
                right += 1
            else:
                wrong.append((os.path.basename(path), key))
    print(f'{total} abilities (keywords aside): a draft fills in {filled} ({100 * filled / max(total, 1):.1f}%), '
          f'{right} of them meaning what the card\'s own code means, by compiled IR '
          f'({100 * right / max(filled, 1):.2f}%)')
    for f, k in wrong:
        print(f'  differs in meaning: {f}: {k[:100]}')


def two_ways():
    """Ability texts that converted cards say with code of different meaning (by compiled IR): each is
    two readings of the text, at least one of them wrong, or a case the text alone doesn't settle.
    Texts written differently with the same meaning are counted, not listed."""
    learned = learn()
    n = same = 0
    for key, bodies in sorted(learned.items()):
        if len(bodies) < 2:
            continue
        ways = bodies.most_common()
        top = ways[0][0]
        differ = [(b, k) for b, k in ways[1:] if not same_meaning(top, b, 'creature')]
        if not differ:
            same += 1
            continue
        n += 1
        print(f'## {key}')
        for b, count in [(top, ways[0][1])] + differ:
            files = WHERE[(key, b)]
            print(f'  {count}x ({", ".join(files[:3])}{", …" if len(files) > 3 else ""}):')
            print('    ' + b.strip().replace('\n', '\n    '))
    print(f'{n} ability texts said with different meanings (listed); {same} more written differently with '
          f'the same meaning')


def one_spell(out):
    """Several spell abilities, one after the other, as one (608.2c: in the order written); None if
    they can't simply be joined. `out`: the card's lines."""
    starts = [i for i, l in enumerate(out) if l.startswith('  (spell')]
    if len(starts) < 2:
        return out
    parts, texts, rest, i = [], [], [], 0
    while i < len(out):
        j = i
        while j < len(out) and out[j].startswith('  ; '):
            j += 1
        k = j
        while k < len(out) and not out[k].startswith('  ; '):
            k += 1
        body = '\n'.join(out[j:k])
        if body.startswith('  (spell'):
            # One form only.
            depth, end = 0, None
            for p, ch in enumerate(body):
                depth += (ch == '(') - (ch == ')')
                if depth == 0 and ch == ')':
                    end = p
                    break
            if end is None or body[end + 1:].strip():
                return None
            inner = body[len('  (spell'):end].strip('\n')
            names = set(re.findall(r'\((?:target|choose|as|let|search|for-each|may)\s+([a-z][\w-]*)', inner))
            if parts and ('(target' in inner or 'choose-one' in inner or '(x-color' in inner
                          or any(names & n for _, n in parts) or '(choose-one' in parts[0][0]):
                return None
            parts.append((inner, names))
            texts += out[i:j]
        else:
            rest.append((len(parts), out[i:k]))
        i = k
    before = [l for n, ls in rest if n == 0 for l in ls]
    after = [l for n, ls in rest if n > 0 for l in ls]
    joined = '  (spell\n' + '\n'.join('    ' + p.strip() for p, _ in parts) + ')'
    return before + texts + joined.split('\n') + after


def code(text, name='', learned=None, own=None, shapes=None):
    """The card's abilities as lines of code under their text, or (None, what refused it)."""
    out = []
    for g in groups(text):
        bare = re.sub(r'\s*\([^()]*\)', '', g[0]).strip()
        if not bare:
            continue
        out += [f'  ; {line}' for line in g]
        ks = [keyword(k) for k in split(bare)] if len(g) == 1 else [None]
        key = normal(g, name)
        mine = (own or {}).get(key)
        # (The self-test: a template this card's own line helped to make is made again without it.)
        use = shapes
        if shapes and mine and (learned or {}).get(key, {}).get(mine):
            sh = shape(key)[0]
            near = {k: v for k, v in learned.items() if k in LEARNED_BY_SHAPE.get(sh, ())}
            use = templates(near, (key, mine))
        known = pick(learned, key, mine, use)
        if all(ks):
            out += ['  ' + x for c in ks for x in c]
        elif known:
            out += known.split('\n')
        else:
            return None, next((k for k, c in zip(split(bare), ks) if c is None), bare)
    out = one_spell(out)
    return out, None if out is not None else 'several spell abilities.'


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
    if 'loyalty' in c:
        if not c['loyalty'].isdigit():
            return None
        out.append(f'  (loyalty {c["loyalty"]})')
    return out


def draft_selftest():
    """Each converted card drafted from the other cards' lines (its own left out): of the drafts with no
    TODO, how many compile to the card's own IR. The line self-test judges one line at a time and can't
    see what the card around it changes (a linked line, a P/T field, two lines of one spell): this does."""
    learned = learn()
    shapes = templates(learned)
    ours = {os.path.basename(p).rsplit('--', 1)[1][:-5]: p for p in glob.glob(os.path.join(ROOT, 'cards/oracle/*.card'))}
    tmp = os.path.join(ROOT, 'target/draft-selftest')
    os.makedirs(tmp, exist_ok=True)

    def ir(path):
        r = subprocess.run(['./target/release/tcg', 'ir', path], cwd=ROOT, capture_output=True, text=True, timeout=60)
        return r.stdout if r.returncode == 0 else 'error: ' + r.stderr.strip()[:160]
    drafted = complete = 0
    differ = []
    for c in scryfall_bulk.records('oracle_cards'):
        path = ours.get(c.get('oracle_id'))
        if not path or c['layout'] != 'normal':
            continue
        bs = blocks(path)
        own = {}
        for i, (text, body) in enumerate(bs):
            b = '\n'.join(body).rstrip()
            own[normal(text, c['name'])] = b[:-1].rstrip() if i == len(bs) - 1 and b.endswith(')') else b
        lines, known, total = draft(c, learned, shapes, own, hints=False)
        drafted += 1
        if known < total or any('TODO' in l for l in lines):
            continue
        complete += 1
        again = os.path.join(tmp, os.path.basename(path))
        with open(again, 'w') as f:
            f.write('\n'.join(lines) + ')\n')
        if ir(again) == ir(path):
            os.remove(again)
        else:
            differ.append(os.path.basename(path))
    print(f'{drafted} converted cards drafted, {complete} with no TODO: {complete - len(differ)} the card\'s own IR, '
          f'{len(differ)} not (target/draft-selftest/):')
    print('\n'.join(sorted(differ)))


def selftest():
    """Each converted card written from the other cards' lines: is it the same card?"""
    learned = learn()
    shapes = templates(learned)
    ours = {os.path.basename(p).rsplit('--', 1)[1][:-5]: p for p in glob.glob(os.path.join(ROOT, 'cards/oracle/*.card'))}
    tmp = os.path.join(ROOT, 'target/template-selftest')
    os.makedirs(tmp, exist_ok=True)

    def ir(path):
        r = subprocess.run(['./target/release/tcg', 'ir', path], cwd=ROOT, capture_output=True, text=True, timeout=60)
        return r.stdout if r.returncode == 0 else 'error: ' + r.stderr.strip()[:160]
    same, differ = 0, []
    for c in scryfall_bulk.records('oracle_cards'):
        path = ours.get(c.get('oracle_id'))
        if not path or c['layout'] != 'normal' or 'loyalty' in c:
            continue
        bs = blocks(path)
        own = {}
        for i, (text, body) in enumerate(bs):
            b = '\n'.join(body).rstrip()
            own[normal(text, c['name'])] = b[:-1].rstrip() if i == len(bs) - 1 and b.endswith(')') else b
        body, _ = code(c.get('oracle_text', ''), c['name'], learned, own, shapes)
        head = fields(c)
        if not body or not head:
            continue
        again = os.path.join(tmp, os.path.basename(path))
        with open(again, 'w') as f:
            f.write('\n'.join(head + body) + ')\n')
        if ir(again) == ir(path):
            same += 1
            os.remove(again)
        else:
            differ.append(os.path.basename(path))
    print(f'{same} converted cards came out the same; {len(differ)} differ (target/template-selftest/):')
    print('\n'.join(sorted(differ)))


def main():
    if '--selftest' in sys.argv:
        return selftest()
    if '--line-selftest' in sys.argv:
        return line_selftest()
    if '--draft-selftest' in sys.argv:
        return draft_selftest()
    if '--two-ways' in sys.argv:
        return two_ways()
    if '--draft' in sys.argv:
        # Drafts for an agent: target/drafts/<stem>.card, never cards/oracle (a card with a TODO line would
        # compile as a smaller card).
        names = sys.argv[sys.argv.index('--draft') + 1:]
        if names[:1] == ['--file']:
            names = [l.strip() for l in open(names[1]) if l.strip() and not l.startswith('#')]
        want = set(names)
        learned = learn()
        shapes = templates(learned)
        out_dir = os.path.join(ROOT, 'target/drafts')
        os.makedirs(out_dir, exist_ok=True)
        known = total = 0
        found = set()
        for c in scryfall_bulk.records('oracle_cards'):
            if c.get('name') not in want or c['layout'] != 'normal':
                continue
            found.add(c['name'])
            lines, k, t = draft(c, learned, shapes)
            known += k
            total += t
            path = os.path.join(out_dir, f'{imp.slug(c["name"])}--{c["oracle_id"]}.card')
            # (A last line that is a comment would swallow the card's closing parenthesis.)
            close = '\n)\n' if lines[-1].lstrip().startswith(';') else ')\n'
            with open(path, 'w') as f:
                f.write('\n'.join(lines) + close)
            print(f'{k}/{t} abilities filled in: target/drafts/{os.path.basename(path)}')
        for n in sorted(want - found):
            print(f'not drafted (unknown name, or not the normal layout): {n}')
        print(f'{known} of {total} abilities filled in')
        return
    blocked = set()
    for l in open(os.path.join(ROOT, 'cards/gaps.tsv')):
        f = l.rstrip('\n').split('\t')
        if len(f) > 6 and f[1] != 'built':
            blocked |= set(f[6].split(','))
    have = {os.path.basename(p).rsplit('--', 1)[1][:-5] for p in glob.glob(os.path.join(ROOT, 'cards/oracle/*.card'))}
    want = {c['id'] for c in corpus.load() if not c['ours'] and c['id'] not in have and c['id'] not in blocked
            and c['layout'] == 'normal' and len(c['faces']) == 1}
    if '--top' in sys.argv:
        top = int(sys.argv[sys.argv.index('--top') + 1])
        want &= {c['id'] for c in corpus.load() if (c.get('edhrec_rank') or top + 1) <= top}
    learned = learn() if '--reuse' in sys.argv else None
    shapes = templates(learned) if learned else None
    picked, refused, other = [], collections.Counter(), 0
    for c in scryfall_bulk.records('oracle_cards'):
        if c.get('oracle_id') not in want or c['layout'] != 'normal':
            continue
        body, why = code(c.get('oracle_text', ''), c['name'], learned, None, shapes)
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


# (Imported by scripts/batch-packets.py for its drafts.)
if __name__ == '__main__':
    main()
