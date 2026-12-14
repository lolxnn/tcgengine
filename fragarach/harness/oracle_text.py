"""Oracle text -> normalized units.

Adapted from the copied scripts (see vendor/tcgengine): reminder-text removal, self-reference,
grouping of modal bullets, the sentence splitter and the rough clause splitter come from there.
New here: the reversible token format.

Token format (every token is separated by one space):
  ~             the card itself: its own name, or "this creature", "this spell", ...
  3  /  # 3     a number written as a digit / as a word ("three"); x is a variable
  + 1 / + 1     power and toughness, and counters of that kind
  { 2 } {W}     mana and other symbols; generic mana is a number in braces
  named "A_B"   a card name (open class)
  “ ... ”       a granted ability in quotation marks
  's            split from its noun
Words are lower-cased except subtypes, which Oracle text always capitalizes.
"""
import re

NUMBERS = {w: i for i, w in enumerate(
    'one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen '
    'seventeen eighteen nineteen twenty'.split(), 1)}
SELF_NOUNS = ('creature|artifact|enchantment|land|permanent|spell|card|planeswalker|token|battle|'
              'Aura|Equipment|Vehicle|Siege|Saga|Class|Case|Room|Spacecraft|Mount|Fortification')
NAME_STOP = {'The', 'A', 'An', 'Of', 'And', 'In', 'To', 'On', 'At', 'For', 'From', 'With'}


class Words:
    """Word lists the normalizer needs, generated from the bulk data (harness/lexicon.py)."""

    def __init__(self, lex):
        self.subtypes = {}                      # surface form -> (subtype, 'sg' | 'pl')
        for s, pl in lex['subtypes'].items():
            self.subtypes.setdefault(pl, (s, 'pl'))
        for s in lex['subtypes']:
            self.subtypes[s] = (s, 'sg')
        self.subtype_words = {w for s in self.subtypes for w in s.split()}
        self.keywords = {k.lower() for k in lex['keyword_abilities']}
        self.ability_words = {k.lower() for k in lex['ability_words']}
        ks = sorted(self.keywords, key=len, reverse=True)
        self.kw_rx = re.compile(r'(?i)(?:' + '|'.join(map(re.escape, ks)) + r')(?=$|[ —{])') if ks else None


def strip_reminder(s):
    out, depth = [], 0
    for c in s:
        if c == '(':
            depth += 1
        elif c == ')':
            depth = max(0, depth - 1)
        elif depth == 0:
            out.append(c)
    return '\n'.join(re.sub(r' +([.,])', r'\1', re.sub(r'[ \t]+', ' ', l)).strip()
                     for l in ''.join(out).split('\n') if l.strip())


def self_names(name, type_line, words):
    """The ways a card names itself: the full name; for a legend also its short name."""
    out = {name}
    if 'Legendary' in type_line or 'Planeswalker' in type_line:
        short = re.split(r', | of | the |, the ', name)[0]
        for n in (short, name.split(' ')[0].rstrip(',')):
            if n not in NAME_STOP and n not in words.subtype_words and len(n) > 2:
                out.add(n)
    return sorted(out, key=len, reverse=True)


def self_refs(s, name, type_line, words):
    for n in self_names(name, type_line, words):
        s = re.sub(r'(?<![\w~])' + re.escape(n) + r"(?![\w])", '~', s)
    return re.sub(rf'\b[Tt]his (?:{SELF_NOUNS})\b', '~', s)


def groups(text):
    """Abilities: the lines of the text; the bullets of a modal ability are kept apart by the caller."""
    return [l for l in text.split('\n') if l.strip()]


def keyword_parts(line, words):
    """The keywords of a keyword line, or None."""
    if words.kw_rx is None or line.endswith('."'):
        return None
    if re.match(rf'(?:{words.kw_rx.pattern[4:]})—', line, re.I):   # "Ward—Pay 2 life."
        return [line]
    if line.endswith('.') or ': ' in line or '"' in line:
        return None
    parts = []
    for p in re.split(r'[,;] ', line):
        if parts and re.match(r'(and )?from ', p):
            parts[-1] += ', ' + p
        else:
            parts.append(p)
    return parts if all(words.kw_rx.match(p) for p in parts) else None


def sentences(line):
    """Sentences of a line; a quoted ability stays inside the sentence that grants it."""
    quoted = []

    def keep(m):
        quoted.append(m[0])
        return f'\x00{len(quoted) - 1}\x00' + ('.' if m[0].endswith('."') else '')
    t = re.sub(r'"[^"]*"', keep, line)
    out = []
    for p in re.split(r'(?<=[.!])\s+(?=[A-Z~•{\x00])', t):
        p = re.sub('\x00(\\d+)\x00\\.?', lambda m: quoted[int(m[1])], p).strip()
        if p.strip('" .'):
            out.append(p)
    return out


def tokens(s, words):
    """The token format above, as one string."""
    s = s.replace('’', "'").replace('−', '-')
    names = []

    def name(m):
        names.append('"' + m[1].replace(' ', '_') + '"')
        return f'named \x01{chr(0xE000 + len(names) - 1)}\x01'
    s = re.sub(r"\bnamed ((?:[A-Z][\w'’-]*)(?:,? (?:of|the|and|to|in|for|from|a|[A-Z][\w'’-]*))*(?<! and)(?<! in))", name, s)
    s = re.sub(r'"([^"]*)"', r' “ \1 ” ', s)
    s = re.sub(r'\{(\d+)\}', r' { \1 } ', s)
    s = re.sub(r'(\{[^ }]+\})', r' \1 ', s)
    s = re.sub(r'(?<![\w/])([+-]?)(\d+|X|\*)/([+-]?)(\d+|X|\*)(?![\w/])', r' \1 \2 / \3 \4 ', s)
    s = re.sub(r'(?<!\w)([+-])(\d+|X)\b', r' \1 \2 ', s)
    s = re.sub(r"([,.:;•—?!])", r' \1 ', s)
    s = re.sub(r"(?<=[\w~])('s)\b", r' \1', s)
    out = []
    for t in s.split():
        if t.startswith('\x01'):
            out.append(names[ord(t[1]) - 0xE000])
        elif t[0] == '{':
            out.append(t)
        elif t.lower() in NUMBERS:
            out += ['#', str(NUMBERS[t.lower()])]
        elif t in words.subtype_words:
            out.append(t)
        else:
            out.append(t.lower())
    return ' '.join(out)


BACKREF = re.compile(
    r"(?<![\w'])(?:it|its|itself|they|them|their|themselves|he|him|his|she|her|"
    r"those|this way|instead|do so|does so|did so|do|does|didn't|the same|"
    # "that" + noun refers back; "that" + verb opens a relative clause ("creatures that attacked").
    r"that (?:player|creature|card|many|spell|much|damage|permanent|land|token|ability|opponent|color|artifact|"
    r"type|name|mana|planeswalker|pile|number|source|turn|kind|library|copy|combat|result|graveyard|excess|amount|"
    r"step|enchantment|counter|hand|quality|power|time|choice|nonland|black|(?-i:[A-Z])[\w-]*)s?|"
    r"if you don't|"
    r"the (?:chosen|exiled|sacrificed|revealed|discarded|returned|destroyed|copy|copies|token|tokens|rest|"
    r"other|others|creature|player|card|cards|spell|first|second|last|noted|named|milled|damage)|"
    r"otherwise|such|each of them|one of them|this turn's)(?![\w'])")


def back_reference(t):
    """Does a tokenized sentence refer back to something? Pronouns and demonstratives count, also when
    the antecedent is in the same sentence. Exempt: "its owner's hand" and the like, a relation whose
    antecedent is fixed by the verb, and expletive "it's your turn"."""
    t = re.sub(r"\b(?:its|their) owners?(?: 's|')? (?:hand|hands|library|libraries|graveyard|graveyards|control)\b", 'OWNER', t)
    t = re.sub(r"\bif it 's (?:not )?your turn\b", 'TURN', t)
    t = re.sub(r"\b(?:doesn't|don't) untap\b", 'UNTAP', t)
    t = re.sub(r"\bonly during (?:your|combat)[^.]*", '', t)
    return t.startswith('then ') or bool(BACKREF.search(t))


def clauses(t):
    """Outer pieces of a tokenized sentence: [(class, text)]. A rough splitter, for counting only."""
    out = []
    t = t.strip()
    t = re.sub(r' \.$', '', t)
    quoted = []

    def keep(m):
        quoted.append(m[0])
        return f'“{len(quoted) - 1}”'
    t = re.sub(r'“[^”]*”', keep, t)
    if m := re.match(r'^((?:when|whenever|at the beginning)\b.*?) , (.*)$', t):
        out.append(('trigger', m[1]))
        t = m[2]
    elif (m := re.match(r'^([^“]*?) : (.*)$', t)):
        out += [('cost', c) for c in m[1].split(' , ')]
        t = m[2]
    if m := re.match(r'^((?:if|as long as|until|during)\b.*?) , (.*)$', t):
        out.append(('condition', m[1]))
        t = m[2]
    if t.startswith('you may '):
        out.append(('may', 'you may'))
        t = t[8:]
    for p in re.split(r'(?: ,)? then | , and (?=(?:you|each|put|draw|create|target|~|gain|lose)\b)', t):
        if m := re.match(r"^(.*?) ((?:if|unless|as long as|only if) .*)$", p):
            out.append(('condition', m[2]))
            p = m[1]
        if m := re.match(r'^(.*?) (until end of turn|this turn|until your next turn|until end of combat)$', p):
            out.append(('duration', m[2]))
            p = m[1]
        if p.strip(' ,.'):
            out.append(('body', p.strip(' ,')))
    return [(k, re.sub(r'“(\d+)”', '“ <ability> ”', p)) for k, p in out]


def units(text, name, type_line, words):
    """The units of one face: dicts with ability index, kind, label and tokenized text. A unit is a
    sentence, or one keyword of a keyword line."""
    out = []
    text = strip_reminder(text)
    for i, line in enumerate(groups(text)):
        line = self_refs(line, name, type_line, words)
        kind, label = 'sentence', None
        if re.match(r'^(LEVEL \d|[\d*]+/[\d*]+$|\d+[—-]\d+ \||\d+ \||\d+\+ \|)', line):
            out.append(dict(ability=i, kind='frame', label=None, text=tokens(line, words)))
            continue
        if line.startswith('•'):
            kind, line = 'mode', line[1:].strip()
        ks = keyword_parts(line, words)
        if ks:
            out += [dict(ability=i, kind='keyword', label=None, text=tokens(k, words)) for k in ks]
            continue
        if m := re.match(r'^((?:[IVX]+)(?:, [IVX]+)*) — ', line):
            kind, label, line = 'chapter', m[1], line[m.end():]
        elif (m := re.match(r"^([^.:\"{]+?) — ", line)) and m[1].lower() in words.ability_words:
            label, line = m[1].lower(), line[m.end():]
        for s in sentences(line):
            out.append(dict(ability=i, kind=kind, label=label, text=tokens(s, words)))
    return out
