"""Text side of the assessment: Oracle units, skeletons and their slots.

Reuses the project's scripts: `~` is `template-cards.py`'s own-name substitution (`normal`, `groups`,
`split`), the sentence splitter and self references are `oracle-analysis.py`'s, the CR word lists
`corpus.py`'s. Added here: slots that keep their values (both scripts drop or restrict them).
"""
import importlib.util, os, re, sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
sys.path.insert(0, os.path.join(ROOT, 'scripts'))
sys.dont_write_bytecode = True
import corpus  # noqa: E402


def load(name):
    spec = importlib.util.spec_from_file_location(name.replace('-', '_'), os.path.join(ROOT, f'scripts/{name}.py'))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


tc = load('template-cards')
oa = load('oracle-analysis')
CLASSES = corpus.keyword_classes()
ABILITY_WORDS = {k for k, v in CLASSES.items() if v == 'word'}
KEYWORDS = {k for k, v in CLASSES.items() if v == '702'}

NUMS = dict(tc.WORDS, one=1, eleven=11, twelve=12, thirteen=13, fifteen=15, twenty=20)
PLURAL = {'elves': 'elf', 'wolves': 'wolf', 'dwarves': 'dwarf', 'werewolves': 'werewolf', 'allies': 'ally',
          'mercenaries': 'mercenary', 'faeries': 'faerie', 'zombies': 'zombie', 'sorceries': 'sorcery',
          'pegasi': 'pegasus', 'fungi': 'fungus', 'thopters': 'thopter', 'harpies': 'harpy', 'mice': 'mouse',
          'plains': 'plains', 'phyrexians': 'phyrexian', 'foxes': 'fox', 'boxes': 'box'}
TYPES = ['artifact', 'battle', 'creature', 'enchantment', 'instant', 'land', 'planeswalker', 'sorcery', 'kindred']
COLORS = ['white', 'blue', 'black', 'red', 'green', 'colorless', 'multicolored', 'monocolored']
GRANTED = sorted({k for k in tc.PLAIN if k not in ('storm',)}, key=len, reverse=True)
NOT_KIND = set('a an the that those more of each another kind any no all its these one two three four five additional first '
               'many other or with may to then would can\'t get remove put and had has have enough this x such your is '
               'fewer those kinds by were was rather than'.split())

SUBTYPES = set()


def set_subtypes(type_lines):
    for t in type_lines:
        for part in t.split(' // '):
            if '—' in part:
                SUBTYPES.update(w for w in part.split('—', 1)[1].split() if w[:1].isupper())
    SUBTYPES.difference_update({'Time', 'Lord'})
    SUBTYPES.add('Time Lord')


def strip_reminder(s):
    """`tcg-lsp`'s `without_reminder`, spaces tidied."""
    out, depth = [], 0
    for c in s:
        if c == '(':
            depth += 1
        elif c == ')':
            depth = max(0, depth - 1)
        elif depth == 0:
            out.append(c)
    return re.sub(r' +([.,])', r'\1', re.sub(r'[ \t]+', ' ', ''.join(out))).strip()


def tilde(s, name):
    """The card's own name and "this creature" as ~ (template-cards `normal`, with oracle-analysis' wider list)."""
    s = tc.normal([s], name)
    return re.sub(r'\b[Tt]his (?:spell|card|planeswalker|Siege|battle|Saga|Class|Case|Room|token|Spacecraft|Mount|Siege)\b', '~', s)


def keyword_parts(line):
    """The keywords of a keyword line, or None: every part begins with a 702 keyword and none is a sentence."""
    if line.endswith('.') or '"' in line or ':' in line and not re.match(r'(?i)(equip|cumulative|ward|echo)', line):
        return None
    parts = [p for p in tc.split(line) if p]
    ok = all(any(re.match(rf'(?i)(?:basic |[a-z]+)?{re.escape(k)}(?:$|[ —{{])', p) for k in KEYWORDS_RX) for p in parts)
    return parts if parts and ok else None


KEYWORDS_RX = sorted(KEYWORDS | {'landcycling', 'walk', 'megamorph', 'multikicker', 'hexproof from', 'partner with', 'choose a background',
                                 'cycling', 'plainswalk', 'islandwalk', 'swampwalk', 'forestwalk', 'mountainwalk'}, key=len, reverse=True)


def abilities(text, name):
    """The abilities of one face: [(kind 'keyword'|'ability', text with ~ and no reminder text)]. A keyword line
    gives one per keyword; a modal ability keeps its bullets, joined by newlines. Ability words go (207.2c)."""
    out = []
    for g in tc.groups(strip_lines(text)):
        s = '\n'.join(tilde(x, name) for x in g)
        ks = keyword_parts(s) if len(g) == 1 else None
        if ks:
            out += [('keyword', k) for k in ks]
            continue
        m = re.match(r"^([A-Z][\w' ]+?) ?— ?", s)
        if m and m[1].lower() in ABILITY_WORDS:
            s = s[m.end():]
        out.append(('ability', s))
    return out


def strip_lines(text):
    """Reminder text gone (it may hold a line break), no empty lines."""
    return '\n'.join(l.strip() for l in strip_reminder(text).split('\n') if l.strip())


def sentences(s):
    """The sentences of an ability; a quoted ability stays inside the sentence that grants it."""
    out = []
    for line in s.split('\n'):
        line = line.removeprefix('•').strip()
        quoted = []

        def keep(m):
            quoted.append(m[0])
            # A quote ending its sentence: the period is inside.
            return f'\x00{len(quoted) - 1}\x00' + ('.' if m[0].endswith('."') else '')
        t = re.sub(r'"[^"]*"', keep, line)
        for p in oa.sentences(t):
            p = re.sub('\x00(\\d+)\x00\\.?', lambda m: quoted[int(m[1])], p)
            if p.strip('" .'):
                out.append(p.strip())
    return out


def clauses(s):
    """A sentence's outer pieces: a trigger and its effect, a cost and its effect, a leading "if/as long as" and
    "until end of turn" apart. A rough stand-in for what a compositional grammar would reuse."""
    out = []
    m = re.match(r'^((?:When|Whenever|At the beginning)\b[^,"]*),\s*(.*)$', s)
    if m:
        out.append('<trigger> ' + m[1])
        s = m[2]
    elif (m := re.match(r'^([^"]*?(?:\{[^}]+\}|[Ss]acrifice|[Dd]iscard|[Pp]ay|[Rr]emove|[+−-]?(?:\d+|X|0))[^":]*): (.*)$', s)):
        out += ['<cost> ' + c for c in re.split(r', (?=[A-Z{])', m[1])]
        s = m[2]
    m = re.match(r'^((?:[Ii]f|[Aa]s long as|[Uu]ntil)\b[^,"]*),\s*(.*)$', s)
    if m:
        out.append('<cond> ' + m[1])
        s = m[2]
    if s.startswith('you may '):
        out.append('<may>')
        s = s[8:]
    for p in re.split(r',? then |(?<=\w), and (?=(?:you|it|that|each|put|draw|create|target)\b)', s):
        out.append(p.strip())
    return [c for c in out if c.strip(' .')]


# Slots. Level 0: ~ only. 1: numbers, X, mana, power/toughness. 2: colors, subtypes, counter kinds, named cards.
# 3: card types. 4 (beyond the task's list, to see whether it still moves): keywords inside sentences.
def slot_rx():
    st = sorted(SUBTYPES, key=len, reverse=True)
    irregular = [k.capitalize() for k, v in PLURAL.items() if v.capitalize() in SUBTYPES]
    return re.compile(
        r'(?P<name>(?<=named )[A-Z][\w\'’,-]*(?: (?:of|the|and|to|[A-Z][\w\'’-]*))*)'
        r'|(?P<mana>(?:\{(?:\d+|X|[WUBRGCS]|[WUBRG2C]/[WUBRGP](?:/P)?)\})+)'
        r'|(?P<kind>(?:[+-]\d/[+-]\d|\b[a-z]+)(?= counters?\b(?! (?:target|that|it)\b)))'
        r'|(?P<pt>(?<![\w/])[+−-]?(?:\d+|X)/[+−-]?(?:\d+|X|\*)(?![\w/]))'
        r'|(?P<num>(?<![\w{])[+−-]?\d+\b|\bX\b|\b(?i:' + '|'.join(NUMS) + r')\b)'
        r'|(?P<color>\b(?:non)?(?i:' + '|'.join(COLORS) + r')\b)'
        r'|(?P<sub>\b(?:non-)?(?:' + '|'.join(irregular + [re.escape(s) for s in st]) + r')s?\b)'
        r'|(?P<type>\b(?:non)?(?i:' + '|'.join(TYPES) + r'|sorceries)s?\b)'
        r'|(?P<kw>\b(?i:' + '|'.join(GRANTED) + r')\b)')


LEVEL = {'mana': 1, 'pt': 1, 'num': 1, 'color': 2, 'sub': 2, 'kind': 2, 'name': 2, 'type': 3, 'kw': 4}
_RX = None


def singular(w):
    w = w.lower()
    if w in PLURAL:
        return PLURAL[w]
    if w.endswith('s') and w[:-1].capitalize() in SUBTYPES or w[:-1] in TYPES:
        return w[:-1]
    return w


def skeleton(s, level=3):
    """(the skeleton, [(kind, value as the card language writes it)]). Plural and "non" stay in the skeleton; a
    power/toughness gives two values."""
    global _RX
    _RX = _RX or slot_rx()
    slots = []

    def put(m):
        k, t = m.lastgroup, m[0]
        if LEVEL[k] > level or k == 'kind' and t.lower() in NOT_KIND:
            # (A word before "counter" that is no kind may still be a number.)
            if k == 'kind' and t.lower() in NUMS and level >= 1:
                k = 'num'
            else:
                return t
        if k == 'pt':
            a, b = t.replace('−', '-').split('/')
            sign = '+' if a[0] in '+-' else ''
            slots.extend([('num', num(a)), ('num', num(b))])
            return f'<{sign}pt>'
        if k == 'num':
            slots.append(('num', num(t)))
            return '<n>' if not t[0] in '+−-' else '<±n>'
        if k in ('color', 'type', 'sub'):
            non = re.match(r'non-?', t)
            bare = t[non.end():] if non else t
            one = singular(bare)
            many = 's' if one != bare.lower() else ''
            slots.append((k, one.replace(' ', '-')))
            return ('non' if non else '') + f'<{k}>' + many
        slots.append((k, {'mana': t, 'kind': t, 'name': f'"{t}"', 'kw': t.lower().replace(' ', '-')}[k]))
        return f'<{k}>'
    sk = _RX.sub(put, s)
    return re.sub(r'\s+', ' ', re.sub(r'\ban? (?=<)', 'a ', sk)).strip(' .').lower(), slots


def num(t):
    t = t.replace('−', '-')
    if t.lower() in NUMS:
        return str(NUMS[t.lower()])
    t = t.removeprefix('+')
    return 'x' if t == 'X' else '-x' if t == '-X' else t.lower()


def form_literal(tok):
    """The slot kind of a card-language token, or None for a word of the language."""
    if tok.startswith('{') and tok not in ('{T}', '{Q}'):
        return 'mana'
    if re.fullmatch(r'-?\d+|x', tok):
        return 'num'
    if re.fullmatch(r'[+-]\d/[+-]\d', tok):
        return 'kind'
    if tok.startswith('"'):
        return 'name'
    if tok in COLORS:
        return 'color'
    if tok in TYPES:
        return 'type'
    if tok in SUB_TOKENS or tok.capitalize() in SUBTYPES:
        return 'sub'
    return None


SUB_TOKENS = {'time-lord'}
