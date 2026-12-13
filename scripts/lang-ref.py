#!/usr/bin/env python3
"""The card language's reference, generated from the compiler (standard library only).

    scripts/lang-ref.py                write docs/language-reference.md
    scripts/lang-ref.py --check        fail if that file is out of date, or if a form of an
                                       enforced family has no doc line (the commit gate runs this)
    scripts/lang-ref.py NAME           one form: its shape, meaning, rules, how many cards use it,
                                       and a real card that does
    scripts/lang-ref.py --cards DIR NAME   the same, counting and quoting the cards of DIR instead of
                                       cards/oracle (a blind conversion: scripts/census-blind.py)
    scripts/lang-ref.py --family verbs every form of a family, one line each
    scripts/lang-ref.py --missing      forms without a doc line, by family

A form is documented where it is compiled: `//:` comment lines directly above its arm in
crates/tcg-lang/src/compile/*.rs. The first lines are the form's shape, a parenthesized
template with its options; the rest is what it means, with its rules in parentheses:

        //: (destroy OBJECTS [:no-regenerate])
        //: Destroy them (701.8a); `:no-regenerate` is "can't be regenerated" (701.19c).
        "destroy" => …

An arm naming several forms (`"a" | "b" =>`) has one doc block per form, each starting with that
form's shape. Options every form of a family takes are documented once, in a `//:` block above
the family's function (before its `///` comment), shaped `(PATTERN … [:when COND])`: what follows
`…` is added to the shape of each form of the family, so every use is checked against it. The checked-in reference holds only what comes from the compiler, so it changes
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
# Each form's shape by family, for the compiler to check every use against (toolchain step 1).
SIGS = os.path.join(COMPILE, 'signatures.rs')
# Every form with its text and where it is defined, for the language server (toolchain step 4).
LSP_FORMS = os.path.join(ROOT, 'crates/tcg-lsp/src/forms.rs')
CARDS = os.path.join(ROOT, 'cards/oracle')

# A family is the string arms of one compiler function, at the depths (indentation) where its
# forms are matched: (name, title, file, function, depths, enforced). Every family is enforced:
# a new form without a doc line fails the gate. A new family starts unenforced until complete.
FAMILIES = [
    ('card', 'Card fields', 'mod.rs', 'compile_card_inner', (12,), True),
    ('abilities', 'Abilities', 'abilities.rs', 'ability_body', (8,), True),
    ('rules', 'Rules of a static ability or an effect', 'rules.rs', 'rule', (8, 16), True),
    ('statements', 'Statements: targets, choices, control flow', 'statements/', 'stmt', (8, 16), True),
    ('verbs', 'Verbs: statements that change the game', 'verbs/', 'verb', (8,), True),
    ('costs', 'Cost parts', 'costs.rs', 'cost', (12, 20), True),
    ('expressions', 'Expressions', 'expressions/', 'expr', (8, 12, 20), True),
    ('predicates', 'Predicates', 'predicates.rs', 'pred', (8, 12, 16), True),
    ('modifications', 'Modifications: what an `affect` or an effect changes', 'modifications/', 'modification', (8,), True),
    ('patterns', 'Event patterns: what triggers and replacements match', 'patterns.rs', 'pattern', (8,), True),
]
# A family whose file is a directory (`verbs/`) is split by subfamily: one file each, its forms in the
# function `FN_SUBFAMILY`, in the order of the dispatcher's `SUBFAMILIES` in its `mod.rs`, under the title
# of the file's `//!` line (after its colon). The reference groups the family's forms under those titles.


def family_files(fname):
    """The files of a family, relative to the compiler's directory (a directory: its subfamilies, in order)."""
    if not fname.endswith('/'):
        return [fname]
    src = open(os.path.join(COMPILE, fname, 'mod.rs'), encoding='utf-8').read()
    m = re.search(r'const SUBFAMILIES[^=]*=\s*\[(.*?)\];', src, re.S)
    if not m:
        sys.exit(f'{fname}mod.rs: no `const SUBFAMILIES` (the subfamilies, in order)')
    order = re.findall(r'(\w+)::\w+', m.group(1))
    # mod.rs first: forms matched by the dispatcher itself (the expressions' atoms), under its own title.
    return [fname + 'mod.rs'] + [fname + s + '.rs' for s in order]


def family_fn(fname, fn, afn):
    """Whether function `afn` holds the family's forms: `fn` itself, or for a directory `fn_SUBFAMILY`."""
    return afn == fn or (fname.endswith('/') and afn.startswith(fn + '_'))


def subfamily_title(rel):
    """A subfamily file's title: its `//!` line after the colon, without the final period."""
    first = open(os.path.join(COMPILE, rel), encoding='utf-8').readline()
    return first.split(': ', 1)[1].strip().rstrip('.')


# Prelude definitions (cards/prelude.card), documented by the comment block of their group (the
# definitions with no blank line between them) and shaped by their parameters: (family, title, kind).
PRELUDE = os.path.join(ROOT, 'cards/prelude.card')
PRELUDE_FAMILIES = [
    ('prelude-verbs', 'Prelude verbs: statements defined in cards/prelude.card', 'defverb'),
    ('prelude-selectors', 'Prelude selectors: expressions defined in cards/prelude.card', 'defselector'),
    ('prelude-keywords', 'Keywords defined in cards/prelude.card: `(keyword NAME ARG…)`', 'defkeyword'),
]
# Value lists: names an option or an argument takes, listed in the reference without doc lines.
VALUES = [
    ('Zone names', 'statements/mod.rs', 'zone'),
    ('Step names', 'expressions/mod.rs', 'step_named'),
    ('Color names', 'modifications/mod.rs', 'colors'),
    ('Counter kinds with rules of their own', 'mod.rs', 'counter_kind_supported'),
]
FN = re.compile(r'^\s*(?:pub(?:\([a-z]+\))? )?fn ([a-z_0-9]+)')
ARM = re.compile(r'^(\s*)((?:"[a-zA-Z][a-zA-Z0-9/+-]*"\s*\|\s*)*"[a-zA-Z][a-zA-Z0-9/+-]*")\s*(?:if\b.*)?=>')
RULE = re.compile(r'\b(\d{3}(?:\.\d+[a-z]?)?)\b')


def shape_and_text(lines):
    """Split a doc block into its shape (the first balanced parenthesized group) and its text."""
    s = ''
    for l in (l.strip() for l in lines):
        # A word hyphenated across two doc lines ("remove-" / "supertypes") joins without a space.
        s += l if not s or re.search(r'[a-z]-$', s) else ' ' + l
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
    """The arms of a compiler file: (function, depth, heads, doc blocks by head, line number)."""
    lines = open(path, encoding='utf-8').read().split('\n')
    arms = []
    fn = None
    for i, line in enumerate(lines):
        f = FN.match(line)
        if f:
            fn = f.group(1)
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
        arms.append((fn, len(m.group(1)), heads, blocks, i + 1))
    return arms


def family_doc(path, fn):
    """The options every form of a family takes: the `//:` block above the family's function (past
    its `///` comment), as (shape, text, options), where options is what the shape adds after `…`
    (`(PATTERN … [:when COND])` gives `[:when COND]`); None when there is no such block."""
    lines = open(path, encoding='utf-8').read().split('\n')
    for i, line in enumerate(lines):
        f = FN.match(line)
        if not f or f.group(1) != fn:
            continue
        j = i - 1
        while j >= 0 and (lines[j].strip().startswith('///') or lines[j].strip().startswith('#[')):
            j -= 1
        doc = []
        while j >= 0 and lines[j].strip().startswith('//:'):
            doc.append(lines[j].strip()[3:].strip())
            j -= 1
        if not doc:
            return None
        shape, text = shape_and_text(list(reversed(doc)))
        m = re.match(r'\([A-Z]+ … (.*)\)$', shape or '')
        return (shape, text, m.group(1)) if m else None
    return None


def family_docs():
    """family -> (shape, text, options) for the families whose function documents common options."""
    out = {}
    for fam, _, fname, fn, _, _ in FAMILIES:
        d = family_doc(os.path.join(COMPILE, fname + ('mod.rs' if fname.endswith('/') else '')), fn)
        if d:
            out[fam] = d
    return out


def inventory():
    """family -> [(head, shape, text, file, line)], and family -> [undocumented heads]."""
    forms, missing = {}, {}
    parsed = {}
    common = family_docs()
    for fam, _, fname, fn, depths, _ in FAMILIES:
        forms[fam], missing[fam] = [], []
        seen = set()
        files = family_files(fname)
        for rel in files:
            if rel not in parsed:
                parsed[rel] = parse(os.path.join(COMPILE, rel))
        for rel in files:
            for afn, depth, heads, blocks, line in parsed[rel]:
                if not family_fn(fname, fn, afn) or depth not in depths:
                    continue
                for h in heads:
                    if h in blocks and h not in seen:
                        seen.add(h)
                        shape, text = shape_and_text(blocks[h])
                        shape = shape or f'({h} …)'
                        # The family's common options close every shape of it (checked like its own).
                        if fam in common and shape.endswith(')') and not shape.endswith('…)'):
                            shape = shape[:-1] + ' ' + common[fam][2] + ')'
                        forms[fam].append((h, shape, text, rel, line))
        # A form matched by several arms of the family needs one doc block.
        for rel in files:
            for afn, depth, heads, blocks, line in parsed[rel]:
                if family_fn(fname, fn, afn) and depth in depths:
                    for h in heads:
                        if h not in seen and h not in missing[fam]:
                            missing[fam].append(h)
    pf, pm = prelude_forms()
    forms.update(pf)
    missing.update(pm)
    return forms, missing


def all_families():
    """(family, title, where) for the compiler's families, then the prelude's."""
    def where(fname, fn):
        if fname.endswith('/'):
            return (f'Compiled in `crates/tcg-lang/src/compile/{fname}`: one file per subfamily below (`fn {fn}_…`), '
                    f'dispatched by `fn {fn}`.')
        return f'Compiled in `crates/tcg-lang/src/compile/{fname}` (`fn {fn}`).'
    return ([(f, t, where(fname, fn)) for f, t, fname, fn, _, _ in FAMILIES]
            + [(f, t, 'Defined in `cards/prelude.card`: the shape is the definition\'s parameters, the text the comment '
                      'block above its group.') for f, t, _ in PRELUDE_FAMILIES])


def prelude_forms():
    """family -> [(name, shape, text, 'prelude.card', line)], and family -> [undocumented names].

    A definition's shape comes from its parameters (a keyword's are typed: `(keyword NAME TYPE…)`);
    its text is the `;` block above its group: the definitions with no blank line between them share
    one (the landwalks, the partner variants)."""
    lines = open(PRELUDE, encoding='utf-8').read().split('\n')
    kinds = {k: fam for fam, _, k in PRELUDE_FAMILIES}
    forms = {fam: [] for fam, _, _ in PRELUDE_FAMILIES}
    missing = {fam: [] for fam, _, _ in PRELUDE_FAMILIES}
    for i, l in enumerate(lines):
        m = re.match(r'\((defverb|defselector|defkeyword) ([^\s()]+) \(', l)
        if not m:
            continue
        kind, name = m.group(1), m.group(2)
        # The parameter list: the balanced group after the name.
        s, depth, j = l[m.end() - 1:], 0, 0
        for j, c in enumerate(s):
            depth += c == '('
            depth -= c == ')'
            if depth == 0:
                break
        params = s[1:j]
        if kind == 'defkeyword':
            types = re.findall(r'\(\S+ ([a-z-]+)\)', params)
            shape = '(keyword ' + ' '.join([name] + [t.upper() for t in types]) + ')'
        else:
            ps = [p[1:].upper() + '…' if p.startswith('&') else p.upper() for p in params.split()]
            shape = '(' + ' '.join([name] + ps) + ')'
        # Up past the group's other definitions to its comment block.
        k = i - 1
        while k >= 0 and lines[k].strip() and not lines[k].startswith(';'):
            k -= 1
        doc = []
        while k >= 0 and lines[k].startswith(';'):
            doc.append(lines[k][1:].strip())
            k -= 1
        doc.reverse()
        fam = kinds[kind]
        if not doc:
            missing[fam].append(name)
        text = ' '.join(doc)
        forms[fam].append((name, shape, text, 'prelude.card', i + 1))
    return forms, missing


def values():
    out = []
    for title, fname, fn in VALUES:
        names = []
        for afn, _, heads, _, _ in parse(os.path.join(COMPILE, fname)):
            if afn == fn:
                names += [h for h in heads if h not in names and h.islower()]
        out.append((title, names))
    return out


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
    for fam, title, _ in all_families():
        out.append(f'| {title} | {len(forms[fam])} | {len(missing[fam])} |')
    out.append('')
    common = family_docs()
    for fam, title, where in all_families():
        if not forms[fam]:
            continue
        out += [f'## {title}', '', where, '']
        if fam in common:
            out += [f'`{common[fam][0]}`', '', common[fam][1], '']
        fname = next((x[2] for x in FAMILIES if x[0] == fam), '')
        if fname.endswith('/'):
            # By subfamily: a heading per file, its forms one level down.
            for rel in family_files(fname):
                group = sorted(e for e in forms[fam] if e[3] == rel)
                if group:
                    out += [f'### {subfamily_title(rel)}', '']
                for h, shape, text, _, _ in group:
                    out += [f'#### `{h}`', '', f'`{shape}`', '', text, '']
            continue
        for h, shape, text, _, _ in sorted(forms[fam]):
            out += [f'### `{h}`', '', f'`{shape}`', '', text, '']
    out += ['## Names', '']
    for title, names in values():
        out += [f'**{title}:** ' + ', '.join(f'`{n}`' for n in names) + '.', '']
    return '\n'.join(out).rstrip('\n') + '\n'


def render_signatures(forms):
    """crates/tcg-lang/src/compile/signatures.rs: (family, head, shape) for every documented form."""
    def lit(s):
        return '"' + s.replace('\\', '\\\\').replace('"', '\\"') + '"'
    out = ['// Generated by scripts/lang-ref.py from the `//:` doc lines of this directory. Do not edit:',
           '// change the doc line and regenerate. Each form\'s shape is checked against every use of',
           '// the form (`signature.rs`): its options, and how many arguments it takes.',
           '',
           '/// (family, head, shape)',
           'pub(super) const SIGNATURES: &[(&str, &str, &str)] = &[']
    for fam, *_ in all_families():
        for h, shape, _, _, _ in sorted(forms[fam]):
            out.append(f'    ({lit(fam)}, {lit(h)}, {lit(shape)}),')
    out.append('];')
    return '\n'.join(out) + '\n'


def render_lsp_forms(forms):
    """crates/tcg-lsp/src/forms.rs: (family, head, shape, text, file, line) for every documented form."""
    def lit(s):
        return '"' + s.replace('\\', '\\\\').replace('"', '\\"') + '"'
    out = ['// Generated by scripts/lang-ref.py from the `//:` doc lines of crates/tcg-lang/src/compile/ and the',
           '// comments of cards/prelude.card. Do not edit: change the doc line or comment and regenerate.',
           '',
           '/// (family, head, shape, text, file, 1-based line of its definition)',
           'pub const FORMS: &[(&str, &str, &str, &str, &str, u32)] = &[']
    for fam, *_ in all_families():
        for h, shape, text, fname, line in sorted(forms[fam]):
            where = 'cards/prelude.card' if fname == 'prelude.card' else f'crates/tcg-lang/src/compile/{fname}'
            out.append(f'    ({lit(fam)}, {lit(h)}, {lit(shape)}, {lit(text)}, {lit(where)}, {line}),')
    out.append('];')
    return '\n'.join(out) + '\n'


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
        where = 'cards/prelude.card' if fname == 'prelude.card' else f'crates/tcg-lang/src/compile/{fname}'
        print(f'{shape}\n  {fam}; {where}:{line}')
        print('  ' + text)
        common = family_docs().get(fam)
        if common:
            print(f'  {common[0]}: {common[1]}')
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
    global CARDS
    args = sys.argv[1:]
    if args[:1] == ['--cards']:
        if len(args) < 3 or not glob.glob(os.path.join(args[1], '*.card')):
            sys.exit('--cards DIR NAME: a directory of card files, and a form')
        CARDS, args = args[1], args[2:]
    forms, missing = inventory()
    if args[:1] == ['--check']:
        bad = False
        for fam, _, _ in all_families():
            if missing[fam]:
                bad = True
                print(f'  no doc line (`//:` above the arm) for {fam}: {", ".join(missing[fam])}')
        current = open(OUT, encoding='utf-8').read() if os.path.exists(OUT) else ''
        if current != render(forms, missing):
            bad = True
            print('  docs/language-reference.md is out of date: run scripts/lang-ref.py')
        sigs = open(SIGS, encoding='utf-8').read() if os.path.exists(SIGS) else ''
        if sigs != render_signatures(forms):
            bad = True
            print('  crates/tcg-lang/src/compile/signatures.rs is out of date: run scripts/lang-ref.py')
        lsp = open(LSP_FORMS, encoding='utf-8').read() if os.path.exists(LSP_FORMS) else ''
        if lsp != render_lsp_forms(forms):
            bad = True
            print('  crates/tcg-lsp/src/forms.rs is out of date: run scripts/lang-ref.py')
        sys.exit(1 if bad else 0)
    if args[:1] == ['--missing']:
        for fam, _, _ in all_families():
            print(f'{fam}: {len(forms[fam])} documented, {len(missing[fam])} without')
            if missing[fam]:
                print('  ' + ' '.join(missing[fam]))
        return
    if args[:1] == ['--family']:
        fam = args[1] if len(args) > 1 else ''
        if fam not in forms:
            sys.exit('families: ' + ', '.join(f[0] for f in all_families()))
        for h, shape, text, _, _ in sorted(forms[fam]):
            print(f'{shape}\n    {text}')
        return
    if args:
        sys.exit(show(args[0], forms))
    open(OUT, 'w', encoding='utf-8').write(render(forms, missing))
    open(SIGS, 'w', encoding='utf-8').write(render_signatures(forms))
    os.makedirs(os.path.dirname(LSP_FORMS), exist_ok=True)
    open(LSP_FORMS, 'w', encoding='utf-8').write(render_lsp_forms(forms))
    total = sum(len(v) for v in forms.values())
    print(f'-> docs/language-reference.md ({total} forms documented, '
          f'{sum(len(v) for v in missing.values())} without a doc line)')


if __name__ == '__main__':
    main()
