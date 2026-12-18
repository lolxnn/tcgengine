#!/usr/bin/env python3
"""PreToolUse hook on Bash: CLAUDE.md's "Searching and editing" rules, enforced (for subagents too).
Also the SessionStart and SubagentStart hook: it tells Claude, and each subagent, to load the LSP tool
(deferred, so not there until asked for) first.

A command is parsed into its simple commands (pipes, `&&`, `;`, `$( )`, redirects, heredocs), and each
is checked on its program and its arguments (on a pattern's text only for the one exception below):
- the program must be on ALLOWED (or a path to a program: a project script, a built binary);
- sg, as a program or a shell function: ast-grep by its full name (the owner's decision, 2026-12-10);
- rg/grep over code (Rust, TypeScript, Python): the LSP tool or ast-grep first. Except a form's name, as
  the quoted string literal it is in the compiler, searched there (`rg -n '"move"'
  crates/tcg-lang/src/compile/`): what lang-ref.py and the card-conversion skill tell an agent to run,
  and a string literal the LSP tool can't find (the owner's decision, 2026-12-03);
- rg/grep over the card files (Oracle text included): the LSP tool (tcg-lsp) or ast-grep's card grammar;
- cat/head/tail/less/sed/awk on a source file (code, cards, docs, configuration): Read;
- sed -i, perl -i, or a redirect or tee into a source file: Edit/Write;
- an inline program (python3 -c, node -e, a heredoc or a pipe into an interpreter): a script written to
  the scratchpad with Write, then run, so the owner sees it.
rg/grep and the text tools on a pipe's output or on data (.tsv, .txt, cards/raw), and anything on logs,
task outputs, target/, /tmp and the scratchpad, are free.

A deliberate exception to a search rule or the list of programs passes with a `# why: <reason>`
comment (two words or more): the reason is then in the command the owner sees. A read, an edit or
an inline program has no exception: Read, Edit, Write and a scratchpad script always can. `python3 -I .claude/hooks/better-tools.py --selftest`
checks the examples at the end.
"""
import json
import os
import re
import sys

LSP_FIRST = """The LSP tool is deferred: load it before any code work with ToolSearch, query "select:LSP"
(once a session; again after a summary if it is gone). Then: Rust (rust-analyzer), TypeScript
(typescript-lsp: also web/src/net and the .svelte.ts stores), Python (pyright), Haskell (fragarach-hls:
fragarach/src, app, test; needs `tcg fragarach setup`). A dependency's types:
`hover` on its use in our code; for its declarations, Read the .d.ts/.d.mts (goToDefinition doesn't
reach node_modules). ast-grep for code shapes, Read and Edit/Write for files; rg for text only.
Cards (.card, .sx) have a language server too (tcg-lsp): hover (a form's shape and rule),
goToDefinition, findReferences (every use of a form), workspaceSymbol (Oracle sentences: "how is
this said?"). Card form shapes: ast-grep run --custom-languages allow --lang card -p '(FORM $X …)' (by its
full name: `sg` is refused; a counter kind like +1/+1 is written out in a pattern, $K doesn't match it).
Bash commands are checked by a hook (.claude/hooks/better-tools.py): programs on its list, no file
read or written through the shell, no inline python/node programs (Write a script to the scratchpad
and run it). An exception carries `# why: <reason>` at the end of the command."""

SEARCH_MSG = """Refused: rg/grep over code. Use the better tool:
- Rust (.rs, crates/): the LSP tool (rust-analyzer): findReferences, goToDefinition, incomingCalls,
  workspaceSymbol. Code shapes and bulk rewrites: ast-grep (skill code-search).
- TypeScript/JS (.ts, .mjs, web/src/lib, net, routes): the LSP tool (typescript-lsp), or ast-grep --lang ts.
- Python (scripts/, .py): the LSP tool (pyright), or ast-grep --lang python.
- Haskell (fragarach/src, app, test; .hs): the LSP tool (fragarach-hls), or ast-grep --lang haskell.
  fragarach's grammar (fragarach/grammar, .gf) is text: rg -g '*.gf' fragarach.
- A dependency (node_modules): `hover` where our code uses it; Read its .d.ts/.d.mts.
Not loaded yet? ToolSearch, query "select:LSP".
rg is right for text (cards/raw, rulings, docs, messages, gaps.tsv, .svelte components) and when LSP
fails: then rerun with a `# why: <reason>` comment at the end of the command, and say so in the reply."""

CARD_MSG = """Refused: rg/grep over the card files (Oracle text included: the owner's rule). The cards are code:
- How an Oracle sentence is said: the LSP tool (tcg-lsp) on any .card file, workspaceSymbol with the
  sentence's words: exact matches first, then the nearest ones marked "(near)".
- Every use of a form: findReferences on its name; its shape and rule: hover; its definition: goToDefinition.
- A shape with parts: ast-grep and the card grammar (sgconfig.yml), whole forms with any layout:
  ast-grep run --custom-languages allow --lang card -p '(dies $X (is this))' cards/oracle
- What a form means and a card that uses it: python3 -I scripts/lang-ref.py NAME.
cards/raw (the Oracle text to convert), cards/rulings and cards/gaps.tsv are text: rg is fine there.
For a real exception, rerun with a `# why: <reason>` comment at the end of the command."""

READ_MSG = """Refused: reading a file through the shell ({what}). Read it with Read (offset/limit for a
part); a search in it: rg for text, the LSP tool or ast-grep for code. Logs, task outputs, target/, /tmp
and the scratchpad are free. If the shell really is right here, rerun with `# why: <reason>`."""

WRITE_MSG = """Refused: changing a file of the repository through the shell ({what}). Use Edit or Write; a
bulk change across many places: ast-grep --rewrite; generated files: the script that writes them.
Writing to target/, /tmp or the scratchpad is free. If the shell really is right here, rerun with
`# why: <reason>`."""

INLINE_MSG = """Refused: an inline program ({what}). Write the script to the scratchpad with Write (the owner
sees it, and it can be rerun), then run it: python3 -I <scratchpad>/x.py. A tool the project keeps
belongs in scripts/. If inline really is right here, rerun with `# why: <reason>`."""

SG_MSG = """Refused: sg. Write ast-grep by its full name on every call, with no shortcut (no `sg() { … }`, no
alias): the owner reads the commands. Cards: ast-grep run --custom-languages allow --lang card -p
'(dies $X (is this))' cards/oracle. No `# why:` excuses this one."""

UNKNOWN_MSG = """Refused: `{what}` isn't on the hook's list of commands (ALLOWED in .claude/hooks/better-tools.py).
Files: Read, Edit, Write. Searches: the LSP tool, ast-grep, rg for text. A computation: a script written
to the scratchpad, then run. If `{what}` is right here, rerun with `# why: <reason>`; if the project uses
it routinely, add it to ALLOWED."""

WHY = re.compile(r"#\s*why:\s*\S+\s+\S+")

# Programs allowed as they are; the ones with rules of their own are checked below.
ALLOWED = set(
    # the project's tools and the build
    "cargo rustup rustc rustfmt git gh npm npx pnpm ast-grep tree-sitter claude samply valgrind perf "
    "hyperfine make cc gcc ld docker ssh scp rsync curl "
    # files and the system
    "ls cd pwd pushd popd mkdir rmdir cp mv rm ln touch chmod realpath readlink basename dirname mktemp "
    "stat file du df tar unzip zip gzip gunzip zstd xz sha256sum md5sum b3sum cmp diff ps pgrep pkill "
    "kill jobs wait sleep nproc free uname whoami id hostname date env export set unset source . true "
    "false exit return trap which type command hash ulimit lsof ss : break continue shift local declare "
    "mapfile readarray uptime lscpu zcat fd gdb podman podman-compose rust-analyzer rsvg-convert magick "
    "convert chromium yes "
    # text and computation on a command's output
    "echo printf read test [ [[ wc sort uniq cut tr jq column paste comm join seq bc expr shuf split "
    "base64 iconv fold rev od xxd hexdump strings "
    # checked below
    "cat head tail less more nl bat tac sed awk gawk grep egrep fgrep rg tee find xargs".split()
)
# Prefixes that run the command after them.
WRAPPERS = {"timeout", "env", "nice", "nohup", "time", "stdbuf", "xargs", "exec", "command", "builtin", "setsid",
            "taskset"}
KEYWORDS = {"if", "then", "elif", "else", "fi", "while", "until", "do", "done", "!", "{", "}", "esac"}
INTERPRETERS = {"python", "python3", "node", "perl", "ruby", "bash", "sh", "zsh", "deno", "bun", "php", "lua"}
READERS = {"cat", "head", "tail", "less", "more", "nl", "bat", "tac"}
PRINTERS = {"sed", "awk", "gawk"}
SEARCHERS = {"rg", "grep", "egrep", "fgrep"}

CODE_EXT = {"rs", "ts", "tsx", "js", "mjs", "cjs", "mts", "cts", "py", "hs"}
CODE_TYPES = {"rust", "ts", "typescript", "js", "javascript", "py", "python", "haskell"}
CARD_EXT = {"card", "sx"}
# fragarach's grammar (.gf) has no language server or ast-grep grammar: rg searches it, Edit changes it.
SOURCE_EXT = CODE_EXT | CARD_EXT | {"svelte", "md", "css", "toml", "yml", "yaml", "sh", "html", "scm", "json", "gf",
                                    "cabal"}
# fragarach's code folders (arch: fragarach.entry); its grammar/ is text.
FRAGARACH_CODE = ("fragarach", "fragarach/src", "fragarach/app", "fragarach/test", "fragarach/harness",
                  "fragarach/tracker")
ASSIGN = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*(\[[^\]]*\])?\+?=")
# A card-language form's name as a quoted string literal: `"move"`, `"cant-be-targeted-by"`.
FORM_NAME = re.compile(r'"[a-z0-9][a-z0-9-]*"')
FORMS_DIR = "crates/tcg-lang/src/compile"


# ---- parsing --------------------------------------------------------------------------------------

HEREDOC = re.compile(r"(?<!<)<<(?!<)-?[ \t]*(['\"]?)([\w.-]+)\1")


def strip_heredocs(s: str) -> str:
    """The command without its heredoc bodies (data, not commands); the `<< WORD` stays."""
    pos = 0
    while True:
        m = HEREDOC.search(s, pos)
        if not m:
            return s
        nl = s.find("\n", m.end())
        if nl < 0:
            return s
        end = re.compile(r"^[ \t]*" + re.escape(m.group(2)) + r"[ \t]*$", re.M).search(s, nl + 1)
        stop = end.end() if end else len(s)
        s = s[: nl + 1] + s[stop:].lstrip("\n")
        pos = m.end()


OPS = ["<<<", "&&", "||", ";;", ">>", "<<", ">&", "&>", "|&", "|", "&", ";", "(", "<", ">"]


def closing(s: str, i: int) -> int:
    """The index of the `)` closing the `(` at i, past quoted text and nested parentheses."""
    depth, j, n = 0, i, len(s)
    while j < n:
        c = s[j]
        if c == "\\":
            j += 2
            continue
        if c == "'":
            k = s.find("'", j + 1)
            j = n if k < 0 else k + 1
            continue
        if c == '"':
            j += 1
            while j < n and s[j] != '"':
                if s.startswith("$(", j):
                    j = closing(s, j + 1)
                j += 2 if s[j] == "\\" else 1
            j += 1
            continue
        depth += {"(": 1, ")": -1}.get(c, 0)
        if depth == 0:
            return j
        j += 1
    return n


def tokenize(s: str) -> list[tuple[str, str]]:
    """Shell words ('w', text) and operators ('op', text): quotes removed, comments dropped, a newline
    as ';', `$(`, `<(` and `>(` as '(', and a file descriptor's number dropped from its redirect."""
    toks: list[tuple[str, str]] = []
    cur: list[str] = []
    started = False
    i, n = 0, len(s)

    # For each open `(`: the word it is part of (a `$( )` is a word's text: `cards/$(x).card` is one word,
    # its substitution read as `$`, a value not known), restored at its `)`.
    saved: list[tuple[list[str], bool] | None] = []
    backtick = False

    def end() -> None:
        nonlocal cur, started
        if started:
            toks.append(("w", "".join(cur)))
        cur, started = [], False

    while i < n:
        c = s[i]
        if s.startswith("$((", i):  # arithmetic: a value, no command
            depth, j = 0, i + 1
            while j < n:
                depth += {"(": 1, ")": -1}.get(s[j], 0)
                j += 1
                if depth == 0:
                    break
            cur.append("$")
            started, i = True, j
        elif s.startswith("$(", i) or s.startswith("<(", i) or s.startswith(">(", i) or (c == "`" and not backtick):
            backtick = backtick or c == "`"
            saved.append((cur + ["$"], True))
            cur, started = [], False
            toks.append(("op", "("))
            i += 1 if c == "`" else 2
        elif c == ")" or c == "`":
            backtick = backtick and c != "`"
            end()
            toks.append(("op", ")"))
            back = saved.pop() if saved else None
            if back:
                cur, started = back
            i += 1
        elif c == "\\" and i + 1 < n:
            if s[i + 1] != "\n":
                cur.append(s[i + 1])
                started = True
            i += 2
        elif c == "'":
            j = s.find("'", i + 1)
            j = n if j < 0 else j
            cur.append(s[i + 1 : j])
            started, i = True, j + 1
        elif c == '"':
            # A `$( )` inside is a command, checked like any other: its tokens go in between, and the
            # string's text stands for its value (`$`).
            j = i + 1
            while j < n and s[j] != '"':
                if s.startswith("$(", j) and not s.startswith("$((", j):
                    k = closing(s, j + 1)
                    toks.append(("op", "("))
                    toks.extend(tokenize(s[j + 2 : k]))
                    toks.append(("op", ")"))
                    cur.append("$")
                    j = k + 1
                else:
                    cur.append(s[j + 1] if s[j] == "\\" and j + 1 < n else s[j])
                    j += 2 if s[j] == "\\" else 1
            started, i = True, j + 1
        elif c == "#" and not started:
            j = s.find("\n", i)
            i = n if j < 0 else j
        elif c == "\n":
            end()
            toks.append(("op", ";"))
            i += 1
        elif c in " \t":
            end()
            i += 1
        else:
            op = next((o for o in OPS if s.startswith(o, i)), None)
            if op is None:
                cur.append(c)
                started = True
                i += 1
                continue
            if op[0] in "<>" and started and "".join(cur).isdigit():
                cur, started = [], False
            end()
            if op == "(":
                saved.append(None)
            toks.append(("op", op))
            i += len(op)
    end()
    return toks


class Cmd:
    def __init__(self, piped: bool) -> None:
        self.words: list[str] = []
        self.writes: list[str] = []
        self.inline = False  # stdin is a heredoc or a here-string
        self.piped = piped  # stdin is a pipe


SEPS = {";", "&&", "||", "&", "|", "|&", ";;"}
REDIRS = {">", ">>", "&>", ">&", "<", "<<", "<<<"}


def commands(toks: list[tuple[str, str]]) -> list[Cmd]:
    """The simple commands. A `$( )` or `( )` inside a command doesn't end it: the outer command goes on
    after the `)` (so `echo $(date) x` is one echo and one date)."""
    out: list[Cmd] = []
    stack: list[Cmd] = []
    cur = Cmd(False)
    redir = None
    # In a `case`: True while reading a pattern (`a|b*)`), which is no command; until its `)`.
    pattern = False
    cases = 0
    for kind, t in toks:
        if pattern:
            if kind == "w" and t == "esac":
                pattern, cases = False, cases - 1
            elif kind == "op" and t == ")":
                pattern = False
            continue
        if kind == "w" and t == "in" and [x for x in cur.words if x not in KEYWORDS][:1] == ["case"]:
            out.append(cur)
            cur = Cmd(False)
            pattern, cases = True, cases + 1
        elif kind == "op" and t == ";;" and cases:
            out.append(cur)
            cur = Cmd(False)
            pattern = True
        elif kind == "w" and t == "esac" and cases and not cur.words:
            cases -= 1
        elif kind == "op" and t == "(":
            redir = None  # `< <(cmd)`: the substitution is the file
            stack.append(cur)
            cur = Cmd(False)
        elif kind == "op" and t == ")":
            out.append(cur)
            cur = stack.pop() if stack else Cmd(False)
        elif kind == "op" and t in SEPS:
            out.append(cur)
            cur = Cmd(t in ("|", "|&"))
        elif kind == "op" and t in REDIRS:
            redir = t
        elif redir:
            if redir in (">", ">>", "&>") or (redir == ">&" and not t.isdigit() and t != "-"):
                cur.writes.append(t)
            elif redir in ("<<", "<<<"):
                cur.inline = True
            redir = None
        else:
            cur.words.append(t)
    out.append(cur)
    out.extend(stack)
    return [c for c in out if c.words or c.writes]


# ---- paths ----------------------------------------------------------------------------------------

ROOT = os.environ.get("CLAUDE_PROJECT_DIR") or os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
# The directory the command is in at this point: a `cd` moves it, None when not known (`cd $X`).
CWD: str | None = ROOT
# The variables the command has set to a plain value (`D=cards/oracle`), expanded in paths.
VARS: dict[str, str] = {}
VAR = re.compile(r"\$\{?([A-Za-z_][A-Za-z0-9_]*)\}?")


def expand(p: str) -> str:
    return VAR.sub(lambda m: VARS.get(m.group(1), m.group(0)), p)


def cd(arg: str | None) -> None:
    global CWD
    arg = expand(arg) if arg else arg
    if arg is None or arg == "~":
        CWD = os.path.expanduser("~")
    elif "$" in arg or arg == "-" or CWD is None and not arg.startswith(("/", "~")):
        CWD = None
    else:
        CWD = os.path.normpath(os.path.join(CWD or "", os.path.expanduser(arg)))


def rel(p: str) -> str:
    """A path relative to the repository's root when it is inside it, else absolute; `$` when the
    directory it is relative to isn't known."""
    p = os.path.expanduser(expand(p))
    if not p.startswith("/"):
        if CWD is None:
            return "$" + p
        p = os.path.join(CWD, p)
    p = os.path.normpath(p)
    if p == ROOT:
        return "."
    return p[len(ROOT) + 1 :] if p.startswith(ROOT + "/") else p


def ext(p: str) -> str:
    base = p.rsplit("/", 1)[-1]
    return base.rsplit(".", 1)[-1].lower() if "." in base else ""


def free(p: str) -> bool:
    """Not the project's source: logs, outputs, build products, temporary files; or not known (a $VAR)."""
    p = rel(p)
    return (
        p.startswith("$")
        or p == "target"
        or p.startswith(("/tmp/", "/dev/", "/proc/", "target/"))
        or "/scratchpad" in p
        or "/tasks/" in p
        or ext(p) in ("log", "output", "out", "err")
    )


def is_code(p: str) -> bool:
    """Code, or a directory of code. A file's own extension decides (a .svelte in web/src/lib is text)."""
    if free(p):
        return False
    p = rel(p)
    if ext(p) and "*" not in p:
        return ext(p) in CODE_EXT
    return (
        ext(p) in CODE_EXT
        or p.rstrip("/") in ("crates", "scripts", "web/src", "web/src/lib", "web/src/net", "web/src/routes")
        or p.rstrip("/") in FRAGARACH_CODE
        or p.startswith(("crates/", "scripts/", "web/src/lib/", "web/src/net/", "web/src/routes/"))
        or p.startswith(tuple(d + "/" for d in FRAGARACH_CODE[1:]))
        or "node_modules" in p.split("/")
    )


def is_card(p: str) -> bool:
    if free(p):
        return False
    p = rel(p)
    if ext(p) and "*" not in p:
        return ext(p) in CARD_EXT  # a file's own extension decides (cards/scenarios/README.md is text)
    return (
        ext(p) in CARD_EXT
        or p.rstrip("/") in ("cards", "cards/oracle", "cards/scenarios")
        or p.startswith(("cards/oracle/", "cards/scenarios/"))
    )


def is_source(p: str) -> bool:
    """A file written by hand, so with Edit/Write: code, cards, docs, configuration. A data file a
    pipeline writes (a .tsv, a .txt) isn't."""
    return not free(p) and (ext(rel(p)) in SOURCE_EXT or is_card(p))


# ---- checks ---------------------------------------------------------------------------------------

# Options that take a value, per searcher (a value never counts as a pattern or a path).
RG_VAL = set("-e -f -g -t -T -r -A -B -C -m -M -j -E -d".split()) | set(
    "--regexp --file --glob --iglob --type --type-not --type-add --replace --after-context --before-context "
    "--context --max-count --max-columns --threads --encoding --max-depth --sort --sortr --color --colors "
    "--max-filesize --path-separator --field-match-separator --pre --pre-glob --ignore-file".split()
)
GREP_VAL = set("-e -f -m -A -B -C -d -D".split()) | set(
    "--regexp --file --max-count --after-context --before-context --context --include --exclude "
    "--exclude-dir --directories --devices --color --colour --label".split()
)
GLOB_OPTS = {"-g", "--glob", "--iglob", "--include"}
TYPE_OPTS = {"-t", "--type"}
PATTERN_OPTS = {"-e", "-f", "--regexp", "--file"}


def search(words: list[str], grep: bool, piped: bool) -> str | None:
    """rg/grep: refused when a path (or a glob, or a type) it searches is code or cards. No path: the
    pipe's output, or else the current directory."""
    val = GREP_VAL if grep else RG_VAL
    globs, types, pos = [], [], []
    pattern_given = False
    i = 0
    while i < len(words):
        a = words[i]
        if a == "--":
            pos += words[i + 1 :]
            break
        if a.startswith("--") and "=" in a:
            o, v = a.split("=", 1)
        elif a in val:
            o, v = a, words[i + 1] if i + 1 < len(words) else ""
            i += 1
        elif len(a) > 2 and a[0] == "-" and a[1] != "-" and a[:2] in val:
            o, v = a[:2], a[2:]
        elif a.startswith("-") and a != "-":
            i += 1
            continue
        else:
            pos.append(a)
            i += 1
            continue
        if o in GLOB_OPTS:
            globs.append(v)
        elif o in TYPE_OPTS:
            types.append(v)
        elif o in PATTERN_OPTS:
            pattern_given = True
        i += 1
    paths = pos if pattern_given else pos[1:]
    if not paths and not piped:
        paths = ["."]
    # Only what isn't free counts: a census copy in target/ is searched as text.
    paths = [p for p in paths if not free(p)]
    if not paths:
        return None
    # A form's name in the compiler (module docstring): the pattern is exactly `"NAME"` and every path is
    # inside crates/tcg-lang/src/compile.
    pattern = None if pattern_given or not pos else pos[0]
    if (
        pattern
        and FORM_NAME.fullmatch(pattern)
        and not globs
        and not types
        and all(rel(p).rstrip("/") == FORMS_DIR or rel(p).startswith(FORMS_DIR + "/") for p in paths)
    ):
        return None
    pos_globs = [g for g in globs if not g.startswith("!")]
    if any(t in CODE_TYPES for t in types) or any(ext(g) in CODE_EXT for g in pos_globs):
        return SEARCH_MSG
    if any(ext(g) in CARD_EXT for g in pos_globs):
        return CARD_MSG
    # A filter (a glob or a type) that leaves code out makes a code directory text (.svelte in web/src/lib).
    narrowed = bool(pos_globs or types)
    for p in paths:
        if is_code(p) and (ext(p) in CODE_EXT or not narrowed):
            return SEARCH_MSG
        if is_card(p) and (ext(p) in CARD_EXT or not narrowed or "card" in types):
            return CARD_MSG
    return None


def files_of(prog: str, args: list[str]) -> list[str]:
    """The file arguments of a reader or printer (not its options' values, not sed's or awk's script)."""
    val = {"-n", "-c", "--lines", "--bytes"} if prog in READERS else {"-e", "-f", "-F", "-v", "--expression", "--file"}
    files, script_given = [], False
    i = 0
    while i < len(args):
        a = args[i]
        if a in val:
            script_given = script_given or a in ("-e", "-f", "--expression", "--file")
            i += 2
            continue
        if a.startswith("-") and a != "-":
            i += 1
            continue
        files.append(a)
        i += 1
    if prog in PRINTERS and not script_given:
        files = files[1:]
    return [f for f in files if f != "-"]


def check(c: Cmd, defined: set[str]) -> str | None:
    for t in c.writes:
        if is_source(t):
            return WRITE_MSG.format(what=f"a redirect into {t}")
    w = c.words
    if w and all(ASSIGN.match(x) for x in w):
        for x in w:  # `D=cards/oracle`: kept for the paths after it ($D/x.card)
            name, _, value = x.partition("=")
            VARS[name.rstrip("+")] = expand(value) if "$" not in expand(value) else "$"
        return None
    while w:
        if ASSIGN.match(w[0]):
            w = w[1:]
        elif w[0] in ("for", "case", "select", "function", "in"):
            return None  # the loop's words, not a command
        elif w[0] in KEYWORDS:
            w = w[1:]
        elif w[0] in WRAPPERS:
            prog, w = w[0], w[1:]
            if prog == "command" and w and w[0] in ("-v", "-V"):
                return None
            # The wrapper's options and their values, then the command it runs.
            while w and (w[0].startswith("-") or (prog == "timeout" and re.match(r"^\d+(\.\d+)?[smhd]?$", w[0]))):
                if prog == "xargs" and w[0] in ("-n", "-I", "-P", "-L", "-d", "-a", "-s", "-E"):
                    w = w[1:]
                elif prog == "timeout" and w[0] in ("-s", "-k", "--signal", "--kill-after"):
                    w = w[1:]
                elif prog == "nice" and w[0] == "-n":
                    w = w[1:]
                elif prog == "taskset" and w[0] in ("-c", "--cpu-list"):
                    w = w[1:]
                w = w[1:]
            if prog == "taskset" and w and re.match(r"^(0x)?[0-9a-fA-F,-]+$", w[0]):
                w = w[1:]  # the mask, or the list after -c
            if prog == "env":
                while w and ASSIGN.match(w[0]):
                    w = w[1:]
            if not w and prog == "xargs":
                return None  # xargs alone runs echo
        else:
            break
    if not w:
        return None
    prog, args = w[0], w[1:]
    base = prog.rsplit("/", 1)[-1]
    if base == "sg":
        return SG_MSG
    if base in ("sed", "perl") and any(re.match(r"^-[a-zA-Z]*i", a) or a.startswith("--in-place") for a in args):
        return WRITE_MSG.format(what=f"{base} -i")
    if base in INTERPRETERS or re.match(r"^python3\.\d+$", base):
        for a in args:
            if a in ("-c", "-e", "-p", "-E", "--eval", "--print", "-"):
                return INLINE_MSG.format(what=f"{base} {a}")
            if a == "-m" or (a and not a.startswith("-")):
                return None  # a module, or a script file
        if c.inline or c.piped:
            return INLINE_MSG.format(what=f"a heredoc or a pipe into {base}")
        return None
    if "/" in prog:
        return None  # a path to a program: a project script, a built binary
    if prog in defined:
        return None  # a shell function of this command: its body is checked where it is written
    if prog == "cd":
        cd(next((a for a in args if not a.startswith("-") or a == "-"), None))
        return None
    if prog.startswith("$"):
        return UNKNOWN_MSG.format(what=prog)
    if prog == "git":
        sub = next((a for a in args if not a.startswith("-")), "")
        if sub == "grep":
            return search(args[args.index("grep") + 1 :], True, False)
        return None
    if prog not in ALLOWED:
        return UNKNOWN_MSG.format(what=prog)
    # A file written from a heredoc, wherever it is (CLAUDE.md: not cat >> or heredocs): Write shows it.
    if c.inline and prog in ("cat", "tee") and (c.writes or any(not a.startswith("-") for a in args)):
        return WRITE_MSG.format(what=f"a heredoc into {(c.writes or args)[-1]}: Write it")
    if prog in SEARCHERS:
        return search(args, prog != "rg", c.piped)
    if prog in READERS or prog in PRINTERS:
        for f in files_of(prog, args):
            if is_source(f):
                return READ_MSG.format(what=f"{prog} {f}")
    if prog == "tee":
        for f in args:
            if not f.startswith("-") and is_source(f):
                return WRITE_MSG.format(what=f"tee {f}")
    if prog == "find" and any(a in ("-exec", "-execdir", "-ok", "-okdir", "-delete") for a in args):
        return UNKNOWN_MSG.format(what="find " + next(a for a in args if a in ("-exec", "-execdir", "-ok", "-okdir", "-delete")))
    return None


FUNCTION = re.compile(r"(?:^|[;&|\n{(]|\bfunction)\s*([A-Za-z_][\w-]*)\s*\(\s*\)")


def decide(cmd: str, cwd: str | None = None) -> str | None:
    """The reason a command is refused, or None. `cwd`: the directory it runs in (the repository's
    root if not given). `# why:` excuses a search (the LSP tool can fail) or an unknown program, never
    a read, an edit or an inline program: Read, Edit, Write and a scratchpad script always can."""
    reason = refusal(cmd, cwd)
    excusable = reason in (SEARCH_MSG, CARD_MSG) or (reason or "").startswith("Refused: `")
    if reason and excusable and WHY.search(cmd):
        return None
    return reason


def refusal(cmd: str, cwd: str | None) -> str | None:
    global CWD
    CWD = cwd or ROOT
    VARS.clear()
    cmd = strip_heredocs(cmd)
    defined = set(FUNCTION.findall(cmd))
    if "sg" in defined:
        return SG_MSG
    for c in commands(tokenize(cmd)):
        reason = check(c, defined)
        if reason:
            return reason
    return None


# ---- examples (--selftest) ------------------------------------------------------------------------

S = "/tmp/claude-1000/x/scratchpad"
ALLOW = [
    "cargo build --release -p tcg-lsp 2>&1 | tail -5",
    "timeout 1500 scripts/check.sh commit 2>&1 | tail -40",
    "cargo nextest run --release -E 'test(lossless)' 2>&1 | grep -E 'PASS|FAIL' | head",
    "git log --oneline -8; git status -sb",
    "git commit -q -F - <<'EOF'\nA change; \"quoted\" and $(not run)\n\nCo-Authored-By: x\nEOF",
    'git commit -m "$(cat <<\'EOF\'\nmessage with "quotes"\nEOF\n)"',
    "rg -n 'Equip' cards/raw docs",
    "rg -n '\"cant-be-targeted-by\"' crates/tcg-lang/src/compile/",
    "rg -n '\"defverb\"' crates/tcg-lang/src/compile/prelude.rs",
    "rg -l better-tools docs .claude CLAUDE.md",
    "rg -n 'flex' -g '*.svelte' web/src/lib",
    "rg 'foo' -g '!*.card' .",
    "cut -f2 cards/gaps.tsv | sort | uniq -c | sort -rn | head",
    "ast-grep run --custom-languages allow --lang card -p '(dies $X)' cards/oracle",
    f"python3 -I scripts/lang-ref.py earthbend",
    f"timeout 20 python3 -I {S}/init.py /home/x",
    "./target/release/tcg check cards/oracle/a--1.card 2>&1 | head -20",
    f"tail -30 {S}/../tasks/b1.output",
    "head -50 target/xmage/report.txt",
    "for t in cargo rg; do printf '%s ' $t; command -v $t || echo MISSING; done",
    "ls target/release/tcg-lsp 2>&1; echo $(date) done",
    "pgrep -f nextest || true",
    "cargo cr 702.193 2>/dev/null | head -40",
    f"mkdir -p {S}/k8 && cp crates/a.rs {S}/k8/",
    "npm i -g --prefix ~/.local pyright 2>&1 | tail -3",
    "cd web && timeout 120 npx svelte-check --tsconfig ./tsconfig.json 2>&1 | tail",
    "wc -l crates/tcg-kernel/src/*.rs | tail -1",
    "jq '.cards | length' web/static/coverage.json",
    "cargo test --release 2>&1 | grep -c 'test result'",
    "sed 's/a/b/' cards/gaps.tsv | head",
    "rg -n 'panicked' " + S + "/out.log",
    "python3 -I scripts/gaps.py sync > /dev/null",
    "rg -n 'with-counters' crates/tcg-lang/src/compile/ # why: LSP can't search string literals",
    "frobnicate --all # why: a tool installed for this one test",
    "X=$(git rev-parse HEAD); echo $X",
    "if [ -f Cargo.toml ]; then echo yes; fi",
    f"cd {S}; ./run.sh > out.txt; rg -c x out.txt",
    "E=target/census-blind/d4/oracle; sed -n 1,16p $E/silkguard--*.card",
    "cd target/census/oracle; rg -i 'flying' . | head",
    "for f in $(cat x.list); do c=cards/oracle/$(basename $f .txt).card; [ -f $c ] && echo $c; done",
    "n=0; n=$((n+1)); echo $n",
    "s(){ echo \"== $1\"; rg -i \"$1\" cards/raw | head; }; s 'Flying'; s 'Haste'",
    ": > " + S + "/stems.txt; while read s; do echo $s; done < " + S + "/all.txt",
    "python3 -I scripts/census.py > cards/census/costs.tsv",
    "git diff --stat | tail -1; rg -c TODO docs | sort -t: -k2 -rn | head",
    'while read -r n; do f="cards/oracle/$(basename "$id" .txt).card"; [ -f "$f" ] && echo ok; done < x.txt',
    "mapfile -t names < <(tail -n +2 cards/sets/a.tsv | cut -f3)",
    "for s in a b; do case $s in rise-of*|grist*) echo skip;; *) echo $s;; esac; done",
    "cd web/src; rg -n 'main {' routes/dev/kit/+page.svelte",
    "taskset -c 0-3 cargo bench 2>&1 | tail",
    "rg -n -i 'judged' cards/scenarios/README.md",
    "D=target/census-blind/d3/oracle; rg -h 'opponent controls' $D -g '*.card' | sort | uniq -c",
    "cd target/census-blind/d3/oracle; rg -n 'this-turn' . -g '*.card' | head",
    "rg -n 'UseN' fragarach/grammar",
    "rg -n 'UseN' -g '*.gf' fragarach",
    "ast-grep run -l haskell -p 'module $M where' fragarach/src",
    "rg -c . target/fragarach/results/convert_dev.tsv",
]
REFUSE = [
    ("rg -n 'fn decide' crates/", "rg/grep over code"),
    ("grep -rn foo scripts", "rg/grep over code"),
    ("rg 'struct' -t rust", "rg/grep over code"),
    ("rg -n '\"move\"' crates/tcg-kernel/src", "rg/grep over code"),  # a form's name, outside the compiler
    ("rg -n 'fn move' crates/tcg-lang/src/compile/", "rg/grep over code"),  # not a quoted name
    ("rg -n '\"move\"' crates/tcg-lang/src/compile/ crates/", "rg/grep over code"),  # one path outside
    ("rg -n 'Flying' cards/oracle", "over the card files"),
    ("rg -n 'Flying' -g '*.card'", "over the card files"),
    ("cat CLAUDE.md", "reading a file"),
    ("head -80 crates/tcg-lsp/src/main.rs", "reading a file"),
    ("sed -n '10,40p' scripts/lang-ref.py", "reading a file"),
    ("awk '{print}' docs/ROADMAP.md", "reading a file"),
    ("sed -i 's/a/b/' crates/x.rs", "sed -i"),
    ("perl -pi -e 's/a/b/' x.rs", "perl -i"),
    ("cat > crates/x.rs <<'EOF'\nfn x() {}\nEOF", "changing a file"),
    ("echo x >> docs/ROADMAP.md", "changing a file"),
    ("cargo run | tee docs/reports/x.md", "changing a file"),
    ("python3 - <<'EOF'\nprint(1)\nEOF", "inline program"),
    ("python3 -c 'print(1)'", "inline program"),
    ("echo 'print(1)' | python3", "inline program"),
    ("node -e 'console.log(1)'", "inline program"),
    ("bash -c 'ls'", "inline program"),
    ("frobnicate --all", "isn't on the hook's list"),
    ("$R -A2 foo", "isn't on the hook's list"),
    ("find crates -name '*.rs' -exec sed -i s/a/b/ {} +", "find -exec"),
    ("rg 'fn x' crates # why: x", "rg/grep over code"),  # a reason needs two words
    ("cd cards/oracle && cat a*.card | sed -n '/^  ;/,$p' # why: reference cards", "reading a file"),
    ("sed -i 's/a/b/' crates/x.rs # why: a quick fix", "sed -i"),
    ("python3 -c 'print(1)' # why: one quick number", "inline program"),
    ("cd cards/oracle; rg -i 'flying'", "over the card files"),
    ("cd cards/oracle && cat copycrook--*.card", "reading a file"),
    ("cd crates/tcg-kernel; rg 'fn eval' src", "rg/grep over code"),
    ("R='rg --no-filename'; $R x cards/raw", "isn't on the hook's list"),
    ("sg run -l rust -p 'fn $A()' crates", "Refused: sg"),
    ('sg() { ast-grep run --lang card "$@"; }; sg -p \'(dies $X)\' cards/oracle', "Refused: sg"),
    ("ls | xargs sg -p x # why: a shorter name", "Refused: sg"),
    ("echo $(cat crates/x.rs | wc -l)", "reading a file"),
    ("x=$(sed -n 1,5p docs/ROADMAP.md)", "reading a file"),
    ('echo "lines: $(rg -c "fn " crates/tcg-ir/src/prog.rs)"', "rg/grep over code"),
    ("cd web/src; rg -n 'export' lib/kit", "rg/grep over code"),
    ("D=cards/oracle; cat $D/x.card", "reading a file"),
    ("for f in a b; do rg -B4 'was' cards/oracle/$f*.card; done", "over the card files"),
    ("O=cards/oracle; rg -i flying $O | head", "over the card files"),
    (f"cat > {S}/fix.py <<'E'\nprint(1)\nE", "a heredoc into"),
    (f"cd {S}; cat > f.py <<'E'\nprint(1)\nE\npython3 -I f.py", "a heredoc into"),
    ("rg -n 'elab' fragarach/src", "rg/grep over code"),
    ("rg -n 'elab' fragarach", "rg/grep over code"),
    ("rg -n 'elab' -t haskell", "rg/grep over code"),
    ("rg -n 'records' fragarach/harness", "rg/grep over code"),
    ("cat fragarach/grammar/Oracle.gf", "reading a file"),
    ("head fragarach/src/Engine.hs", "reading a file"),
]


def selftest() -> int:
    bad = 0
    for cmd in ALLOW:
        r = decide(cmd)
        if r:
            bad += 1
            print(f"refused, should pass: {cmd!r}\n  {r.splitlines()[0]}")
    for cmd, want in REFUSE:
        r = decide(cmd)
        if not r or want not in r.replace("\n", " "):
            bad += 1
            print(f"{'passed' if not r else 'refused for another reason'}, should refuse ({want}): {cmd!r}")
    print(f"{len(ALLOW) + len(REFUSE) - bad}/{len(ALLOW) + len(REFUSE)} examples right")
    return 1 if bad else 0


def main() -> None:
    try:
        data = json.load(sys.stdin)
    except ValueError:
        return
    # A session (startup, resume, after a summary) or a subagent starts: load the LSP tool first.
    event = data.get("hook_event_name")
    if event in ("SessionStart", "SubagentStart"):
        json.dump({"hookSpecificOutput": {"hookEventName": event, "additionalContext": LSP_FIRST}}, sys.stdout)
        return
    if data.get("tool_name") != "Bash":
        return
    cmd = (data.get("tool_input") or {}).get("command") or ""
    try:
        reason = decide(cmd, data.get("cwd"))
    except Exception as e:  # a parser bug must not block the work: say so instead
        reason = None
        print(f"better-tools.py: couldn't check the command ({e!r})", file=sys.stderr)
    if reason:
        json.dump(
            {
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": "deny",
                    "permissionDecisionReason": reason,
                }
            },
            sys.stdout,
        )


if __name__ == "__main__":
    if sys.argv[1:] == ["--selftest"]:
        sys.exit(selftest())
    main()
