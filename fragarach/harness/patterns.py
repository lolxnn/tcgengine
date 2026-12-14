"""Clause patterns: a tokenized clause with its open-class items replaced by slots."""
import re


class Slots:
    def __init__(self, words, lex):
        colors = ['white', 'blue', 'black', 'red', 'green', 'colorless', 'multicolored', 'monocolored']
        types = [t.lower() for t in lex['types']]
        forms = [f for t in types for f in (t, t + 's', t[:-1] + 'ies' if t.endswith('y') else t)]
        kw = sorted(words.keywords - {'double', 'station', 'echo', 'champion', 'escape', 'craft', 'gift', 'crew', 'training', 'exploit', 'recover', 'storm'}, key=len, reverse=True)
        alt = lambda xs: '|'.join(map(re.escape, sorted(set(xs), key=len, reverse=True)))
        self.rx = re.compile(
            r'(?P<name>"[^"]+")'
            r'|(?P<pt>(?:[+-] )?(?:\d+|x|\*) / (?:[+-] )?(?:\d+|x|\*))'
            r'|(?P<mana>(?:(?:\{ \d+ \}|\{(?:[WUBRGCXS]|[0-9WUBRGC]/[WUBRGP])\}) ?)+)'
            r'|(?P<num>(?:# )?\b\d+\b|(?<![\w{])x(?![\w}]))'
            r'|(?P<counter>(?<![\w\'])(?:' + alt(lex['counters']) + r')(?= counters?\b))'
            r'|(?P<color>(?<![\w\'])(?:' + alt(colors) + r")(?![\w']))"
            r'|(?P<nocolor>(?<![\w\'])non(?:' + alt(colors) + r")(?![\w']))"
            r'|(?P<subtype>(?<![\w\'])(?:' + alt(words.subtypes) + r")(?![\w']))"
            r'|(?P<nosub>(?<![\w\'])non-(?:' + alt(words.subtypes) + r")(?![\w']))"
            r'|(?P<type>(?<![\w\'])(?:' + alt(forms) + r")(?![\w']))"
            r'|(?P<notype>(?<![\w\'])non(?:' + alt(forms) + r")(?![\w']))"
            r'|(?P<kw>(?<![\w\'])(?:' + '|'.join(map(re.escape, kw)) + r")(?![\w']))")

    def pattern(self, t):
        p = self.rx.sub(lambda m: f'<{m.lastgroup}> ' if m.lastgroup == 'mana' else f'<{m.lastgroup}>', t)
        p = re.sub(r'\ban? (?=<)', 'a ', p)
        return re.sub(r'\s+', ' ', p).strip()
