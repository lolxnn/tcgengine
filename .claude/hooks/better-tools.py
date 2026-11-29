#!/usr/bin/env python3
"""PreToolUse hook on Bash: CLAUDE.md's "Searching and editing" rules, enforced.

Refuses, with the reason (which reaches Claude):
- rg/grep over Rust, TypeScript or Python code: the LSP tool or ast-grep first;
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
    r"(?<![\w-])(rg|grep)\b[^|;&]*(\.rs\b|\.tsx?\b|\.mjs\b|\.py\b|-t\s*(rust|ts|js|py)\b|--type[= ](rust|ts|js|py)\b"
    r"|crates/|web/src/(lib|net|routes)|scripts/)"
)
SHELL_FILE = re.compile(
    r"(\b(cat|head|tail|sed\s+-n|less|more)\b[^|;&]*\.(rs|ts|svelte|py|md|card|mjs|css|toml)\b"
    r"|\b(sed|perl)\s+-[a-zA-Z]*i"
    r"|>>?\s*[^\s&|;]*\.(rs|ts|svelte|py|md|card|mjs|css|toml)\b)"
)
WHY = re.compile(r"#\s*why:")

SEARCH_MSG = """Refused: rg/grep over code. Use the better tool:
- Rust (.rs, crates/): the LSP tool (rust-analyzer): findReferences, goToDefinition, incomingCalls,
  workspaceSymbol. Code shapes and bulk rewrites: ast-grep (skill code-search).
- TypeScript/JS (.ts, .mjs, web/src/lib, net, routes): the LSP tool (typescript-lsp), or ast-grep --lang ts.
- Python (scripts/, .py): the LSP tool (pyright), or ast-grep --lang python.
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
    if data.get("tool_name") != "Bash":
        return
    cmd = (data.get("tool_input") or {}).get("command") or ""
    if WHY.search(cmd):
        return
    reason = SEARCH_MSG if SEARCH.search(cmd) else SHELL_MSG if SHELL_FILE.search(cmd) else None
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
