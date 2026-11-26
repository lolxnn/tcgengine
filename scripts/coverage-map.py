#!/usr/bin/env python3
"""The coverage map: what the engine plays and follows, as one picture for the README.
(standard library only)

    scripts/coverage-map.py          write docs/coverage.svg

Four treemaps, each cell one item, coloured by its state (the key numbers also go into
README.md, between the `coverage:start` and `coverage:end` markers):

  1. Cards: every card in scope (target/corpus/cards.jsonl), by the era of its first printing
     and the kind of product; playable (`tcg pool`), blocked by a known gap (a certain gap from
     the card's data, scripts/certain-gaps.py, a gap a conversion attempt named, or a clean
     pattern row its text matches, cards/gaps.tsv), quarantined, or not yet attempted.
  2. Rules: every numbered rule of the Comprehensive Rules (docs/cr/cr.txt), by chapter and
     section; implemented with a test, implemented without one, partial, known missing, or not
     yet reviewed (docs/cr/annotations.json; tests cite rules with `CR:` lines).
  3. Gaps: what blocks the rest (cards/gaps.tsv), each gap sized by the corpus cards that have
     it; built or open.
  4. Keywords: the keyword abilities and actions (CR 702, 701) the corpus uses, sized by cards.

Inputs are the repository plus the corpus store (target/corpus, built by scripts/corpus.py) and
the release `tcg` binary (built if missing). The picture is regenerated at each census slice,
not on every commit.
"""
import collections, html, json, os, re, subprocess, sys
from datetime import date

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import corpus  # noqa: E402

ROOT = corpus.ROOT
OUT = os.path.join(ROOT, 'docs/coverage.svg')
W = 1000  # picture width
PAD = 16

# States: (key, label, light fill, dark fill). The reserved status palette (good, warning,
# critical) and a neutral for "not yet"; validated for colour-vision separation in both modes.
STATES = {
    'good': ('#0ca30c', '#0ca30c'),
    'good-untested': ('#0ca30c', '#0ca30c'),  # drawn with a hatch
    'warning': ('#fab219', '#fab219'),
    'critical': ('#d03b3b', '#d03b3b'),
    'none': ('#c9c7bf', '#4a4945'),
}


def load_import(name):
    import importlib.util
    spec = importlib.util.spec_from_file_location(name.replace('-', '_'), os.path.join(ROOT, f'scripts/{name}.py'))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


# ---------------------------------------------------------------------------------------------
# Data

def playable_ids():
    tcg = os.path.join(ROOT, 'target/release/tcg')
    if not os.path.exists(tcg):
        subprocess.run(['cargo', 'build', '-q', '--release', '-p', 'tcg-cli'], cwd=ROOT, check=True)
    out = subprocess.run([tcg, 'pool'], cwd=ROOT, check=True, capture_output=True, text=True).stdout
    return set(re.findall(r' ([0-9a-f-]{36}) +playable$', out, re.M))


def gap_registry():
    rows = []
    for line in open(os.path.join(ROOT, 'cards/gaps.tsv'), encoding='utf-8'):
        if line.startswith('#') or not line.strip():
            continue
        f = line.rstrip('\n').split('\t')
        f += [''] * (9 - len(f))
        rows.append(dict(zip(['id', 'status', 'rule', 'cost', 'cards', 'sole', 'blocked', 'pattern', 'description'], f)))
    return rows


PRODUCT = {'expansion': 'Expansions', 'core': 'Core sets', 'commander': 'Commander products',
           'draft_innovation': 'Draft products'}


def card_cells(cards, playable, registry, cg):
    have = cg.defined_keywords(cards)
    quarantined = {i for r in registry if r['status'] == 'quarantine' for i in r['blocked'].split(',') if i}
    named = {i for r in registry if r['status'] == 'open' for i in r['blocked'].split(',') if i}
    probe = os.path.join(ROOT, 'cards/probe/results.tsv')
    for line in open(probe, encoding='utf-8'):
        f = line.rstrip('\n').split('\t')
        if not line.startswith('#') and len(f) > 6 and f[6] == 'blocked':
            named.add(f[0])
    # A clean pattern row of the registry classifies the cards its text matches (gaps.py
    # card_gaps), with no conversion attempt.
    gp = load_import('gaps')
    known = gp.card_gaps(gp.read(), cards, have)
    groups = collections.defaultdict(lambda: collections.defaultdict(list))
    for c in cards:
        if c['id'] in playable:
            s = 'good'
        elif c['id'] in quarantined:
            s = 'critical'
        elif c['id'] in named or known.get(c['id']) or cg.gaps_of(c, have):
            s = 'warning'
        else:
            s = 'none'
        kind = (c.get('first') or {}).get('set_type', '')
        groups[c['era'] or 'undated'][PRODUCT.get(kind, 'Other products')].append((s, c['name'], c['id']))
    return groups


def rule_cells():
    txt = open(os.path.join(ROOT, 'docs/cr/cr.txt'), encoding='utf-8-sig').read()
    # The rules proper start after the contents, at the second "100. General".
    start = [m.start() for m in re.finditer(r'^100\. General', txt, re.M)][1]
    end = txt.index('\nGlossary', start)
    body = txt[start:end]
    sections = dict(re.findall(r'^(\d{3})\. (.+)$', body, re.M))
    chapters = dict(re.findall(r'^(\d)\. (.+)$', txt[:start], re.M))
    rules = re.findall(r'^(\d{3}\.\d+[a-z]?)\.? ', body, re.M)
    notes = {n['rule']: n.get('status', '') for n in json.load(open(os.path.join(ROOT, 'docs/cr/annotations.json')))['notes']}
    tested = set()
    for d, _, fs in os.walk(os.path.join(ROOT, 'crates')):
        for f in fs:
            if f.endswith('.rs'):
                for m in re.finditer(r'CR: ([0-9a-z., ]+)', open(os.path.join(d, f), encoding='utf-8').read()):
                    tested |= set(re.findall(r'\d{3}\.\d+[a-z]?', m.group(1)))

    def state(r):
        st = notes.get(r, '')
        if st == 'implemented':
            return 'good' if r in tested else 'good-untested'
        if st == 'partial':
            return 'warning'
        if st in ('needed', 'gated'):
            return 'critical'
        if r in tested:
            return 'good'
        return 'none'

    groups = collections.defaultdict(lambda: collections.defaultdict(list))
    for r in rules:
        if notes.get(r) == 'out-of-scope':
            continue
        sec = r.split('.')[0]
        groups[f'{sec[0]}. {chapters.get(sec[0], "")}'][f'{sec} {sections.get(sec, "")}'].append((state(r), r))
    return groups


def states_only(groups):
    """Groups of (state, name) as groups of states (the SVG and the README read only states)."""
    return {g: {s: [x[0] for x in v] for s, v in sub.items()} for g, sub in groups.items()}


def card_images():
    """oracle id -> the path of its Scryfall image after https://cards.scryfall.io/normal/front/
    (the front face's), from the cached bulk oracle file (no network). Card images (c) Wizards of
    the Coast, served by Scryfall."""
    import gzip
    cache = os.path.join(ROOT, 'target/scryfall')
    files = sorted(f for f in os.listdir(cache) if f.startswith('oracle_cards-')) if os.path.isdir(cache) else []
    out = {}
    if not files:
        return out
    for line in gzip.open(os.path.join(cache, files[-1]), 'rt', encoding='utf-8'):
        line = line.strip().rstrip(',')
        if not line.startswith('{'):
            continue
        c = json.loads(line)
        uris = c.get('image_uris') or ((c.get('card_faces') or [{}])[0].get('image_uris')) or {}
        url = uris.get('normal', '')
        m = re.match(r'https://cards\.scryfall\.io/normal/front/(.+?\.jpg)', url)
        oid = c.get('oracle_id') or ((c.get('card_faces') or [{}])[0].get('oracle_id'))
        if m and oid:
            out[oid] = m.group(1)
    return out


def keyword_items(cards, cg):
    have = cg.defined_keywords(cards)
    count, cls = collections.Counter(), {}
    for c in cards:
        for k in {(k['rule'], k['class']) for k in c['keywords'] if k['class'] in ('702', '701')}:
            count[k[0]] += 1
            cls[k[0]] = k[1]
    items = collections.defaultdict(list)
    for k, n in count.items():
        group = 'Keyword abilities (702)' if cls[k] == '702' else 'Keyword actions (701)'
        items[group].append((k, n, 'good' if k in have else 'warning'))
    return items


def gap_items(registry):
    out = collections.defaultdict(list)
    for r in registry:
        n = int(r['cards'] or 0)
        if n == 0 and r['status'] != 'built':
            continue
        kind = r['id'].split('/')[0]
        group = {'prose': 'Rules templates (found by conversion attempts)', 'keyword': 'Keywords',
                 'layout': 'Card layouts', 'cost': 'Cost symbols', 'type': 'Card types',
                 'quarantine': 'Quarantined'}.get(kind, kind)
        state = {'built': 'good', 'quarantine': 'critical'}.get(r['status'], 'warning')
        out[group].append((r['id'].split('/', 1)[1].replace('-', ' '), max(n, 1), state))
    return out


# ---------------------------------------------------------------------------------------------
# Layout: squarified treemap (Bruls, Huizing, van Wijk 2000)

def squarify(sizes, x, y, w, h):
    """Rectangles for these sizes (descending) filling (x, y, w, h)."""
    total = sum(sizes)
    if total <= 0 or not sizes:
        return []
    scale = w * h / total
    areas = [s * scale for s in sizes]
    out, i = [], 0

    def worst(row, side):
        s = sum(row)
        return max(max(side * side * a / (s * s), s * s / (side * side * a)) for a in row)

    while i < len(areas):
        side = min(w, h)
        row = [areas[i]]
        i += 1
        while i < len(areas) and worst(row + [areas[i]], side) <= worst(row, side):
            row.append(areas[i])
            i += 1
        s = sum(row)
        if w >= h:  # a column on the left
            cw = s / h
            cy = y
            for a in row:
                out.append((x, cy, cw, a / cw))
                cy += a / cw
            x, w = x + cw, w - cw
        else:  # a row on top
            rh = s / w
            cx = x
            for a in row:
                out.append((cx, y, a / rh, rh))
                cx += a / rh
            y, h = y + rh, h - rh
    return out


ORDER = ['good', 'good-untested', 'warning', 'critical', 'none']


class Svg:
    def __init__(self):
        self.parts = []
        self.patterns = []

    def rect(self, x, y, w, h, cls, extra=''):
        self.parts.append(f'<rect x="{x:.1f}" y="{y:.1f}" width="{max(w, 0):.1f}" height="{max(h, 0):.1f}" class="{cls}"{extra}/>')

    def text(self, x, y, s, cls='t', size=12, anchor='start'):
        self.parts.append(f'<text x="{x:.1f}" y="{y:.1f}" class="{cls}" font-size="{size}" text-anchor="{anchor}">{html.escape(s)}</text>')

    def grid(self, states, x, y, w, h):
        """Equal cells for these states (sorted), drawn as runs of one state per row, with the cell
        grid on top as a pattern."""
        n = len(states)
        if n == 0 or w < 2 or h < 2:
            return
        cols = max(1, round((w * n / h) ** 0.5))
        rows = -(-n // cols)
        while rows * (w / cols) > h * 1.0001 and cols < n:
            cols += 1
            rows = -(-n // cols)
        cw, ch = w / cols, h / rows
        states = sorted(states, key=ORDER.index)
        for r in range(rows):
            row = states[r * cols:(r + 1) * cols]
            c = 0
            while c < len(row):
                s, e = row[c], c
                while e < len(row) and row[e] == s:
                    e += 1
                self.rect(x + c * cw, y + r * ch, (e - c) * cw, ch, f's-{s}')
                c = e
        if cw >= 3 and ch >= 3:
            pid = f'g{len(self.patterns)}'
            self.patterns.append(f'<pattern id="{pid}" x="{x:.2f}" y="{y:.2f}" width="{cw:.3f}" height="{ch:.3f}" '
                                 f'patternUnits="userSpaceOnUse"><path d="M {cw:.3f} 0 L 0 0 0 {ch:.3f}" class="gl"/></pattern>')
            filled_rows = rows if n % cols == 0 else rows - 1
            self.rect(x, y, w, filled_rows * ch, 'grid', f' fill="url(#{pid})"')
            if filled_rows < rows:
                self.rect(x, y + filled_rows * ch, (n % cols) * cw, ch, 'grid', f' fill="url(#{pid})"')

    def label(self, x, y, w, h, s, size=11):
        """A block label, shortened to fit; none if the block is too small."""
        if w < 28 or h < size + 4:
            return
        room = int((w - 6) / (size * 0.56))
        if room < 3:
            return
        if len(s) > room:
            s = s[:room - 1] + '…'
        self.text(x + 3, y + size + 1, s, 'bl', size)


def pct(states, good=('good', 'good-untested')):
    return sum(s in good for s in states), len(states)


def caption(svg, y, text):
    if text:
        svg.text(PAD, y + 13, text, 'm', 12)
        return y + 20
    return y


def panel_grid(svg, title, groups, y, h, order=None, note=''):
    """A panel of equal cells: groups -> subgroups -> states."""
    allst = [s for g in groups.values() for sg in g.values() for s in sg]
    k, n = pct(allst)
    svg.text(PAD, y + 16, f'{title}: {100 * k / n:.1f}% ({k:,} of {n:,})', 'h', 15)
    y = caption(svg, y + 22, note) + 4
    names = order or sorted(groups, key=lambda g: -sum(len(v) for v in groups[g].values()))
    names = [g for g in names if g in groups]
    sizes = [sum(len(v) for v in groups[g].values()) for g in names]
    for g, (gx, gy, gw, gh) in zip(names, squarify(sizes, PAD, y, W - 2 * PAD, h)):
        sub = groups[g]
        sn = sorted(sub, key=lambda s: -len(sub[s]))
        # Room for the group heading inside its block.
        head = 17 if gh > 40 and gw > 60 else 0
        gk, gn = pct([s for v in sub.values() for s in v])
        rects = squarify([len(sub[s]) for s in sn], gx + 1, gy + head + 1, gw - 2, gh - head - 2)
        for s, (sx, sy, sw, sh) in zip(sn, rects):
            svg.grid(sub[s], sx + 1, sy + 1, sw - 2, sh - 2)
        for s, (sx, sy, sw, sh) in zip(sn, rects):
            sk, sn_ = pct(sub[s])
            svg.label(sx + 1, sy + 1, sw - 2, sh - 2, f'{s} {100 * sk / sn_:.0f}%', 10)
        svg.rect(gx, gy, gw, gh, 'frame')
        if head:
            svg.label(gx, gy, gw, head, f'{g}: {100 * gk / gn:.0f}% ({gk:,}/{gn:,})', 12)
    return y + h + 14


def panel_weighted(svg, title, items, y, h, headline, note=''):
    """A panel of cells sized by weight: groups -> (name, weight, state)."""
    alls = [i for v in items.values() for i in v]
    svg.text(PAD, y + 16, f'{title}: {headline(alls)}', 'h', 15)
    y = caption(svg, y + 22, note) + 4
    names = sorted(items, key=lambda g: -sum(i[1] for i in items[g]))
    for g, (gx, gy, gw, gh) in zip(names, squarify([sum(i[1] for i in items[g]) for g in names], PAD, y, W - 2 * PAD, h)):
        head = 17 if gh > 40 and gw > 80 else 0
        its = sorted(items[g], key=lambda i: (ORDER.index(i[2]), -i[1]))
        its = sorted(its, key=lambda i: -i[1])
        for (name, n, s), (x, yy, w, hh) in zip(its, squarify([i[1] for i in its], gx + 1, gy + head + 1, gw - 2, gh - head - 2)):
            svg.parts.append(f'<rect x="{x + 0.5:.1f}" y="{yy + 0.5:.1f}" width="{max(w - 1, 0):.1f}" '
                             f'height="{max(hh - 1, 0):.1f}" class="s-{s}"><title>{html.escape(name)}: {n:,} cards</title></rect>')
            if w > 30 and hh > 14:
                full = f'{name} {n:,}'
                svg.label(x, yy, w, hh, full if len(full) * 5.6 < w - 6 else name, 10)
        svg.rect(gx, gy, gw, gh, 'frame')
        if head:
            svg.label(gx, gy, gw, head, g, 12)
    return y + h + 14


def legend(svg, y, entries):
    x = PAD
    for cls, text in entries:
        svg.rect(x, y - 10, 12, 12, f's-{cls}')
        if cls == 'good-untested':
            svg.rect(x, y - 10, 12, 12, 'hatch')
        svg.text(x + 17, y, text, 't', 12)
        x += 17 + len(text) * 6.6 + 18
    return y + 18


def main():
    cards = corpus.load()
    cg = load_import('certain-gaps')
    registry = gap_registry()
    playable = playable_ids()
    svg = Svg()
    y = PAD
    svg.text(PAD, y + 20, 'tcg-engine: what the engine plays and follows', 'h', 20)
    svg.text(W - PAD, y + 20, f'generated {date.today().isoformat()} by scripts/coverage-map.py', 'm', 11, 'end')
    y += 34
    svg.text(PAD, y + 10, 'Each small cell is one item. Green: done; yellow: blocked by a known missing piece; '
             'grey: not attempted or not reviewed yet.', 'm', 12)
    y += 26

    named_cards = card_cells(cards, playable, registry, cg)
    cg_groups = states_only(named_cards)
    y = panel_grid(svg, 'Cards playable', cg_groups, y, 430,
                   order=[e for _, e in corpus.ERAS] + ['undated'],
                   note='Every card legal in Commander or Vintage, by era of first printing. Grey cards have not been '
                        'attempted; a sampled estimate says about half of them need nothing new.')
    y = legend(svg, y, [('good', 'playable'), ('warning', 'blocked by a known gap'),
                        ('none', 'not attempted yet'), ('critical', 'quarantined')]) + 10

    named_rules = rule_cells()
    rules = states_only(named_rules)
    y = panel_grid(svg, 'Comprehensive Rules reviewed and implemented', rules, y, 360,
                   order=sorted(rules),
                   note='Every numbered rule, by chapter and section. A rule counts once its implementation is written '
                        'down against the rule text; grey ones may already be followed.')
    y = legend(svg, y, [('good', 'implemented, with a test'), ('good-untested', 'implemented, no test yet'),
                        ('warning', 'partial'), ('critical', 'known missing'), ('none', 'not reviewed yet')]) + 10

    gaps = gap_items(registry)
    def gap_head(alls):
        return (f'{sum(i[2] == "warning" for i in alls)} open, {sum(i[2] == "good" for i in alls)} built, '
                f'{sum(i[2] == "critical" for i in alls)} quarantined')
    y = panel_weighted(svg, 'Missing pieces', gaps, y, 300, gap_head,
                       note='Each piece the engine lacks, sized by how many cards use it (a card can need several).')
    y = legend(svg, y, [('good', 'built'), ('warning', 'open'), ('critical', 'quarantined')]) + 10

    kws = keyword_items(cards, cg)
    def kw_head(alls):
        tw = sum(i[1] for i in alls)
        gw_ = sum(i[1] for i in alls if i[2] == 'good')
        return f'{sum(i[2] == "good" for i in alls)} of {len(alls)} supported, {100 * gw_ / tw:.0f}% of keyword uses'
    y = panel_weighted(svg, 'Keywords', kws, y, 220, kw_head,
                       note='The keyword abilities and actions (CR 702, 701) the cards use, sized by how many cards '
                            'have each.')
    y = legend(svg, y, [('good', 'supported'), ('warning', 'not yet')]) + 10

    # The next pieces to build: open gaps that alone block the most cards.
    svg.text(PAD, y + 14, 'Next to build: open gaps that are the only certain gap of the most cards', 'h', 15)
    y += 24
    top = sorted((r for r in registry if r['status'] == 'open' and r['sole']), key=lambda r: -int(r['sole']))[:12]
    for i, r in enumerate(top):
        cx, cy = PAD + (i % 2) * (W / 2), y + 14 + (i // 2) * 17
        svg.text(cx, cy, f'{r["id"]}', 'mono', 11)
        svg.text(cx + 250, cy, f'{int(r["sole"]):,} cards (CR {r["rule"]})', 'm', 11)
    y += 14 + ((len(top) + 1) // 2) * 17 + PAD

    style = '''
  .bg { fill: #fcfcfb } .t { fill: #0b0b0b } .h { fill: #0b0b0b; font-weight: 600 } .m { fill: #52514e }
  .mono { fill: #0b0b0b; font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace }
  .bl { fill: #0b0b0b; font-weight: 600; paint-order: stroke; stroke: #fcfcfbcc; stroke-width: 3px }
  .frame { fill: none; stroke: #52514e; stroke-width: 1 } .grid { pointer-events: none }
  .gl { fill: none; stroke: #fcfcfb; stroke-opacity: .55; stroke-width: .6 }
  .hatch { fill: url(#hatch) } .hl { stroke: #fcfcfb; stroke-width: 1.4 }
''' + ''.join(f'  .s-{k} {{ fill: {v[0]} }}\n' for k, v in STATES.items()) + '''
  @media (prefers-color-scheme: dark) {
    .bg { fill: #1a1a19 } .t, .h, .mono { fill: #f0efec } .m { fill: #c3c2b7 }
    .bl { fill: #f0efec; stroke: #1a1a19cc } .frame { stroke: #c3c2b7 } .gl { stroke: #1a1a19 } .hl { stroke: #1a1a19 }
''' + ''.join(f'    .s-{k} {{ fill: {v[1]} }}\n' for k, v in STATES.items()) + '''  }
  text { font-family: system-ui, -apple-system, "Segoe UI", Roboto, sans-serif }
'''
    # Untested rules: the same green with a hatch, so the state isn't told by colour alone.
    patterns = ['<pattern id="hatch" width="4" height="4" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">'
                '<line x1="0" y1="0" x2="0" y2="4" class="hl"/></pattern>'] + svg.patterns
    hatch_overlays = []
    body = []
    for p in svg.parts:
        body.append(p)
        if 'class="s-good-untested"' in p:
            hatch_overlays.append(p.replace('class="s-good-untested"', 'class="hatch"'))
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {y:.0f}" width="{W}" height="{y:.0f}" '
           'role="img" aria-label="Coverage map of tcg-engine: cards playable, rules implemented, missing pieces, keywords">',
           f'<style>{style}</style>', '<defs>', *patterns, '</defs>',
           f'<rect class="bg" x="0" y="0" width="{W}" height="{y:.0f}"/>', *body, *hatch_overlays, '</svg>']
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    open(OUT, 'w', encoding='utf-8').write('\n'.join(out) + '\n')
    print(f'-> {os.path.relpath(OUT, ROOT)} ({os.path.getsize(OUT) // 1024} KB)', file=sys.stderr)
    readme_indicators(cg_groups, rules, gaps, kws)
    web_data(named_cards, named_rules, registry, kws, top)


WEB = os.path.join(ROOT, 'web/static/coverage.json')


def web_data(cards, rules, registry, kws, top):
    """The same panels as a browsable tree for the simulator's coverage page (web/src/components/
    Coverage.svelte): each node is {n: name, c: [children]} or a leaf {n, s: state[, w: weight,
    d: detail]}. Not committed (web/.gitignore); regenerated with the picture."""
    images = card_images()

    def item(x):
        d = {'n': x[1], 's': x[0]}
        if len(x) > 2 and images.get(x[2]):
            d['i'] = images[x[2]]
        return d

    def grid(groups, order=None):
        names = [g for g in (order or sorted(groups)) if g in groups]
        return [{'n': g, 'c': [{'n': sub, 'c': [item(x) for x in sorted(groups[g][sub], key=lambda x: (ORDER.index(x[0]), x[1]))]}
                              for sub in sorted(groups[g], key=lambda k: -len(groups[g][k]))]} for g in names]
    notes = {n['rule']: n for n in json.load(open(os.path.join(ROOT, 'docs/cr/annotations.json')))['notes']}
    rule_tree = grid(rules, sorted(rules))
    for ch in rule_tree:
        for sec in ch['c']:
            for leaf in sec['c']:
                note = notes.get(leaf['n'])
                if note and note.get('reasoning'):
                    leaf['d'] = note['reasoning'][:300]
    groups = collections.defaultdict(list)
    for r in registry:
        n = int(r['cards'] or 0)
        if n == 0 and r['status'] != 'built':
            continue
        kind = r['id'].split('/')[0]
        group = {'prose': 'Rules templates (found by conversion attempts)', 'keyword': 'Keywords',
                 'layout': 'Card layouts', 'cost': 'Cost symbols', 'type': 'Card types',
                 'quarantine': 'Quarantined'}.get(kind, kind)
        state = {'built': 'good', 'quarantine': 'critical'}.get(r['status'], 'warning')
        groups[group].append({'n': r['id'], 's': state, 'w': max(n, 1),
                              'd': f'{n:,} cards; CR {r["rule"]}. {r["description"][:280]}'})
    gap_tree = [{'n': g, 'c': sorted(v, key=lambda x: -x['w'])} for g, v in sorted(groups.items(), key=lambda kv: -sum(x['w'] for x in kv[1]))]
    kw_tree = [{'n': g, 'c': [{'n': k, 's': s, 'w': n, 'd': f'{n:,} cards'} for k, n, s in sorted(v, key=lambda x: -x[1])]}
               for g, v in sorted(kws.items())]
    readme = open(os.path.join(ROOT, 'README.md'), encoding='utf-8').read()
    m = re.search(r'<!-- coverage:start.*?<!-- coverage:end -->', readme, re.S)
    indicators = re.findall(r'^\| ([^|]+?) \| ([^|]+?) \|$', m.group(0), re.M)[1:] if m else []
    data = {
        'generated': date.today().isoformat(),
        'indicators': [[a, b] for a, b in indicators if not set(a) <= set('-')],
        'next': [{'n': r['id'], 'w': int(r['sole']), 'd': f'CR {r["rule"]}. {r["description"][:280]}'} for r in top],
        'panels': [
            {'title': 'Cards playable', 'kind': 'grid', 'note': 'Every card legal in Commander or Vintage, by era of first printing and kind of product.',
             'legend': [['good', 'playable'], ['warning', 'blocked by a known gap'], ['none', 'not attempted yet'], ['critical', 'quarantined']],
             'c': grid(cards, [e for _, e in corpus.ERAS] + ['undated'])},
            {'title': 'Comprehensive Rules', 'kind': 'grid', 'note': 'Every numbered rule, by chapter and section.',
             'legend': [['good', 'implemented, with a test'], ['good-untested', 'implemented, no test yet'], ['warning', 'partial'],
                        ['critical', 'known missing'], ['none', 'not reviewed yet']],
             'c': rule_tree},
            {'title': 'Missing pieces', 'kind': 'weighted', 'note': 'Each piece the engine lacks, sized by how many cards use it.',
             'legend': [['good', 'built'], ['warning', 'open'], ['critical', 'quarantined']], 'c': gap_tree},
            {'title': 'Keywords', 'kind': 'weighted', 'note': 'The keyword abilities and actions the cards use, sized by cards.',
             'legend': [['good', 'supported'], ['warning', 'not yet']], 'c': kw_tree},
        ],
    }
    os.makedirs(os.path.dirname(WEB), exist_ok=True)
    with open(WEB, 'w', encoding='utf-8') as f:
        json.dump(data, f, separators=(',', ':'), ensure_ascii=False)
    print(f'-> {os.path.relpath(WEB, ROOT)} ({os.path.getsize(WEB) // 1024} KB)', file=sys.stderr)


def readme_indicators(cards, rules, gaps, kws):
    """The key numbers, written into README.md between the coverage markers."""
    flat = lambda g: [s for sub in g.values() for v in sub.values() for s in v]
    c, r = collections.Counter(flat(cards)), collections.Counter(flat(rules))
    nc, nr = sum(c.values()), sum(r.values())
    g = collections.Counter(i[2] for v in gaps.values() for i in v)
    k = [i for v in kws.values() for i in v]
    kuse = sum(i[1] for i in k)
    tests = 0
    for d, _, fs in os.walk(os.path.join(ROOT, 'crates')):
        tests += sum(open(os.path.join(d, f), encoding='utf-8').read().count('#[test]') for f in fs if f.endswith('.rs'))
    rows = [
        ('Cards playable', f'{c["good"]:,} of {nc:,} ({100 * c["good"] / nc:.1f}%)'),
        ('Cards blocked by a known missing piece', f'{c["warning"]:,}'),
        ('Cards not attempted yet', f'{c["none"]:,}'),
        ('Comprehensive Rules implemented', f'{r["good"] + r["good-untested"]:,} of {nr:,} numbered rules '
                                            f'({r["good"]:,} of them with a test); {r["warning"]} partial'),
        ('Keywords supported', f'{sum(i[2] == "good" for i in k)} of {len(k)}, '
                               f'{100 * sum(i[1] for i in k if i[2] == "good") / kuse:.0f}% of keyword uses on cards'),
        ('Missing pieces', f'{g["warning"]} open, {g["good"]} built'),
        ('Tests', f'{tests:,}, plus 150 random games on every commit'),
    ]
    block = ['<!-- coverage:start (generated by scripts/coverage-map.py) -->', '',
             f'| Indicator ({date.today().isoformat()}) | Value |', '|---|---|']
    block += [f'| {a} | {b} |' for a, b in rows]
    block += ['', '<!-- coverage:end -->']
    path = os.path.join(ROOT, 'README.md')
    text = open(path, encoding='utf-8').read()
    m = re.search(r'<!-- coverage:start.*?<!-- coverage:end -->', text, re.S)
    if not m:
        print('README.md has no coverage markers: indicators not written', file=sys.stderr)
        return
    open(path, 'w', encoding='utf-8').write(text[:m.start()] + '\n'.join(block) + text[m.end():])
    print('-> README.md (indicators)', file=sys.stderr)


if __name__ == '__main__':
    main()
