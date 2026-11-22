#!/usr/bin/env python3
"""The card language's reference, generated from the compiler (standard library only).

    scripts/lang-ref.py                write docs/language-reference.md
    scripts/lang-ref.py --check        fail if that file is out of date, or if a form of an
                                       enforced family has no doc line (the commit gate runs this)
    scripts/lang-ref.py NAME           one form: its shape, meaning, rules, how many cards use it,
                                       and a real card that does
    scripts/lang-ref.py --family verbs every form of a family, one line each
    scripts/lang-ref.py --missing      forms without a doc line, by family

A form is documented where it is compiled: `//:` comment lines directly above its arm in
crates/tcg-lang/src/compile/*.rs. The first lines are the form's shape, a parenthesized
template with its options; the rest is what it means, with its rules in parentheses:

        //: (destroy OBJECTS [:no-regenerate])
        //: Destroy them (701.8a); `:no-regenerate` is "can't be regenerated" (701.19c).
        "destroy" => …

An arm naming several forms (`"a" | "b" =>`) has one doc block per form, each starting with that
form's shape. The checked-in reference holds only what comes from the compiler, so it changes
only when the language does; card counts and examples are read from cards/oracle when a form is
looked up.
"""
import glob
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
COMPILE = os.path.join(ROOT, 'crates/tcg-lang/src/compile')
OUT = os.path.join(ROOT, 'docs/language-reference.md')
CARDS = os.path.join(ROOT, 'cards/oracle')

# family name, file, what its forms are. A family is enforced once every form has a doc line:
# then a new form without one fails the gate.
FAMILIES = [
    ('verbs', 'verbs.rs', 'Verbs: statements that change the game', True),
    ('statements', 'programs.rs', 'Statements: targets, choices, control flow', False),
    ('expressions', 'exprs.rs', 'Expressions and predicates', False),
    ('modifications', 'mods.rs', 'Modifications: what an `affect` or an effect changes', False),
    ('patterns', 'patterns.rs', 'Event patterns: what triggers and replacements match', False),
    ('abilities', 'abilities.rs', 'Abilities', False),
    ('card', 'mod.rs', 'Card fields', False),
]
ARM = re.compile(r'^(\s*)((?:"[a-z][a-z0-9/+-]*"\s*\|\s*)*"[a-z][a-z0-9/+-]*")\s*(?:if\b.*)?=>')
RULE = re.compile(r'\b(\d{3}(?:\.\d+[a-z]?)?)\b')


def shape_and_text(lines):
    """Split a doc block into its shape (the first balanced parenthesized group) and its text."""
    s = ' '.join(l.strip() for l in lines)
    if not s.startswith('('):
        return None, s
    depth = 0
    for i, c in enumerate(s):
        depth += c == '('
        depth -= c == ')'
        if depth == 0:
            return re.sub(r'\s+', ' ', s[:i + 1]), s[i + 1:].strip()
    return None, s


def parse(path):
    """The arms of a compiler file: (heads, doc entries keyed by head, line number)."""
    lines = open(path, encoding='utf-8').read().split('\n')
    arms = []
    for i, line in enumerate(lines):
        m = ARM.match(line)
        if not m:
            continue
        heads = re.findall(r'"([^"]+)"', m.group(2))
        doc = []
        j = i - 1
        while j >= 0 and lines[j].strip().startswith('//:'):
            doc.append(lines[j].strip()[3:].strip())
            j -= 1
        doc.reverse()
        # One block per form: a new block starts at a line opening that form's shape.
        blocks, cur = {}, None
        for d in doc:
            m2 = re.match(r'\(([a-z][a-z0-9/+-]*)[ )]', d)
            if m2 and m2.group(1) in heads and m2.group(1) not in blocks:
                cur = m2.group(1)
                blocks[cur] = []
            if cur:
                blocks[cur].append(d)
        arms.append((len(m.group(1)), heads, blocks, i + 1))
    return arms


def inventory():
    """family -> [(head, shape, text, file, line)], and family -> [undocumented heads]."""
    forms, missing = {}, {}
    for fam, fname, _, _ in FAMILIES:
        arms = parse(os.path.join(COMPILE, fname))
        # The forms of a family are the arms of its main `match`: the shallowest documented
        # indentation, or the commonest indentation when nothing is documented yet.
        documented = [a for a in arms if a[2]]
        if documented:
            depth = min(a[0] for a in documented)
        elif arms:
            depths = [a[0] for a in arms]
            depth = max(set(depths), key=depths.count)
        else:
            depth = 0
        forms[fam], missing[fam] = [], []
        for ind, heads, blocks, line in arms:
            if ind != depth:
                continue
            for h in heads:
                if h in blocks:
                    shape, text = shape_and_text(blocks[h])
                    forms[fam].append((h, shape or f'({h} …)', text, fname, line))
                else:
                    missing[fam].append(h)
    return forms, missing


def render(forms, missing):
    out = ['# Card language reference', '',
           '<!-- Generated by scripts/lang-ref.py from the `//:` doc lines in',
           '     crates/tcg-lang/src/compile/. Do not edit: change the doc line and regenerate. -->',
           '',
           'Every form of the card language that has a doc line where it is compiled: its shape,',
           'what it means, and the rules it implements. For one form with a real card that uses it,',
           'run `python3 -I scripts/lang-ref.py NAME`. How to choose between forms, and the',
           'workflow of converting a card, are in the card-conversion skill.', '',
           '| Family | Documented | Without a doc line |', '|---|---|---|']
    for fam, _, title, enforced in FAMILIES:
        note = '' if missing[fam] == [] else (' (enforced)' if enforced else '')
        out.append(f'| {title} | {len(forms[fam])} | {len(missing[fam])}{note} |')
    out.append('')
    for fam, fname, title, _ in FAMILIES:
        if not forms[fam]:
            continue
        out += [f'## {title}', '', f'Compiled in `crates/tcg-lang/src/compile/{fname}`.', '']
        for h, shape, text, _, _ in sorted(forms[fam]):
            out += [f'### `{h}`', '', f'`{shape}`', '', text, '']
    return '\n'.join(out).rstrip('\n') + '\n'


def usage(head):
    """How many cards use a form, and one real use: the Oracle line and the code under it."""
    pat = r'\(' + re.escape(head) + r'[ )]'
    try:
        files = subprocess.run(['rg', '-l', pat, CARDS], capture_output=True, text=True).stdout.split()
    except FileNotFoundError:
        files = [f for f in glob.glob(os.path.join(CARDS, '*.card')) if re.search(pat, open(f).read())]
    best = None
    for f in sorted(files)[:300]:
        lines = open(f, encoding='utf-8').read().split('\n')
        name = re.search(r'\(card "([^"]+)"', lines[0] if lines else '')
        for i, l in enumerate(lines):
            if not re.search(pat, l) or l.strip().startswith(';'):
                continue
            j = i
            while j > 0 and not lines[j].strip().startswith(';'):
                j -= 1
            comment = lines[j].strip()
            if not comment.startswith(';') or i - j > 4:
                continue
            # An Oracle sentence, not a note: notes are parenthesized or end one.
            if comment.startswith('; (') or comment.endswith(')') or (j > 0 and lines[j - 1].strip().startswith('; (')):
                continue
            block = lines[j:i + 1]
            # Prefer the use right under its Oracle line, then the shortest.
            size = (i - j, sum(len(x) for x in block))
            if best is None or size < best[0]:
                best = (size, name.group(1) if name else os.path.basename(f), block)
            break
    return len(files), best


def show(name, forms):
    hits = [(fam, e) for fam in forms for e in forms[fam] if e[0] == name]
    if not hits:
        near = sorted({e[0] for fam in forms for e in forms[fam] if name in e[0]})
        print(f'no doc line for `{name}`.' + (f' Similar: {", ".join(near)}' if near else ''))
        print(f'Search the compiler: rg -n \'"{name}"\' crates/tcg-lang/src/compile/ cards/prelude.card')
        return 1
    for fam, (h, shape, text, fname, line) in hits:
        print(f'{shape}\n  {fam}; crates/tcg-lang/src/compile/{fname}:{line}')
        print('  ' + text)
        rules = sorted(set(RULE.findall(text)))
        if rules:
            print('  rules: ' + ', '.join(rules) + '   (cargo cr show RULE)')
        n, best = usage(h)
        print(f'  used by {n} cards')
        if best:
            print(f'  example ({best[1]}):')
            for l in best[2]:
                print('    ' + l.strip())
    return 0


def main():
    args = sys.argv[1:]
    forms, missing = inventory()
    if args[:1] == ['--check']:
        bad = False
        for fam, _, _, enforced in FAMILIES:
            if enforced and missing[fam]:
                bad = True
                print(f'  no doc line (`//:` above the arm) for {fam}: {", ".join(missing[fam])}')
        current = open(OUT, encoding='utf-8').read() if os.path.exists(OUT) else ''
        if current != render(forms, missing):
            bad = True
            print('  docs/language-reference.md is out of date: run scripts/lang-ref.py')
        sys.exit(1 if bad else 0)
    if args[:1] == ['--missing']:
        for fam, _, title, _ in FAMILIES:
            print(f'{fam}: {len(forms[fam])} documented, {len(missing[fam])} without')
            if missing[fam]:
                print('  ' + ' '.join(missing[fam]))
        return
    if args[:1] == ['--family']:
        fam = args[1] if len(args) > 1 else ''
        if fam not in forms:
            sys.exit('families: ' + ', '.join(f[0] for f in FAMILIES))
        for h, shape, text, _, _ in sorted(forms[fam]):
            print(f'{shape}\n    {text}')
        return
    if args:
        sys.exit(show(args[0], forms))
    open(OUT, 'w', encoding='utf-8').write(render(forms, missing))
    total = sum(len(v) for v in forms.values())
    print(f'-> docs/language-reference.md ({total} forms documented, '
          f'{sum(len(v) for v in missing.values())} without a doc line)')


if __name__ == '__main__':
    main()
