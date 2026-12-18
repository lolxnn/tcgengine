---
name: code-search
description: CORE development skill. How to find and change code in tcgengine: the LSP tool for Rust, TypeScript, Python and Haskell (fragarach) symbols (definitions, references, callers, types), ast-grep for code shapes and bulk rewrites (also card forms in .card and .sx files, with the card grammar), rg only as the fallback for code and the tool for text (raw Oracle text, rulings, docs, gaps.tsv, .svelte, fragarach's .gf grammar; never the card files, whose sentences the LSP tool finds), and Edit/Write for every change. Use before searching any code, before changing a signature, and before any rewrite of more than one place.
---

# Finding and changing code

The owner follows the work live. Use the tool that answers the question exactly and shows it
clearly: a symbol question goes to LSP, a code-shape question to `ast-grep`, a text question to `rg`.
`rg` on code is the fallback, when the other two fail: then say that they failed.

**Enforced.** A hook (`.claude/hooks/better-tools.py`, in `.claude/settings.json`) refuses `rg`/`grep`
over Rust, TypeScript or Python code, and reading or editing a source file through the shell (`cat`,
`sed -n`, `sed -i`, `>`). A deliberate exception passes with a `# why: <reason>` comment in the
command; say the reason in the reply too. One search is allowed as is: a card-language form's name as
the quoted string literal it is in the compiler, `rg -n '"NAME"' crates/tcg-lang/src/compile/` (the
LSP tool can't find a string literal; `python3 -I scripts/lang-ref.py NAME` first).

## Symbols: the LSP tool

It may be deferred: load it with `ToolSearch` `select:LSP` (once per session). Four servers:
rust-analyzer (`.rs`), typescript-language-server (`.ts`, `.mjs`; it needs TypeScript 6 installed
globally: 7 has no `tsserver.js`), pyright (`scripts/*.py`, `fragarach/harness/*.py`), and the Haskell
Language Server for fragarach (`.hs`, below). None for `.svelte`: there, `rg`. After a
restart the first query can come back empty while the server indexes or loads the project: ask again.

| Question | Operation |
|---|---|
| Where is `afford` defined? | `workspaceSymbol` with `query: "afford"` (any file, line 1, character 1) |
| Who uses it? (**before changing a signature**) | `findReferences` at the name in its definition |
| Who calls this function? | `prepareCallHierarchy`, then `incomingCalls` |
| What type is this, what does it say? | `hover` |
| What is in this file? | `documentSymbol` |

`line` and `character` are 1-based, at the symbol's name (`pub fn payments` → the `p` of
`payments`). LSP can miss results while it indexes, under `cfg` and in macros: the compiler has the
last word (`cargo build --release`).

## Rust code shapes: ast-grep

A pattern is Rust with metavariables: `$A` one node, `$$$A` any number. These work here (checked):

```sh
# Calls (any receiver form must match: `self.afford(…)` doesn't match `g.afford(…)`).
ast-grep run -l rust -p 'self.afford($$$A)' crates/tcg-kernel/src
# A definition: write its visibility, or the pattern doesn't match.
ast-grep run -l rust -p 'pub(crate) fn afford($$$A) -> Afford { $$$B }' crates/tcg-kernel/src
# A struct literal.
ast-grep run -l rust -p 'Ctx { this: $T, you: $Y, it: None }' crates/tcg-kernel/src
```

A bare `Stmt::If { $$$ }` is read as a struct *expression*: it never matches a `match` arm. A pattern
in a match arm (or any node a snippet can't stand alone as) needs a rule with a `context` and a
`selector`; a definition by name alone, a rule on the node kind:

```sh
ast-grep scan --inline-rules 'id: arm
language: rust
rule:
  pattern:
    context: "match x { Stmt::If { $$$F } => $B }"
    selector: match_arm' crates/tcg-kernel/src

ast-grep scan --inline-rules 'id: f
language: rust
rule:
  kind: function_item
  has:
    field: name
    regex: ^afford$' crates/tcg-kernel/src
```

**Bulk rewrites** (one shape, many places): `-r` shows the diff, `-U` applies it. Look at the
matches first, count them, apply, then review `git diff`:

```sh
ast-grep run -l rust -p 'old_fn($A, $B)' -r 'new_fn($B, $A)' crates      # the diff
ast-grep run -l rust -p 'old_fn($A, $B)' -r 'new_fn($B, $A)' -U crates   # applied
```

## fragarach: Haskell and the grammar

fragarach (`fragarach/`, arch: fragarach.entry) is Haskell (`src/` by layer, `app/` the one binary,
`test/` the laws), Python (`harness/`, `tracker/`) and a GF grammar (`grammar/*.gf`, `generated/gf/`).

- **Haskell: the LSP tool**, through the plugin `fragarach-hls@tcg-local` (`fragarach/bin/hls --lsp`, the
  HLS of the project-local toolchain; `hie.yaml` maps each folder to its component). It needs
  `tcg fragarach setup` without `SKIP_HLS`; once per clone, `claude plugin install fragarach-hls@tcg-local
  --scope project`, then `/reload-plugins`. The first answer takes about 20 s (it loads the cabal project).
  Without the protocol: `fragarach/bin/hls src/X.hs` (run from `fragarach/`) type-checks files.
- **Haskell shapes: ast-grep** (`-l haskell`, built in):
  `ast-grep run -l haskell -p 'module $M where' fragarach/src`; the type signatures of a file, by kind:
  `ast-grep scan --inline-rules '{id: s, language: haskell, rule: {kind: signature}}' fragarach/src/Engine/Base.hs`.
- **The grammar is text**: no server, no ast-grep grammar, so `rg -n 'UseN' fragarach/grammar` (or
  `-g '*.gf' fragarach`); Read and Edit to change it.
- The compiler has the last word: `tcg fragarach build`.

## Cards: the LSP tool (tcg-lsp)

The card language has its own server (`crates/tcg-lsp`, the plugin `tcg-lsp@tcg-local`), so the LSP
tool works on `.card` and `.sx` files as on Rust:

| Question | Operation |
|---|---|
| How is this Oracle sentence said in converted cards? | `workspaceSymbol` with the sentence's words (`query: "earthbend 2"`) |
| What does this form take and mean? | `hover` on its name (shape, meaning, rule) |
| Where is it defined? A name's binding? | `goToDefinition` (compiler arm, prelude definition, or the binding) |
| Every card that uses this form | `findReferences` on its name |
| A card's abilities by Oracle sentence | `documentSymbol` |

If it isn't loaded: `cargo build --release -p tcg-lsp`, then (once per clone)
`claude plugin marketplace add ./.claude/tcg-plugins --scope project` and
`claude plugin install tcg-lsp@tcg-local --scope project`, then `/reload-plugins`. A rebuilt
`tcg-lsp` needs nothing: the running server replaces itself with the new build before its next answer.
Without the protocol, `tcg-lsp --nearest` reads Oracle sentences on stdin and prints, for each,
`exact|near|none` and up to three cards that say it.

## Card forms: ast-grep with the card grammar

The cards (`.card`), the prelude and the scenarios (`.sx`) are code too. `sgconfig.yml` registers
the card language's tree-sitter grammar (`tools/tree-sitter-card`; a gate test checks that it reads
every file exactly as `tcg-lang` does), so ast-grep matches **forms**, whatever their layout. A
native grammar must be allowed on each call (`--custom-languages allow`):

```sh
# a form, any layout
ast-grep run --custom-languages allow --lang card -p '(dies $X (is this))' cards/oracle
# 3,496 enters triggers on themselves
ast-grep run --custom-languages allow --lang card -p '(triggered (enters $X (is this)) $$$BODY)' cards/oracle
# a keyword with its argument
ast-grep run --custom-languages allow --lang card -p '(keyword cumulative-upkeep $C)' cards/oracle
# a rewrite: the diff; -U applies it
ast-grep run --custom-languages allow --lang card -p '(earthbend $L $N)' -r '(earthbend $L $N :new)' cards
```

- Always `ast-grep` by its full name, on every call: the hook refuses `sg`, as a program or as a shell
  function (the owner's decision, 2026-12-10).
- A counter kind such as `+1/+1` is two tokens in the grammar, so `$K` doesn't match it: write it out
  (`(put-counters $X +1/+1 $N)`) or use `$$$`.
- Patterns are positional. `(target $T $SET $$$ :one-each $K)` finds the uses where `:one-each`
  comes last, so when an option may be anywhere, also ask `lang-ref`.
- What a form means, its shape and a card that uses it: `python3 -I scripts/lang-ref.py NAME`.
- The hook refuses an `rg` that looks for a form (an escaped `\(` in the pattern) over the cards.
- After editing the grammar, run `scripts/card-grammar.sh` (needs `npm install -g tree-sitter-cli`).

## Text: rg

`rg` is the right tool for text that isn't structure: the raw Oracle text to convert (`cards/raw`),
rulings, docs and rule citations, messages (`web/messages/en.json`), `cards/gaps.tsv`, a string in
an error message, `.svelte` components. **Never on the card files** (`cards/oracle`, `cards/scenarios`,
the prelude), their Oracle comments included: there the LSP tool's `workspaceSymbol` finds a sentence
(exact, then near), and the hook refuses `rg`. On
code (Rust, TypeScript, Python), only when LSP and ast-grep can't answer it; then say so (and the
hook wants a `# why:` comment). ast-grep takes `-l ts` and `-l python` as it takes `-l rust`.

## Changing code

- Read with `Read`; change with `Edit` (one place) or `Write` (a new file, or a whole rewrite of one
  you've read). Not `sed`, Python, `cat >>` or heredocs: they don't show the change, and they skip
  the check that the text you replace is the text you read.
- Many places of one shape: `ast-grep -r … -U` (above). Many places that aren't one shape: a script
  that asserts how many matches it changed, then `git diff`.
- Changing a signature: `findReferences` first, every caller changed in the same edit, then build.
