#!/usr/bin/env python3
"""K8 T4, the construct inventory: what the card language offers, and what each card uses.
(standard library only; docs/archive/plans/k8-corpus-analysis.md §5)

    scripts/constructs.py                 write the inventory and the usage tables
    scripts/constructs.py FILE.card ...   the constructs those card files use
    scripts/constructs.py --find NAME     the cards that use construct NAME

What the language offers, read from its sources:
  - compiler forms: every string arm of the compiler's `match` blocks, by form family (the file:
    verbs/ verb, expressions.rs and predicates.rs expression, modifications.rs modifier, patterns.rs
    event pattern, statements.rs and costs.rs statement, abilities.rs and rules.rs ability, mod.rs card
    field);
  - options: every `:name` the compiler reads (`named.get("…")`, `named.contains_key("…")`);
  - prelude definitions: `defverb`, `defselector`, `defkeyword` in cards/prelude.card;
  - intrinsic keywords (crates/tcg-lang/src/compile/mod.rs, read by kernel procedures).

What a card uses: every symbol of its .card file (list heads, atoms, `:options`, keywords) that
names one of those. A symbol a card uses that names none of them is reported as unknown: either
a binding or literal (a card name, a number), or a form this reading missed; the summary lists the
heads, which should be none.

Writes to target/corpus/: constructs.tsv (construct, family, defined in, cards using it, examples),
card-constructs.tsv (oracle_id, name, constructs), constructs.md (the summary: counts per family,
constructs used by one card only, constructs no card uses).
"""
import collections, glob, os, re, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
COMPILE = os.path.join(ROOT, 'crates/tcg-lang/src/compile')
OUT = os.path.join(ROOT, 'target/corpus')
# By file; the labels are this inventory's own (unchanged when the compiler's files were split by family, 2026-12-13).
FAMILIES = {'verbs/': 'verb', 'expressions.rs': 'expression', 'predicates.rs': 'expression',
            'modifications.rs': 'modifier', 'patterns.rs': 'event pattern', 'statements.rs': 'statement',
            'costs.rs': 'statement', 'abilities.rs': 'ability', 'rules.rs': 'ability', 'mod.rs': 'card field'}
ARM = re.compile(r'^\s*((?:"[^"\s]+"\s*\|\s*)*"[^"\s]+")\s*(?:if\b[^=]*)?=>', re.M)
# Other ways the compiler recognizes a form: `Some("x") =>`, `(_, Some("x")) =>`, `head() == Some("x")`,
# `k @ ("a" | "b") =>`.
OTHER = [re.compile(r'Some\("([a-z][a-z0-9-]*)"\)\)?\s*=>'), re.compile(r'head\(\)\s*[!=]=\s*Some\("([a-z][a-z0-9-]*)"\)'),
         re.compile(r'@\s*\(((?:"[^"]+"\s*\|?\s*)+)\)\s*=>')]
OPTION = re.compile(r'named\.(?:get|contains_key|remove)\("([a-z][a-z0-9-]*)"\)')


def inventory():
    """construct name -> {'family': set, 'where': set}."""
    inv = collections.defaultdict(lambda: {'family': set(), 'where': set()})
    for f in sorted(glob.glob(os.path.join(COMPILE, '**', '*.rs'), recursive=True)):
        # By path: a family split by subfamily (`verbs/`) is one family, whatever the file.
        base = os.path.relpath(f, COMPILE)
        family = FAMILIES.get(base) or next((v for k, v in FAMILIES.items() if k.endswith('/') and base.startswith(k)), None)
        src = open(f, encoding='utf-8').read()
        if family:
            for arm in ARM.findall(src) + [a for rx in OTHER for a in rx.findall(src)]:
                for name in re.findall(r'"([^"]+)"', arm) if '"' in arm else [arm]:
                    if not re.match(r'^[a-z+*/<>=-][a-z0-9?<>=-]*$', name):
                        continue  # a message or placeholder, not a form
                    inv[name]['family'].add(family)
                    inv[name]['where'].add(f'compile/{base}')
        for name in OPTION.findall(src):
            inv[':' + name]['family'].add('option')
            inv[':' + name]['where'].add(f'compile/{base}')
        if base == 'mod.rs':
            m = re.search(r'const INTRINSIC: \[&str; \d+\] = \[(.*?)\];', src, re.S)
            for name in re.findall(r'"([^"]+)"', m.group(1)):
                inv[name]['family'].add('keyword (intrinsic)')
                inv[name]['where'].add('compile/mod.rs')
    prelude = re.sub(r';[^\n]*', '', open(os.path.join(ROOT, 'cards/prelude.card'), encoding='utf-8').read())
    for kind, name in re.findall(r'\((defverb|defselector|defkeyword) ([^\s()]+)', prelude):
        fam = {'defverb': 'verb (prelude)', 'defselector': 'selector (prelude)', 'defkeyword': 'keyword (prelude)'}[kind]
        inv[name]['family'].add(fam)
        inv[name]['where'].add('cards/prelude.card')
    return inv


def read_sx(src):
    """S-expressions of a card file as nested lists of str; strings become ('str', text)."""
    src = re.sub(r';[^\n]*', '', src)
    tokens = re.findall(r'"(?:[^"\\]|\\.)*"|[()]|[^\s()"]+', src)
    stack = [[]]
    for t in tokens:
        if t == '(':
            stack.append([])
        elif t == ')':
            done = stack.pop()
            stack[-1].append(done)
        elif t.startswith('"'):
            stack[-1].append(('str', t[1:-1]))
        else:
            stack[-1].append(t)
    return stack[0]


def symbols(x, heads, atoms):
    if isinstance(x, list):
        if x and isinstance(x[0], str):
            heads.append(x[0])
            if x[0] == 'keyword' and len(x) > 1 and isinstance(x[1], str):
                heads.append(x[1])
        for i, y in enumerate(x):
            if i == 0 and isinstance(y, str):
                continue
            if isinstance(y, list) and len(y) == 2 and isinstance(y[0], str) and isinstance(x[i - 1], str) \
                    and x[i - 1].startswith(':'):
                symbols(y[1], heads, atoms)  # (BINDING PATTERN) after an option: the head is a binding
                continue
            symbols(y, heads, atoms)
    elif isinstance(x, str):
        atoms.append(x)


def card_usage(path, inv):
    """(oracle_id, name, used constructs, unknown heads) for each card form in a file."""
    out = []
    for form in read_sx(open(path, encoding='utf-8').read()):
        if not (isinstance(form, list) and form and form[0] == 'card'):
            continue
        name = form[1][1] if len(form) > 1 and isinstance(form[1], tuple) else '?'
        oid = next((f[1][1] for f in form if isinstance(f, list) and f and f[0] == 'oracle-id'
                    and isinstance(f[1], tuple)), '')
        heads, atoms = [], []
        symbols(form, heads, atoms)
        used = {s for s in heads + atoms if s in inv}
        unknown = {h for h in heads if h not in inv and not h.startswith(':')}
        out.append((oid, name, used, unknown))
    return out


def prelude_usage(inv):
    """Constructs used inside prelude definitions: they're in use whenever the definition is."""
    used = set()
    for form in read_sx(open(os.path.join(ROOT, 'cards/prelude.card'), encoding='utf-8').read()):
        if isinstance(form, list) and form and form[0] in ('defverb', 'defselector', 'defkeyword'):
            heads, atoms = [], []
            for part in form[3:]:
                symbols(part, heads, atoms)
            used |= {x for x in heads + atoms if x in inv and x != form[1]}
    return used


def card_files():
    return sorted(glob.glob(os.path.join(ROOT, 'cards/oracle/**/*.card'), recursive=True))


def main():
    args = sys.argv[1:]
    inv = inventory()
    if args and args[0] == '--find':
        for f in card_files():
            for _, name, used, _ in card_usage(f, inv):
                if args[1] in used:
                    print(f'{os.path.relpath(f, ROOT)}: {name}')
        return
    if args:
        for f in args:
            for _, name, used, unknown in card_usage(f, inv):
                fams = collections.defaultdict(list)
                for u in sorted(used):
                    fams['/'.join(sorted(inv[u]['family']))].append(u)
                print(f'{name}:')
                for fam, names in sorted(fams.items()):
                    print(f'  {fam}: {" ".join(names)}')
                if unknown:
                    print(f'  unknown heads: {" ".join(sorted(unknown))}')
        return

    uses = collections.defaultdict(list)
    unknown_heads = collections.Counter()
    rows = []
    for f in card_files():
        for oid, name, used, unknown in card_usage(f, inv):
            rows.append((oid, name, sorted(used)))
            for u in used:
                uses[u].append(name)
            unknown_heads.update(unknown)
    os.makedirs(OUT, exist_ok=True)
    with open(os.path.join(OUT, 'constructs.tsv'), 'w', encoding='utf-8') as f:
        f.write('# construct\tfamily\tdefined in\tcards\texamples\n')
        for name in sorted(inv, key=lambda n: (-len(uses[n]), n)):
            e = inv[name]
            f.write(f'{name}\t{", ".join(sorted(e["family"]))}\t{", ".join(sorted(e["where"]))}\t{len(uses[name])}\t'
                    f'{"; ".join(sorted(uses[name])[:3])}\n')
    with open(os.path.join(OUT, 'card-constructs.tsv'), 'w', encoding='utf-8') as f:
        f.write('# oracle_id\tname\tconstructs\n')
        for oid, name, used in sorted(rows, key=lambda r: r[1]):
            f.write(f'{oid}\t{name}\t{" ".join(used)}\n')

    fam_count = collections.Counter(fam for e in inv.values() for fam in e['family'])
    used_fam = collections.Counter(fam for n, e in inv.items() if uses[n] for fam in e['family'])
    via_prelude = prelude_usage(inv)
    single = sorted(n for n in inv if len(uses[n]) == 1)
    unused = sorted(n for n in inv if not uses[n] and n not in via_prelude)
    md = ['# Construct inventory\n',
          f'Generated by `scripts/constructs.py`: {len(inv)} constructs the language offers, read from the compiler '
          f'and the prelude; {len(rows)} converted cards.\n',
          '| Family | Constructs | Used by a card |', '|---|---:|---:|']
    for fam, n in sorted(fam_count.items(), key=lambda kv: -kv[1]):
        md.append(f'| {fam} | {n} | {used_fam[fam]} |')
    md.append(f'\n**Used by one card only** ({len(single)}; the card-conversion skill\'s warning sign):\n')
    md.append(', '.join(f'`{n}` ({uses[n][0]})' for n in single) or 'none')
    md.append(f'\n\n**Used by no converted card nor the prelude** ({len(unused)}: kernel tests, the stress catalog, '
              'other forms\' arguments, or dead):\n')
    md.append(', '.join(f'`{n}`' for n in unused) or 'none')
    md.append('\n\n**Heads not in the inventory** (should be none: a form this reading missed):\n')
    md.append(', '.join(f'`{h}` ({n})' for h, n in unknown_heads.most_common()) or 'none')
    open(os.path.join(OUT, 'constructs.md'), 'w', encoding='utf-8').write('\n'.join(md) + '\n')
    print(f'{len(inv)} constructs, {len(rows)} cards, {len(single)} used once, {len(unused)} unused, '
          f'{len(unknown_heads)} unknown heads -> {OUT}', file=sys.stderr)


if __name__ == '__main__':
    main()
