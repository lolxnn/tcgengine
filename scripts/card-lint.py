#!/usr/bin/env python3
"""Mistakes that compile: card files whose code can't mean their Oracle text (standard library only).

    scripts/card-lint.py [FILE...]     check these card files (default: all of cards/oracle)

Each rule is a mistake a review found in a converted card (docs/reports/2026-11-24-blind-conversion.md).
A finding is judged by a person: fix the card, or add `; lint: RULE reason` to it when it is right.
Exits 1 when there are findings.

  delayed-new-object  (new-object X) read in the body of a delayed trigger: an object is followed
                      through its zone change only during that turn. Bind it before: (let c (new-object x))
                      (not the object the delayed trigger's own pattern binds). Also in an `effect` that
                      lasts beyond the turn: its set is read again later
  dead-binding        an object that a dies or moves pattern bound, moved, exiled or given counters as
                      itself: it is the object before the move, so nothing happens. (new-object x)
  delayed-sacrifice   (sacrifice X) of a bound object in a delayed trigger: its controller may have changed
                      (701.21a). (sacrifice (permanents (and (is X) (controlled-by you))))
  only-spell          "Spend this mana only to cast …" whose `:only` doesn't require a spell: the mana
                      would pay for abilities too
  times-one-color     "any combination of" with `:times` on a color choice: it adds one color N times
  forced-find         a choice in a library that must be made: a hidden zone search may fail to find
                      (701.23b); write `search`, or `:up-to`
  bare-defender       (defending-player) without an attacker in an ability of something that isn't the
                      attacker: none with several opponents (802.2a)
  one-at-a-time       "each opponent|player [who …] mills|discards|sacrifices|loses|gains|creates|exiles", "damage to
                      each opponent|player" as a for-each outside `together` (its body the verb, or an `if`
                      around it): it happens at the same time (101.4)
  delayed-if          a delayed trigger whose text has an intervening "if" ("At the beginning of the next end
                      step, if …", 603.4) written with no `:if`: an `if` in its body is checked only on
                      resolution, so it triggers when it shouldn't (and a `:once` one ends). `:if COND`
  divided-apart       damage divided among targets (`share`) dealt by a for-each outside `together`: one
                      action, dealt at the same time (608.2f; "one or more are dealt damage" triggers once)
  both-names          a card with a back face, an Adventure or a prepare spell named "A // B": its name is the
                      front face's (only a split card, of two halves, has both: 709.4)
  any-number-min      `:any-number` with `:min N` (N > 0) on a card whose text says "any number of": zero
                      targets is a legal number (115.6). Drop the `:min` (step 5: Spreading Flames)
  create-apart        a for-each whose body only creates tokens, outside `together`: "for each …, create …"
                      is one action, so the tokens enter at once (101.4, 608.2e; the Mirror-Style Master
                      ruling). Wrap it in `together` (step 5: Grist's blind conversion)
  discarded-read      a characteristic of a discarded card read after the discard through the name it had in
                      the hand: a new object now (400.7), and a hand keeps no last known information, so it
                      reads 0 or false. (as gone (discard d)), then read `gone` (batch 9: Summon: Kujata)
  sacrificed-read     a characteristic of a sacrificed permanent read through the result's name,
                      (as d (sacrifice s)) then (mana-value d): that is the card in the graveyard, not the
                      permanent as it last existed (608.2h: a copy, a token). Read `s`
  status-in-if        `:if (holds this tapped)` (untapped, attacking, token, designated …) on a trigger: false on
                      resolution once the source has left, though the ability reads it as it last existed
                      (603.4, 608.2h). (was this …)
  first-time          "for the first time each turn" written `:once-each-turn`, which counts only the times this
                      ability triggered, not what happened before its source arrived. `:nth 1`
  this-or-another     "Whenever this creature or another [type] …" whose pattern has no (is this): the source
                      counts whatever it is as the event happens. (or (is this) TYPE)
  artifact-creature   "becomes a … artifact creature" written with `set-types`: it keeps its other card types
                      (205.1b). `add-types`, with `set-subtypes` for the creature types
  is-applied-after    "… onto the battlefield. It's a black Zombie …" (it is, it has) written as an `effect`
                      after the move: what it is or has begins as it enters (611.2e), so what sees it enter
                      sees it so. `move … :is (MOD…)`; only "becomes" and "gains" come after (gap round 6)
  enters-pt-copiable  "as … enters, it becomes an N/N …" written as plain modifications: an "as … enters" effect
                      that sets power and toughness is copiable (613.2a). `(copy-of it :except … )`
  not-modes           `choose-one` on a card whose printed text has no bulleted list (700.2; spree's "+" and pawprint
                      modes count, 702.172b, 700.2i): "a flying, lifelink, or
                      +1/+1 counter" is chosen on resolution (608.2d), not as the ability is put on the stack.
                      `(choose-number k :by you :options ("a flying counter" …))` (gap round 7)
  cast-not-play       `(play-free X)` on a card whose text only says "cast": playing a card may be playing a
                      land face of it (701.18b, 712.9). `(play-free X :as-spell any)` (batch 10)
  rule-not-ability    a permanent that "gains hexproof" or "has hexproof" written as the bare rule `(hexproof)`, which
                      only players take: nothing would see it has hexproof, or make it lose it (702.11b, 113.10).
                      `(add-ability (keyword hexproof))` (batch 10)
  damage-per-event    a trigger on damage a source deals to anything (no `:to-player` or `:to-object`) outside
                      `one-or-more`: damage dealt to several things at once is one event for the trigger, so it
                      triggers once, its amount the total (603.2c; the Vessel of the All-Consuming ruling).
                      `(one-or-more (dealt-damage :source …) :total n)` (gap round 8: 15 cards)
"""
import glob, os, re, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def parse(src):
    """The S-expressions of a source, as nested lists of atoms (comments gone)."""
    stack = [[]]
    for t in re.findall(r';[^\n]*|"[^"]*"|[()]|[^\s()";]+', src):
        if t[0] == ';':
            continue
        if t == '(':
            stack.append([])
        elif t == ')':
            x = stack.pop()
            stack[-1].append(x)
        else:
            stack[-1].append(t)
    return stack[0]


def head(x):
    return x[0] if isinstance(x, list) and x and isinstance(x[0], str) else None


def walk(x, path=()):
    """Every form, with the forms around it (outermost first)."""
    if isinstance(x, list):
        yield x, path
        for y in x:
            yield from walk(y, path + (x,))


def has(x, name):
    return any(head(y) == name for y, _ in walk(x))


def flat(x):
    return ' '.join(flat(y) for y in x) if isinstance(x, list) else x


def atoms(x):
    return flat(x).split()


def option(x, name):
    return x[x.index(name) + 1] if name in x and x.index(name) + 1 < len(x) else None


def oracle_text(src):
    return re.sub(r'\s+', ' ', ' '.join(re.findall(r'^\s*;\s?(.*)$', src, re.M)))


def printed(src):
    """The card's raw file (its printed text), or '' when there is none."""
    i = re.search(r'\(oracle-id "([^"]+)"\)', src)
    raw = glob.glob(os.path.join(ROOT, f'cards/raw/*--{i[1]}.txt')) if i else []
    return open(raw[0], encoding='utf-8').read() if raw else ''


def needs_spell(p):
    """Whether a predicate holds of spells only."""
    if p in ('spell', 'instant', 'sorcery'):
        return True
    if head(p) == 'and':
        return any(needs_spell(q) for q in p[1:])
    if head(p) == 'or':
        return all(needs_spell(q) for q in p[1:])
    return False


def bound(trigger):
    """The name a dies or moves-from pattern binds, as a list (empty: none)."""
    pat = trigger[1] if len(trigger) > 1 else None
    if head(pat) == 'one-or-more':
        pat = pat[1]
    if head(pat) == 'dies' or head(pat) == 'moves' and option(pat, ':from') == 'battlefield':
        return pat[1:2]
    return []


READS = {'mana-value', 'power', 'toughness', 'holds', 'was', 'colors-among', 'card-types-among', 'mana-cost-of'}


def reads(x, name):
    """Whether a form reads a characteristic of what `name` is bound to, directly or through a loop over it."""
    return any(head(y) in READS and len(y) > 1 and y[1] == name
               or head(y) in ('max-over', 'sum-over', 'for-each') and len(y) > 3 and y[2] == name
               and isinstance(y[1], str) and any(reads(z, y[1]) for z in y[3:])
               for y, _ in walk(x))


def findings(src):
    text = oracle_text(src)
    only_cast = re.search(r'spend this mana only to cast (?![^.]*\bactivate\b)', text, re.I)
    verbs = {'mills': 'mill', 'discards': 'discard', 'sacrifices': 'sacrifice', 'loses': 'lose-life',
             'gains': 'gain-life', 'creates': 'create-tokens', 'exiles': 'exile'}
    each = {verbs[v.lower()] for v in
            re.findall(r'\beach (?:opponent|player|other player)(?: who [^,.]*?)? (%s)\b' % '|'.join(verbs), text, re.I)}
    # 603.4 on a delayed trigger: "at the beginning of the next end step, if …"
    delayed_if = re.search(r'\b(at the beginning of|when|whenever) [^.,]*\b(next|this turn)\b[^.,]*, if ', text, re.I)
    if delayed_if and any(head(x) == 'delayed' for top in parse(src) for x, _ in walk(top)) \
            and not any(head(x) == 'delayed' and ':if' in x for top in parse(src) for x, _ in walk(top)):
        yield 'delayed-if'
    # 611.2e: what is put onto the battlefield "is" or "has" something.
    is_so = re.search(r"\b(?:onto|to) the battlefield\b[^.]*\. (?:If [^.,]*, )?(?:It|They|Each of them|(?:that|those) \w+)"
                      r"(?:'s|'re| is| are| has| have) (?!enchanted\b)", text, re.I)
    if re.search(r'damage to each (opponent|player)', text, re.I):
        each.add('damage')
    if re.search(r'for the first time each turn', text, re.I) and any(
            h in ('triggered', 'delayed') and ':once-each-turn' in x
            for top in parse(src) for x, _ in walk(top) for h in [head(x)]):
        yield 'first-time'
    # (The raw file is opened only for a card that uses modes and whose comments show no bullet.)
    # Spree's modes are marked "+" (702.172b), pawprint modes "{P} —" (700.2i).
    def bulleted(t):
        return '•' in t or re.search(r'^\s*(?:;\s*)?(?:\+ |(?:\{P\})+ —)', t, re.M)
    if not bulleted(text) and any(has(top, 'choose-one') for top in parse(src)):
        raw = printed(src)
        if raw and not bulleted(raw):
            yield 'not-modes'
    # "this or another": as many such sentences as patterns with (is this), or patterns that restrict no type.
    both = re.findall(r'\bWhen(?:ever)? (?!you |enchanted |equipped )[^,.]*? or another [^,.]*', text)
    if both:
        pats = [x[1] for top in parse(src) for x, _ in walk(top) if head(x) == 'triggered' and len(x) > 1]
        named = [p for p in pats if any(y == ['is', 'this'] for y, _ in walk(p))]
        typed = [p for p in pats if p not in named and any(
            a in ('creature', 'artifact', 'enchantment', 'land', 'subtype', 'supertype', 'token') for a in atoms(p))]
        if len(named) < len(both) and typed:
            yield 'this-or-another'
    for top in parse(src):
        for x, path in walk(top):
            h = head(x)
            if h == 'play-free' and ':as-spell' not in x and not re.search(r'\bplay\b', text, re.I):
                yield 'cast-not-play'
            if h == 'affect' and any(head(y) == 'hexproof' for y in x[2:]) and x[1] != 'you' \
                    and head(x[1]) not in ('players', 'opponents') \
                    and re.search(r'\b(?:gains|has) [^.]*\bhexproof\b', text):
                yield 'rule-not-ability'
            if h == 'triggered' and len(x) > 1 and head(x[1]) == 'dealt-damage' and ':source' in x[1] \
                    and not any(o in x[1] for o in (':to-player', ':to-object')):
                yield 'damage-per-event'
            if h == 'card' and len(x) > 1 and ' // ' in flat(x[1]) and not any(head(y) == 'half' for y in x):
                yield 'both-names'
            if h == 'target' and ':any-number' in x and option(x, ':min') not in (None, '0') \
                    and re.search(r'\bany number of\b', text, re.I):
                yield 'any-number-min'
            if h == 'for-each' and len(x) > 3 \
                    and all(isinstance(b, list) and (head(b) or '').startswith('create-') for b in x[3:]) \
                    and not any(head(p) in ('together', 'each-player') for p in path):
                yield 'create-apart'
            if h == 'for-each' and any(head(y) == 'damage' and any(has(z, 'share') for z in y[1:])
                                       for b in x[3:] for y, _ in walk(b)) \
                    and not any(head(p) == 'together' for p in path):
                yield 'divided-apart'
            if h == 'delayed' and any(
                head(y) == 'new-object' and y[1:] != bound(x)
                for z in x[2:] for y, _ in walk(z)):
                yield 'delayed-new-object'
            if h == 'sacrifice' and len(x) == 2 and isinstance(x[1], str) and x[1] != 'this' \
                    and any(head(p) == 'delayed' for p in path):
                yield 'delayed-sacrifice'
            if h == 'effect' and x[1] != ':end-of-turn' and any(has(y, 'new-object') for y in x[2:]):
                yield 'delayed-new-object'
            if h in ('triggered', 'delayed') and len(x) > 2:
                name = bound(x)
                if name and any(head(y) in ('move', 'exile', 'exile-linked', 'put-counters', 'play-free', 'cast-paying')
                                and y[1:2] == name for z in x[2:] for y, _ in walk(z)):
                    yield 'dead-binding'
            if h == 'add-mana':
                only = option(x, ':only')
                if only is not None and only_cast and not needs_spell(only):
                    yield 'only-spell'
                if ':times' in x and has(x, 'one-of') and re.search(r'any combination of', text, re.I):
                    yield 'times-one-color'
            if h == 'choose' and ':up-to' not in x and ':hidden' in x:
                if any(head(y) == 'cards-in' and 'library' in y and len(y) > 3 for y, _ in walk(x)):
                    yield 'forced-find'
            if h == 'defending-player' and len(x) == 1:
                trig = next((p for p in reversed(path) if head(p) == 'triggered'), None)
                pat = next((y for y, _ in walk(trig[1]) if head(y) == 'attacks'), None) if trig else None
                if pat is not None and (head(pat[2] if len(pat) > 2 else None) == 'or' or 'enchanted' in atoms(pat)):
                    yield 'bare-defender'
            # Among the statements of one body: `(discard d)` or `(as NAME (discard d))`, then a read of d.
            for i, s in enumerate(x):
                s = s[2] if head(s) == 'as' and len(s) == 3 and s[1] != flat(s[2][1:2]) else s
                if head(s) == 'discard' and len(s) == 2 and isinstance(s[1], str) \
                        and any(reads(y, s[1]) for y in x[i + 1:]):
                    yield 'discarded-read'
            for i, s in enumerate(x):
                if head(s) == 'as' and len(s) == 3 and head(s[2]) == 'sacrifice' and s[1] != flat(s[2][1:2]) \
                        and any(reads(y, s[1]) for y in x[i + 1:]):
                    yield 'sacrificed-read'
            if h == 'triggered' and any(
                    head(y) == 'holds' and y[1:2] == ['this']
                    and any(a in ('tapped', 'untapped', 'attacking', 'blocking', 'token', 'suspected', 'designated')
                            for a in atoms(y))
                    for y, _ in walk(option(x, ':if') or [])):
                yield 'status-in-if'
            if h == 'set-types' and {'artifact', 'creature'} <= set(x) \
                    and re.search(r'\bbecomes? an? [^.]*\bartifact creature', text) \
                    and not re.search(r'loses all other[^.]* card types', text):
                yield 'artifact-creature'
            if h == 'affect' and any(head(y) == 'set-base-pt' for y in x[2:]) \
                    and any(head(p) == 'as-enters' for p in path):
                yield 'enters-pt-copiable'
            for i, s in enumerate(x):
                if is_so and head(s) == 'as' and len(s) == 3 and head(s[2]) == 'move' \
                        and option(s[2], ':to') == 'battlefield' and ':is' not in s[2] \
                        and any(head(y) == 'effect' and y[1] == ':forever'
                                and any(head(r) == 'affect' and r[1] == s[1] for r in y[2:]) for y in x[i + 1:]):
                    yield 'is-applied-after'
            if h == 'for-each' and head(x[2] if len(x) > 2 else None) in ('opponents', 'players'):
                body = x[3] if len(x) == 4 else None
                if head(body) == 'if' and len(body) == 3:
                    body = body[2]
                if body is not None and head(body) in each and not any(head(p) in ('together', 'each-player') for p in path):
                    yield 'one-at-a-time'


def main():
    files = sys.argv[1:] or sorted(glob.glob(os.path.join(ROOT, 'cards/oracle/*.card')))
    n = 0
    for f in files:
        src = open(f, encoding='utf-8').read()
        allowed = set(re.findall(r';\s*lint: (\S+) \S', src))
        for rule in sorted(set(findings(src)) - allowed):
            n += 1
            print(f'{rule}: {os.path.relpath(f, ROOT)}')
    if n:
        print(f'{n} findings (scripts/card-lint.py explains the rules)')
    return 1 if n else 0


if __name__ == '__main__':
    sys.exit(main())
