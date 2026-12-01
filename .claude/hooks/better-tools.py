#!/usr/bin/env python3
"""PreToolUse hook on Bash: CLAUDE.md's "Searching and editing" rules, enforced (for subagents too).
Also the SessionStart and SubagentStart hook: it tells Claude, and each subagent, to load the LSP tool
(deferred, so not there until asked for) first.

Refuses, with the reason (which reaches Claude):
- rg/grep over Rust, TypeScript or Python code: the LSP tool or ast-grep first;
- rg/grep for a form (an escaped `\\(` in the pattern) over cards: ast-grep with the card grammar
  (sgconfig.yml), which matches forms, not lines; rg stays the tool for the Oracle text;
- reading a source file with cat/head/tail/sed -n, or editing one with sed -i, perl -i or a redirect:
  Read, and Edit/Write.

A deliberate exception passes with a `# why: ...` comment in the command (text in code, LSP failed,
a log): the reason is then in the command the owner sees. Logs, task outputs and the scratchpad
never match (their extensions aren't source).
"""
import json
import re
import sys

SEARCH = re.compile(
    r"(?<![\w-])(rg|grep)\b[^|;&]*(\.rs\b|\.tsx?\b|\.m?[jt]s\b|\.d\.m?ts\b|\.py\b|-t\s*(rust|ts|js|py)\b|--type[= ](rust|ts|js|py)\b"
    r"|crates/|web/src/(lib|net|routes)|scripts/|node_modules/)"
)

LSP_FIRST = """The LSP tool is deferred: load it before any code work with ToolSearch, query "select:LSP"
(once a session; again after a summary if it is gone). Then: Rust (rust-analyzer), TypeScript
(typescript-lsp: also web/src/net and the .svelte.ts stores), Python (pyright). A dependency's types:
`hover` on its use in our code; for its declarations, Read the .d.ts/.d.mts (goToDefinition doesn't
reach node_modules). ast-grep for code shapes, Read and Edit/Write for files; rg for text only.
Cards (.card, .sx) have a language server too (tcg-lsp): hover (a form's shape and rule),
goToDefinition, findReferences (every use of a form), workspaceSymbol (Oracle sentences: "how is
this said?"). Card form shapes: ast-grep --custom-languages allow --lang card -p '(FORM $X …)'.
The Oracle text in their comments: rg."""
SHELL_FILE = re.compile(
    r"(\b(cat|head|tail|sed\s+-n|less|more)\b[^|;&]*\.(rs|ts|svelte|py|md|card|mjs|css|toml)\b"
    r"|\b(sed|perl)\s+-[a-zA-Z]*i"
    r"|>>?\s*[^\s&|;]*\.(rs|ts|svelte|py|md|card|mjs|css|toml)\b)"
)
WHY = re.compile(r"#\s*why:")
# Any search of the card files, their Oracle text included (the owner's rule, 2026-12-01): the cards are
# code, and the language server's sentence search finds a sentence, exact or near. cards/raw, rulings and
# gaps.tsv are text and stay rg's.
CARD_SHAPE = re.compile(
    r"(?<![\w-])(rg|grep)\b[^|;&]*(cards/oracle|cards/scenarios|cards/prelude\.card|(?<!target/)(?<![\w/-])[\w./-]*\.card\b|"
    r"(?<![\w/-])(?!target/)[\w./-]*\.sx\b|\scards/?(\s|$))"
)

CARD_MSG = """Refused: rg/grep over the card files (Oracle text included: the owner's rule). The cards are code:
- How an Oracle sentence is said: the LSP tool (tcg-lsp) on any .card file, workspaceSymbol with the
  sentence's words: exact matches first, then the nearest ones marked "(near)".
- Every use of a form: findReferences on its name; its shape and rule: hover; its definition: goToDefinition.
- A shape with parts: ast-grep and the card grammar (sgconfig.yml), whole forms with any layout:
  ast-grep run --custom-languages allow --lang card -p '(dies $X (is this))' cards/oracle
- What a form means and a card that uses it: python3 -I scripts/lang-ref.py NAME.
cards/raw (the Oracle text to convert), cards/rulings and cards/gaps.tsv are text: rg is fine there.
For a real exception, rerun with a `# why: <reason>` comment at the end of the command."""

SEARCH_MSG = """Refused: rg/grep over code. Use the better tool:
- Rust (.rs, crates/): the LSP tool (rust-analyzer): findReferences, goToDefinition, incomingCalls,
  workspaceSymbol. Code shapes and bulk rewrites: ast-grep (skill code-search).
- TypeScript/JS (.ts, .mjs, web/src/lib, net, routes): the LSP tool (typescript-lsp), or ast-grep --lang ts.
- Python (scripts/, .py): the LSP tool (pyright), or ast-grep --lang python.
- A dependency (node_modules): `hover` where our code uses it; Read its .d.ts/.d.mts.
Not loaded yet? ToolSearch, query "select:LSP".
rg is right for text (.card files, docs, messages, gaps.tsv, .svelte components) and when LSP fails:
then rerun with a `# why: <reason>` comment at the end of the command, and say so in the reply."""

SHELL_MSG = """Refused: reading or editing a source file through the shell (CLAUDE.md: Read, and Edit/Write;
not cat, sed, cat >> or heredocs). Read with offset/limit; change with Edit or Write; a bulk change
across many places: ast-grep. If the shell really is the right tool here, rerun with a
`# why: <reason>` comment at the end of the command."""


def main() -> None:
    try:
        data = json.load(sys.stdin)
    except ValueError:
        return
    # A session (startup, resume, after a summary) or a subagent starts: load the LSP tool before
    # going back to rg.
    event = data.get("hook_event_name")
    if event in ("SessionStart", "SubagentStart"):
        json.dump({"hookSpecificOutput": {"hookEventName": event, "additionalContext": LSP_FIRST}}, sys.stdout)
        return
    if data.get("tool_name") != "Bash":
        return
    cmd = (data.get("tool_input") or {}).get("command") or ""
    if WHY.search(cmd):
        return
    reason = (
        SEARCH_MSG
        if SEARCH.search(cmd)
        else CARD_MSG
        if CARD_SHAPE.search(cmd)
        else SHELL_MSG
        if SHELL_FILE.search(cmd)
        else None
    )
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


main()
