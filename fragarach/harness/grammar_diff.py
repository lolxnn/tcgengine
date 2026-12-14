"""Which sentences can a grammar change affect? Used by measure.py when PARSE=changed (bin/gates run).

GF's canonical grammar (bin/build-grammar writes it to build/gf/canonical/) gives each function's rule with every
helper expanded. Two versions are compared rule by rule:

- changed: functions whose rule or type differs, and those added or removed;
- word sets: each way a changed rule can be written, as the set of words it then writes together.

A parse that differs between the two grammars must use a changed function. If the function writes words, the sentence
contains one of them. If it writes none (a wrapper), the parse also uses a function that takes its category, and so on up
until a function writes words: those words are added. If a chain reaches the start category with no word, every
sentence must be parsed again (`everything`).

So the sentences to parse again are: those that did not parse, those whose old tree uses a changed function, and those
that contain a word of `words`. run.sh parses everything; this only shortens the loop of a step.
"""
import re
from pathlib import Path

BLOCK = re.compile(r"^(?:lin | {4})([A-Za-z_]\w*)((?: \w+)*) =(.*)$")
FUN = re.compile(r"^\s*(?:fun\s+)?([A-Za-z_]\w*) : ([^;]+);", re.M)
WORD = re.compile(r'"((?:[^"\\]|\\.)*)"')


def rules(concrete: Path):
    """function name -> its rule as text"""
    out, name, body, on = {}, None, [], False
    for line in concrete.read_text(encoding="utf-8").splitlines():
        if line.startswith("lin "):
            on = True
        if not on:
            continue
        m = BLOCK.match(line)
        if m:
            if name:
                out[name] = "\n".join(body)
            name, body = m.group(1), [line]
        elif name:
            body.append(line)
    if name:
        out[name] = "\n".join(body)
    return out


def types(abstract: Path):
    """function name -> (argument categories, result category)"""
    out = {}
    for name, t in FUN.findall(abstract.read_text(encoding="utf-8")):
        parts = [p.strip() for p in t.split("->")]
        out[name] = (parts[:-1], parts[-1])
    return out


TOKEN = re.compile(r'"(?:[^"\\]|\\.)*"|=>|\+\+|[{}()\[\];=!|+,]|[^\s{}()\[\];=!|+,"]+')
CAP = 48  # alternatives kept per rule; past it they are merged into the words common to all, which is weaker and so safe


def _or(a, b):
    if a is None:
        return b
    if b is None:
        return a
    return _cap(a | b)


def _and(a, b):
    a = a if a is not None else {frozenset()}
    b = b if b is not None else {frozenset()}
    return _cap({x | y for x in a for y in b})


def _cap(alts):
    alts = set(alts)
    if len(alts) > CAP:
        return {frozenset.intersection(*alts)}
    return alts


def string_fields(concrete: Path):
    """category -> the fields of its record that hold strings (the others are parameters, which write no word)"""
    text = concrete.read_text(encoding="utf-8")
    text = text[text.index("lincat "):text.index("\nlin ")]
    out = {}
    for name, body in re.findall(r"(?:lincat |\n {7})([A-Za-z_]\w*) =\s*(\{.*?\}|[^;{]*);", text, re.S):
        if body.startswith("{"):
            out[name] = {lab for lab, ty in re.findall(r"(\w+) : ([^;}]*)", body) if "Str" in ty}
        else:
            out[name] = None  # a string, or a table of strings: no fields
    return out


class _Rule:
    """The words a rule can write, as alternatives, each the set of words all written together. None: no string (a
    parameter). An empty alternative: the rule can write nothing of its own."""

    def __init__(self, text, fields=None):
        self.t, self.i, self.fields, self.top = TOKEN.findall(text), 0, fields, True

    def peek(self):
        return self.t[self.i] if self.i < len(self.t) else None

    def take(self, want=None):
        tok = self.peek()
        if tok is None or (want is not None and tok != want):
            raise ValueError(f"expected {want}, found {tok}")
        self.i += 1
        return tok

    def expr(self):
        v = self.cat()
        while self.peek() == "|":
            self.take()
            v = _or(v, self.cat())
        return v

    def cat(self):
        v = self.sel()
        while self.peek() in ("++", "+"):
            self.take()
            v = _and(v, self.sel())
        return v

    def sel(self):
        v = self.atom()
        while self.peek() == "!":
            self.take()
            self.atom()  # the selector is a parameter
        return v

    def skip_pattern(self):
        depth = 0
        while not (depth == 0 and self.peek() == "=>"):
            tok = self.take()
            depth += tok in "({[" and len(tok) == 1
            depth -= tok in ")}]" and len(tok) == 1

    def cases(self, patterns=True):
        v = None
        self.take("{")
        while self.peek() != "}":
            self.skip_pattern()
            self.take("=>")
            v = _or(v, self.expr())
            if self.peek() == ";":
                self.take()
        self.take("}")
        return v

    def atom(self):
        tok = self.take()
        if tok != "{":
            self.top = False
        if tok.startswith('"'):
            words = frozenset(tok[1:-1].split())
            return {words}
        if tok == "(":
            v = self.expr()
            self.take(")")
            return v
        if tok == "[":
            self.take("]")
            return {frozenset()}
        if tok in ("table", "pre"):
            return self.cases()
        if tok == "variants":
            self.take("{")
            v = None
            while self.peek() != "}":
                v = _or(v, self.expr())
                if self.peek() == ";":
                    self.take()
            self.take("}")
            return v if v is not None else {frozenset()}
        if tok == "{":
            v, top, self.top = None, self.top, False
            while self.peek() != "}":
                label = self.take()
                self.take("=")
                w = self.expr()
                if not (top and self.fields is not None and label not in self.fields):  # a parameter field
                    v = _or(v, w)
                if self.peek() == ";":
                    self.take()
            self.take("}")
            return v
        # names: an argument's field ("Kind_0.s") writes the argument's words, not the rule's own; a parameter writes none
        arg = "." in tok
        while self.peek() and re.fullmatch(r"[A-Za-z_][\w'.]*", self.peek()):
            arg |= "." in self.take()
        return {frozenset()} if arg else None


def alternatives(rule: str, fields=None):
    """The word sets a rule can write (see _Rule). If the rule cannot be read, every word of it alone: weaker, so safe."""
    body = rule.split("=", 1)[1] if "=" in rule else ""
    try:
        r = _Rule(body.rstrip().rstrip(";"), fields)
        v = r.expr()
        if r.peek() is not None:
            raise ValueError("left over: " + str(r.peek()))
        return v if v is not None else {frozenset()}
    except (ValueError, IndexError):
        ws = {w for lit in WORD.findall(rule) for w in lit.split()}
        return {frozenset([w]) for w in ws} | ({frozenset()} if not ws else set())


def compare(old: Path, new: Path, start="Unit"):
    """(changed functions, word sets, everything): `old` and `new` are canonical/ folders. A sentence that contains every
    word of one of the word sets may parse differently; so may one whose old tree uses a changed function."""
    ro, rn = rules(old / "OracleEng.gf"), rules(new / "OracleEng.gf")
    to, tn = types(old / "Oracle.gf"), types(new / "Oracle.gf")
    changed = {f for f in set(ro) | set(rn) | set(to) | set(tn) if ro.get(f) != rn.get(f) or to.get(f) != tn.get(f)}
    takers = {}  # category -> functions that take it, in either version
    for ts in (to, tn):
        for f, (args, _) in ts.items():
            for a in args:
                takers.setdefault(a, set()).add(f)
    so, sn = string_fields(old / "OracleEng.gf"), string_fields(new / "OracleEng.gf")
    memo = {}

    def alts(f):
        if f not in memo:
            a = set()
            for rs, ts, ss in ((ro, to, so), (rn, tn, sn)):
                if f in rs:
                    a |= alternatives(rs[f], ss.get(ts.get(f, ((), ""))[1]))
            memo[f] = a or {frozenset()}
        return memo[f]

    sets, everything = set(), False
    for f in changed:
        todo, seen = [f], set()
        while todo and not everything:
            g = todo.pop()
            if g in seen:
                continue
            seen.add(g)
            a = alts(g)
            sets |= {x for x in a if x}
            if frozenset() in a:  # g can write nothing of its own: what takes its category writes the words
                result = (tn.get(g) or to.get(g) or ((), start))[1]
                if result == start:
                    everything = True
                todo.extend(takers.get(result, ()))
        if everything:
            break
    return changed, sets, everything


if __name__ == "__main__":
    import sys
    c, w, e = compare(Path(sys.argv[1]), Path(sys.argv[2]))
    print("changed functions", len(c), sorted(c)[:40])
    print("word sets", len(w), sorted(sorted(x) for x in w)[:30])
    print("everything", e)
