#!/usr/bin/env python3
"""Translate XMage card tests (Mage.Tests, MIT license) into scenario S-expressions for `tcg xmage`.

XMage's tests are written from real games by its community: set up a board, script casts,
attacks and choices by turn and step, stop, assert. They are an outside oracle for this engine
(docs/archive/opinions/engine-and-calibration.md, review §4). This script reads the Java test methods of
two-player test classes (CardTestPlayerBase) and writes one form per test method:

  (test "File.java::method"
    (player A (hand "Card" ...) (battlefield ...) (graveyard ...) (exile ...) (library ...)
              (no-library))
    (player B ...)
    (action TURN STEP A cast "Card" ("Target" ...))
    (action TURN STEP A land "Card")
    (action TURN STEP A attack "Card" B)
    (action TURN STEP B block "Blocker" "Attacker")
    (choice A "yes" | "no" | "Name")
    (target A "Name")
    (stop TURN STEP)
    (assert life B 17) (assert permanents A "Card" 1) (assert graveyard A "Card" 1)
    (assert hand A 2) (assert exile "Card" 1) (assert pt A "Card" 3 3) (assert monarch A)
    (unsupported "why"))

A method using anything else is written with its `(unsupported …)` reasons, so the runner can
count it instead of guessing. Input: target/xmage/repo (a sparse clone of magefree/mage with
Mage.Tests/src/test/java/org/mage/test/cards). Output: target/xmage/tests.sx.

Usage: scripts/xmage-import.py [REPO] [OUT]
"""
import os
import re
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')
REPO = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, 'target/xmage/repo')
OUT = sys.argv[2] if len(sys.argv) > 2 else os.path.join(ROOT, 'target/xmage/tests.sx')

STEPS = {
    'UNTAP': 'untap', 'UPKEEP': 'upkeep', 'DRAW': 'draw', 'PRECOMBAT_MAIN': 'precombat-main',
    'BEGIN_COMBAT': 'beginning-of-combat', 'DECLARE_ATTACKERS': 'declare-attackers',
    'DECLARE_BLOCKERS': 'declare-blockers', 'FIRST_COMBAT_DAMAGE': 'combat-damage',
    'COMBAT_DAMAGE': 'combat-damage', 'END_COMBAT': 'end-of-combat',
    'POSTCOMBAT_MAIN': 'postcombat-main', 'END_TURN': 'end', 'CLEANUP': 'cleanup',
}
ZONES = {'HAND': 'hand', 'BATTLEFIELD': 'battlefield', 'GRAVEYARD': 'graveyard', 'EXILED': 'exile',
         'LIBRARY': 'library'}


CHECKS = {'checkPermanentCount', 'checkExileCount', 'checkGraveyardCount', 'checkHandCardCount',
          'checkHandCount', 'checkPT', 'checkLife', 'checkStackSize', 'checkPermanentCounters',
          'checkAbility', 'checkMonarch'}


def q(s):
    return '"' + s.replace('\\', '\\\\').replace('"', '\\"') + '"'


def split_args(s):
    """Top-level comma split of a Java argument list."""
    out, depth, cur, instr = [], 0, '', False
    i = 0
    while i < len(s):
        c = s[i]
        if instr:
            cur += c
            if c == '\\':
                cur += s[i + 1]
                i += 1
            elif c == '"':
                instr = False
        elif c == '"':
            instr = True
            cur += c
        elif c in '([{':
            depth += 1
            cur += c
        elif c in ')]}':
            depth -= 1
            cur += c
        elif c == ',' and depth == 0:
            out.append(cur.strip())
            cur = ''
        else:
            cur += c
        i += 1
    if cur.strip():
        out.append(cur.strip())
    return out


def statements(body):
    """Top-level statements of a method body (strings and nesting respected)."""
    out, depth, cur, instr = [], 0, '', False
    body = re.sub(r'//[^\n]*', '', body)
    body = re.sub(r'/\*.*?\*/', '', body, flags=re.S)
    i = 0
    while i < len(body):
        c = body[i]
        if instr:
            cur += c
            if c == '\\':
                cur += body[i + 1]
                i += 1
            elif c == '"':
                instr = False
        elif c == '"':
            instr = True
            cur += c
        elif c in '({[':
            depth += 1
            cur += c
        elif c in ')}]':
            depth -= 1
            cur += c
            if c == '}' and depth == 0 and cur.strip():
                out.append(cur.strip())
                cur = ''
        elif c == ';' and depth == 0:
            out.append(cur.strip())
            cur = ''
        else:
            cur += c
        i += 1
    if cur.strip():
        out.append(cur.strip())
    return [s for s in out if s]


def translate(method, body, consts):
    why = []
    players = {'A': {'hand': [], 'battlefield': [], 'graveyard': [], 'exile': [], 'library': [],
                     'no-library': False},
               'B': {'hand': [], 'battlefield': [], 'graveyard': [], 'exile': [], 'library': [],
                     'no-library': False}}
    forms = []
    stop = '(stop 2 untap)'
    executes = 0

    def string(a):
        a = a.strip()
        if a.startswith('"') and a.endswith('"'):
            return bytes(a[1:-1], 'utf-8').decode('unicode_escape')
        if a in consts:
            return consts[a]
        # "Cast " + NAME: literals and string constants joined by +.
        parts = re.findall(r'\s*("(?:[^"\\]|\\.)*"|\w+)\s*(\+|$)', a)
        if len(parts) > 1 and ''.join(x + y for x, y in parts).replace(' ', '') == a.replace(' ', ''):
            return ''.join(string(x) for x, _ in parts)
        raise ValueError(a)

    def number(a):
        a = a.strip()
        if not re.fullmatch(r'[\d\s+*()-]+', a):
            raise ValueError(a)
        return int(eval(a, {'__builtins__': {}}))

    def player(a):
        m = re.fullmatch(r'player([AB])', a.strip())
        if not m:
            raise ValueError(a)
        return m.group(1)

    def target(a):
        a = a.strip()
        m = re.fullmatch(r'player([AB])', a)
        if m:
            return [['player', m.group(1)]]
        if a == 'TestPlayer.TARGET_SKIP':
            return [['skip']]
        s = string(a)
        # Object qualifiers ("Name[only copy]", "Name[no copy]") aren't supported by the runner.
        if '[' in s:
            raise ValueError('target qualifier ' + s[:30])
        out = []
        for t in s.split('^'):
            t = t.strip()
            m = re.fullmatch(r'(?:targetPlayer=)?Player([AB])', t)
            if m:
                out.append(['player', m.group(1)])
            elif '=' in t or t.startswith('@'):
                raise ValueError(t)
            else:
                out.append(['card', t])
        return out

    def tsx(ts):
        return ' '.join('(skip)' if t[0] == 'skip' else f'(player {t[1]})' if t[0] == 'player' else q(t[1]) for t in ts)

    for st in statements(body):
        # Who is the monarch (726): Assert.assertTrue(…, currentGame.getMonarchId().equals(playerA.getId()))
        # or Assert.assertEquals(…, playerA.getId(), currentGame.getMonarchId()).
        mon = (re.fullmatch(r'Assert\.assertTrue\(\s*(?:"[^"]*"\s*,\s*)?currentGame\.getMonarchId\(\)'
                            r'\.equals\(\s*player([AB])\.getId\(\)\s*\)\s*\)', st, re.S)
               or re.fullmatch(r'Assert\.assertEquals\(\s*(?:"[^"]*"\s*,\s*)?player([AB])\.getId\(\)\s*,'
                               r'\s*currentGame\.getMonarchId\(\)\s*\)', st, re.S))
        if mon:
            forms.append(f'(assert monarch {mon.group(1)})')
            continue
        m = re.fullmatch(r'(\w+)\s*\((.*)\)', st, re.S)
        if not m:
            why.append('statement: ' + st[:60])
            continue
        fn, args = m.group(1), split_args(m.group(2))
        try:
            if fn == 'execute':
                executes += 1
                if executes > 1:
                    why.append('execute: more than one (checkpoints)')
                continue
            if fn in ('setStrictChooseMode', 'assertAllCommandsUsed', 'skipInitShuffling'):
                continue
            if fn == 'waitStackResolved':
                turn, step = int(args[0]), STEPS[re.fullmatch(r'PhaseStep\.(\w+)', args[1]).group(1)]
                # Without a player, every player's next action waits for the stack; a final true
                # (skipOneStackObjectOnly) waits for only the top object to resolve.
                rest = args[2:]
                one = bool(rest) and rest[-1].strip() == 'true'
                if rest and rest[-1].strip() in ('true', 'false'):
                    rest = rest[:-1]
                for p in ([player(rest[0])] if rest else ['A', 'B']):
                    forms.append(f'(action {turn} {step} {p} {"wait-one" if one else "wait"})')
                continue
            if fn == 'assertCounterCount':
                # (player?, card, CounterType.X | "name", n)
                a = args[1:] if re.fullmatch(r'player[AB]', args[0]) else args
                if len(a) != 3:
                    raise ValueError('assertCounterCount form')
                kind = re.fullmatch(r'CounterType\.(\w+)', a[1])
                k = kind.group(1).lower().replace('_', '-') if kind else string(a[1])
                k = {'p1p1': '+1/+1', 'm1m1': '-1/-1'}.get(k, k)
                forms.append(f'(assert counters {q(string(a[0]))} {q(k)} {number(a[2])})')
                continue
            if fn == 'addCard':
                z = re.fullmatch(r'Zone\.(\w+)', args[0])
                if not z or z.group(1) not in ZONES:
                    raise ValueError(args[0])
                p = player(args[1])
                n = string(args[2])
                # A count may be arithmetic ("2 + 1") or a constant; a fifth argument is "tapped"
                # (only false is supported: setups place permanents untapped).
                count = int(number(args[3])) if len(args) > 3 else 1
                if len(args) > 5 or (len(args) == 5 and args[4].strip() != 'false'):
                    raise ValueError('addCard options')
                players[p][ZONES[z.group(1)]].extend([n] * count)
            elif fn == 'removeAllCardsFromLibrary':
                players[player(args[0])]['no-library'] = True
            elif fn == 'removeAllCardsFromHand':
                continue
            elif fn in ('castSpell', 'playLand'):
                turn, step = int(args[0]), STEPS[re.fullmatch(r'PhaseStep\.(\w+)', args[1]).group(1)]
                p = player(args[2])
                n = string(args[3])
                rest = args[4:]
                if fn == 'playLand':
                    if rest:
                        raise ValueError('playLand options')
                    forms.append(f'(action {turn} {step} {p} land {q(n)})')
                    continue
                # castSpell(…, card[, target][, waitStackResolved | spellOnStack]): the target
                # (several joined by ^); a boolean waits for the stack to resolve after it; a
                # second string casts it only while that spell is on the stack.
                ts, wait, on_stack = [], False, None
                if rest and rest[0] not in ('true', 'false'):
                    ts = target(rest[0])
                    rest = rest[1:]
                if rest and rest[0] in ('true', 'false'):
                    wait = rest[0] == 'true'
                    rest = rest[1:]
                elif rest and rest[0].startswith('"'):
                    on_stack = string(rest[0])
                    rest = rest[1:]
                if rest:
                    raise ValueError('cast option ' + rest[0][:30])
                extra = f' (on-stack {q(on_stack)})' if on_stack else ''
                forms.append(f'(action {turn} {step} {p} cast {q(n)} ({tsx(ts)}){extra})')
                if wait:
                    forms.append(f'(action {turn} {step} {p} wait)')
            elif fn in ('activateAbility', 'activateManaAbility'):
                # activateAbility(turn, step, player, "ability text prefix"[, target][, wait]):
                # XMage finds the ability by the start of its rules text.
                turn, step = int(args[0]), STEPS[re.fullmatch(r'PhaseStep\.(\w+)', args[1]).group(1)]
                p = player(args[2])
                text = string(args[3])
                rest = args[4:]
                ts, wait = [], False
                if rest and rest[0] not in ('true', 'false'):
                    ts = target(rest[0])
                    rest = rest[1:]
                if rest and rest[0] in ('true', 'false'):
                    wait = rest[0] == 'true'
                    rest = rest[1:]
                if rest:
                    raise ValueError('activate option ' + rest[0][:30])
                forms.append(f'(action {turn} {step} {p} activate {q(text)} ({tsx(ts)}))')
                if wait:
                    forms.append(f'(action {turn} {step} {p} wait)')
            elif fn == 'attack':
                turn, p, n = int(args[0]), player(args[1]), string(args[2])
                d = 'B' if p == 'A' else 'A'
                if len(args) > 3:
                    t = target(args[3])
                    if len(t) != 1 or t[0][0] != 'player':
                        raise ValueError('attack a planeswalker')
                    d = t[0][1]
                forms.append(f'(action {turn} declare-attackers {p} attack {q(n)} {d})')
            elif fn == 'block':
                turn, p, b, a = int(args[0]), player(args[1]), string(args[2]), string(args[3])
                forms.append(f'(action {turn} declare-blockers {p} block {q(b)} {q(a)})')
            elif fn == 'setChoice':
                p = player(args[0])
                v = args[1]
                if v in ('true', 'false'):
                    forms.append(f'(choice {p} {"yes" if v == "true" else "no"})')
                else:
                    c = string(v)
                    # Choices by object qualifier ("Name[only copy]") or by ability text (the
                    # order of triggers) aren't supported by the runner yet.
                    if '[' in c or re.match(r'(When|Whenever|At) ', c):
                        raise ValueError('choice form ' + c[:30])
                    forms.append(f'(choice {p} {q(c)})')
            elif fn == 'addTarget':
                p = player(args[0])
                if len(args) != 2:
                    raise ValueError('addTarget options')
                ts = target(args[1])
                forms.append(f'(target {p} {tsx(ts)})')
            elif fn == 'setStopAt':
                stop = f'(stop {int(args[0])} {STEPS[re.fullmatch(r"PhaseStep.(\w+)", args[1]).group(1)]})'
            elif fn == 'assertLife':
                forms.append(f'(assert life {player(args[0])} {number(args[1])})')
            elif fn == 'assertPermanentCount':
                if len(args) == 3:
                    forms.append(f'(assert permanents {player(args[0])} {q(string(args[1]))} {number(args[2])})')
                else:
                    forms.append(f'(assert permanents {player(args[0])} - {number(args[1])})')
            elif fn == 'assertGraveyardCount':
                if len(args) == 3:
                    forms.append(f'(assert graveyard {player(args[0])} {q(string(args[1]))} {number(args[2])})')
                else:
                    forms.append(f'(assert graveyard {player(args[0])} - {number(args[1])})')
            elif fn == 'assertHandCount':
                if len(args) == 3:
                    forms.append(f'(assert hand {player(args[0])} {q(string(args[1]))} {number(args[2])})')
                else:
                    forms.append(f'(assert hand {player(args[0])} - {number(args[1])})')
            elif fn == 'assertExileCount':
                if len(args) == 2 and re.fullmatch(r'player[A-D]', args[0].strip()):
                    forms.append(f'(assert exile {player(args[0])} - {number(args[1])})')
                elif len(args) == 2:
                    forms.append(f'(assert exile - {q(string(args[0]))} {number(args[1])})')
                elif len(args) == 3:
                    forms.append(f'(assert exile {player(args[0])} {q(string(args[1]))} {number(args[2])})')
                else:
                    raise ValueError('assertExileCount form')
            elif fn == 'assertPowerToughness':
                if len(args) != 4:
                    raise ValueError('assertPowerToughness form')
                forms.append(f'(assert pt {player(args[0])} {q(string(args[1]))} {number(args[2])} {number(args[3])})')
            elif fn == 'assertAbility':
                m2 = re.fullmatch(r'(?:new\s+)?(\w+)Ability(?:\.getInstance\(\)|\(\))', args[2].strip())
                if not m2 or len(args) != 4 or args[3] not in ('true', 'false'):
                    raise ValueError('assertAbility form')
                kw = re.sub(r'(?<!^)([A-Z])', r'-\1', m2.group(1)).lower()
                forms.append(f'(assert has {player(args[0])} {q(string(args[1]))} {q(kw)} {"yes" if args[3] == "true" else "no"})')
            elif fn == 'assertType':
                t = re.fullmatch(r'CardType\.(\w+)', args[1].strip())
                if not t:
                    raise ValueError('assertType form')
                if args[2] in ('true', 'false'):
                    forms.append(f'(assert type {q(string(args[0]))} {q(t.group(1).lower())} {"yes" if args[2] == "true" else "no"})')
                else:
                    st = re.fullmatch(r'SubType\.(\w+)', args[2].strip())
                    if not st:
                        raise ValueError('assertType subtype')
                    forms.append(f'(assert type {q(string(args[0]))} {q(t.group(1).lower())} yes)')
                    forms.append(f'(assert subtype {q(string(args[0]))} {q(st.group(1).lower().replace("_", "-"))} yes)')
            elif fn == 'assertTappedCount':
                forms.append(f'(assert tapped-count {q(string(args[0]))} {"yes" if args[1] == "true" else "no"} {number(args[2])})')
            elif fn == 'assertLibraryCount':
                if len(args) == 2:
                    forms.append(f'(assert library {player(args[0])} {number(args[1])})')
                else:
                    raise ValueError('assertLibraryCount by name')
            elif fn == 'assertDamageReceived':
                forms.append(f'(assert damage {player(args[0])} {q(string(args[1]))} {number(args[2])})')
            elif fn == 'setModeChoice':
                forms.append(f'(choice {player(args[0])} {q("mode=" + string(args[1]))})')
            elif fn == 'checkAutomaton' and 'Blitz Automaton' in str(consts.values()):
                # PrototypeTest's helper: N Blitz Automatons, each prototyped (3/2, mana value 3,
                # red) or not (6/4, 7, colorless), with haste.
                proto = args[0] == 'true'
                count = number(args[1]) if len(args) > 1 else 1
                forms.append(f'(assert permanents A "Blitz Automaton" {count})')
                if int(count) > 0:
                    p, t, mv = (3, 2, 3) if proto else (6, 4, 7)
                    forms.append(f'(assert pt A "Blitz Automaton" {p} {t})')
                    forms.append(f'(assert mv "Blitz Automaton" {mv})')
                    forms.append('(assert has A "Blitz Automaton" "haste" yes)')
            elif fn in CHECKS:
                # Mid-game checks: (checkName, turn, step, player, …): an assertion evaluated when
                # that player gets priority at that turn and step.
                turn, step = int(number(args[1])), STEPS[re.fullmatch(r'PhaseStep\.(\w+)', args[2]).group(1)]
                who, a = player(args[3]), args[4:]
                if fn == 'checkPermanentCount':
                    if len(a) == 3:
                        who2, a = player(a[0]), a[1:]
                    else:
                        who2 = who
                    body = f'(assert permanents {who2} {q(string(a[0]))} {number(a[1])})'
                elif fn == 'checkExileCount':
                    body = f'(assert exile - {q(string(a[0]))} {number(a[1])})'
                elif fn == 'checkGraveyardCount':
                    body = f'(assert graveyard {who} {q(string(a[0]))} {number(a[1])})'
                elif fn == 'checkHandCardCount':
                    body = f'(assert hand {who} {q(string(a[0]))} {number(a[1])})'
                elif fn == 'checkHandCount':
                    body = f'(assert hand {who} - {number(a[0])})'
                elif fn == 'checkPT':
                    body = f'(assert pt {who} {q(string(a[0]))} {number(a[1])} {number(a[2])})'
                elif fn == 'checkLife':
                    body = f'(assert life {who} {number(a[0])})'
                elif fn == 'checkMonarch':
                    body = f'(assert monarch {"none" if a[0].strip() == "null" else player(a[0])})'
                elif fn == 'checkStackSize':
                    body = f'(assert stack {number(a[0])})'
                elif fn == 'checkPermanentCounters':
                    kind = re.fullmatch(r'CounterType\.(\w+)', a[1])
                    if not kind:
                        raise ValueError('counter kind')
                    k = kind.group(1).lower().replace('_', '-')
                    k = {'p1p1': '+1/+1', 'm1m1': '-1/-1'}.get(k, k)
                    body = f'(assert counters {q(string(a[0]))} {q(k)} {number(a[2])})'
                elif fn == 'checkAbility':
                    m2 = re.fullmatch(r'(\w+)Ability\.class', a[1].strip())
                    if not m2 or a[2] not in ('true', 'false'):
                        raise ValueError('checkAbility form')
                    kw = re.sub(r'(?<!^)([A-Z])', r'-\1', m2.group(1)).lower()
                    body = f'(assert has {who} {q(string(a[0]))} {q(kw)} {"yes" if a[2] == "true" else "no"})'
                forms.append(f'(check {turn} {step} {who} {body})')
            elif fn in ('assertSubtype', 'assertNotSubtype'):
                st = re.fullmatch(r'SubType\.(\w+)', args[1].strip())
                if not st:
                    raise ValueError('subtype form')
                yes = 'yes' if fn == 'assertSubtype' else 'no'
                forms.append(f'(assert subtype {q(string(args[0]))} {q(st.group(1).lower().replace("_", "-"))} {yes})')
            elif fn == 'checkPlayableAbility':
                turn, step = int(args[1]), STEPS[re.fullmatch(r'PhaseStep\.(\w+)', args[2]).group(1)]
                forms.append(f'(action {turn} {step} {player(args[3])} check {q(string(args[4]))} {"yes" if args[5] == "true" else "no"})')
            elif fn == 'assertTapped':
                forms.append(f'(assert tapped - {q(string(args[0]))} {"yes" if args[1] == "true" else "no"})')
            else:
                why.append('call: ' + fn)
        except (ValueError, KeyError, IndexError, AttributeError) as e:
            why.append(f'{fn}: {str(e)[:50]}')
    lines = [f'(test {q(method)}']
    for p in 'AB':
        d = players[p]
        parts = [f'({z} {" ".join(q(n) for n in d[z])})' for z in ('hand', 'battlefield', 'graveyard', 'exile', 'library') if d[z]]
        if d['no-library']:
            parts.append('(no-library)')
        lines.append(f'  (player {p} {" ".join(parts)})')
    lines.extend('  ' + f for f in forms)
    lines.append('  ' + stop)
    lines.extend(f'  (unsupported {q(w)})' for w in why)
    return '\n'.join(lines) + ')\n'


def main():
    base = os.path.join(REPO, 'Mage.Tests/src/test/java/org/mage/test/cards')
    out, n, skipped = [], 0, 0
    for d, _, fs in sorted(os.walk(base)):
        for f in sorted(fs):
            if not f.endswith('.java'):
                continue
            src = open(os.path.join(d, f), encoding='utf-8', errors='replace').read()
            if not re.search(r'extends\s+CardTestPlayerBase\b', src):
                skipped += 1
                continue
            consts = dict(re.findall(r'(?:static\s+)?final\s+String\s+(\w+)\s*=\s*"([^"]+)"\s*;', src))
            # Constants joined from others (NAME = a + b + "c"), resolved in order.
            for k, v in re.findall(r'(?:static\s+)?final\s+String\s+(\w+)\s*=\s*([^;"]*\+[^;]*);', src):
                parts = [x.strip() for x in v.split('+')]
                if all(x in consts or re.fullmatch(r'"[^"]*"', x) for x in parts):
                    consts[k] = ''.join(consts[x] if x in consts else x[1:-1] for x in parts)
            # A shared setup (@Before) runs before each test: its statements come first.
            before = ''
            b = re.search(r'@Before\s+public void \w+\s*\(\s*\)\s*(?:throws [\w, ]+)?\{(.*?)\n    \}', src, re.S)
            if b:
                before = b.group(1) + '\n'
            for m in re.finditer(r'@Test\s+public void (\w+)\s*\(\s*\)\s*(?:throws [\w, ]+)?\{(.*?)\n    \}', src, re.S):
                out.append(translate(f'{os.path.relpath(os.path.join(d, f), base)}::{m.group(1)}', before + m.group(2), consts))
                n += 1
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, 'w', encoding='utf-8') as w:
        w.write('; Translated from XMage (github.com/magefree/mage, MIT License, Copyright (c) 2010\n')
        w.write('; betasteward@gmail.com) by scripts/xmage-import.py. Not checked in.\n')
        w.writelines(out)
    print(f'{n} test methods written to {OUT}; {skipped} files skipped (not two-player CardTestPlayerBase)')


if __name__ == '__main__':
    main()
