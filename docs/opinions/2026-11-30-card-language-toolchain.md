# Opinion: the card language deserves a language's toolchain (2026-11-30)

Written at the owner's request, for the owner and for other models to read on their own: it assumes
no knowledge of this conversation. If adopted, it replaces the section "Tools over the cards as code"
of `docs/ROADMAP.md` (adopted 2026-11-29, items 1–4, none built yet) with the plan below; once acted
on, it moves to `docs/archive/opinions/`.

## Context, for a reader new to the project

tcgengine is a rules engine for Magic: The Gathering, in Rust. No card is code in the engine. Each
card is a file in a small language of S-expressions:

- `cards/oracle/<slug>--<oracle_id>.card`: the card's Oracle text as `;` comments, each line followed
  by the forms that say it.
- `tcg-lang` (`crates/tcg-lang/`) reads and compiles the file, with a standard library
  `cards/prelude.card`, into an IR (`tcg-ir`).
- A kernel (`tcg-kernel`) interprets the IR. It knows the rules, but no card.

One example, a card written on 2026-11-30:

```lisp
(card "Earthbending Student"
  (oracle-id "8f8fd2ba-df0e-49bd-a916-cc4f50b9fa24")
  (cost {2}{G})
  (types creature)
  (subtypes human warrior ally)
  (pt 1 3)
  ; When this creature enters, earthbend 2.
  (triggered (enters x (is this))
    (target t (permanents (and land (controlled-by you))))
    (earthbend t 2))
  ; Land creatures you control have vigilance.
  (static (affect (permanents (and land creature (controlled-by you))) (add-ability (keyword vigilance)))))
```

`earthbend` is not built into the language. It is a `defverb` in the prelude, composed from existing
forms: a lasting effect, counters, two delayed triggers, a keyword-action record. Most growth happens
this way.

The standing rules shape everything below:

- **Exact or nothing.** A card is written exactly or not at all. A card the language can't say is
  blocked on a row of `cards/gaps.tsv`. A tool that guesses is worse than no tool.
- **Composition before vocabulary.** A new sentence is said by composing forms. A new form must be
  general, never shaped after one card.

### The language by numbers (2026-11-30)

| What | Size |
|---|---|
| Card files | 8,997 (102,154 lines); about 9,340 cards playable with vanilla cards read from raw text |
| Standard library | `cards/prelude.card`, 986 lines: 94 `defkeyword`, 35 `defverb`, 4 `defselector` |
| Compiler | `crates/tcg-lang/src/compile/`, about 6,100 lines; a form is a `match` arm on the head atom |
| Reader | `crates/tcg-lang/src/reader.rs`, 178 lines; `Sx` is Atom, Str or List with byte spans. **Comments are dropped.** |
| Form documentation | 1,303 `//:` doc lines above the compiler's arms, generated into `docs/language-reference.md` (2,610 lines) by `scripts/lang-ref.py` |
| Types | A small checker in the compiler (`Ty::Int`, `Ty::Objects`, `Ty::Players`, …), errors as `Error { message, span }` |
| Hashing | A card's identity for replays and golden tests is the hash of its compiled IR's `Debug` text, so a change that keeps the IR keeps the hash |

### The tools it has, all ad hoc

- `scripts/card-lint.py` (184 lines, run by the gate): regex lint of mistakes that compile.
- `scripts/constructs.py`: the inventory of forms and the cards using each, by text.
- `scripts/lang-ref.py`: one form's documentation, its use count and a real example.
- `scripts/template-cards.py`: writes whole cards whose every line is a known keyword template.
- `tcg check FILE`: compile, compare printed fields with the raw file, report "playable" or the gap.
- No editor support, formatter, structural search, language server or macro expansion viewer.
- Rust code in this repository gets rust-analyzer and ast-grep. A hook refuses `rg` over Rust and asks
  for the LSP tool. `.card` files, which outnumber Rust files many times over, get only `rg`.

### Who writes the cards

Mostly LLM agents, in batches of about 100, followed by a blind second conversion of 14 cards and
about 60 test scenarios. Measured per batch in `docs/ROADMAP.md` (`edhrec-*` rows):

| Step | Tokens per batch | Per card |
|---|---|---|
| Conversion | 525,000–653,000 | about 6,000 |
| Blind check of 14 | 150,000–222,000 | about 12,000 |
| Scenarios (60) | 300,000–390,000 | about 5,500 |

Most of a conversion's tokens go to **finding how to say a sentence**, not to writing the card:
`rg` over Oracle comments in 9,000 files, reading the files found, reading the 595-line skill and
the prelude. Then come compile-and-fix cycles: some forms still accept an unknown option silently,
and errors say what is wrong but not what would be right.

## The opinion

The `.card` files are a codebase of about 100,000 lines in a domain-specific Lisp, and they grow
faster than the Rust. They should get what any language with that much code gets: a lossless
parser shared by every tool, a formatter, structural search and rewrite, a strict compiler with
good errors, a queryable index, a language server, macro expansion, a way to run one program in
isolation, and a diff that compares meaning rather than text.

None of this is research. It is the standard kit, and S-expressions are the easiest syntax there is
to build it for. The ROADMAP's four items (strict options, an index, a language server, tools on the
index) are right but partial. They start from the index and the server. Two things every one of
them needs come first: a lossless syntax tree and a canonical printer.

### Prior art worth copying

- **Clojure's tooling is the closest model.** It is a Lisp with a large corpus of code written in it:
  - clj-kondo: a linter that also exports an analysis of every definition and use;
  - clojure-lsp: a language server built on that analysis;
  - cljfmt / zprint: formatters.

  The analysis export is exactly the "structural index" the ROADMAP asks for. The lesson is to build
  the index once, as data, and let the linter, the language server and the query tools all read it.
- **rust-analyzer's syntax trees (the `rowan` crate)** are lossless: comments and whitespace are
  nodes, every byte is in the tree. That is what makes formatting, refactoring and "the comment above
  this form" possible without re-parsing text. Our reader drops comments, and our comments carry
  meaning: each Oracle sentence is the comment above the forms that say it.
- **tree-sitter** is an incremental, lossless parser generator. Editors (Neovim, Helix, Zed, and
  VS Code through extensions) use it for highlighting, folding and selection. **ast-grep**, already
  required by this repository, accepts custom tree-sitter languages: a compiled grammar library
  registered under `customLanguages` in `sgconfig.yml`. Then `ast-grep run --lang card -p '(dies $X
  (is this))'` is structural search and rewrite over cards with the tool agents already use on Rust.
  Grammars for Scheme and Common Lisp exist to start from. Ours needs only a few extra atom shapes:
  mana symbols `{2}{W}`, keywords `:up-to`, signed counters `+1/+1`.
- **Error messages in the style of Elm and Rust:**
  - the expected shape, the span, and a "did you mean" over the known options;
  - a real example of the form from the corpus (`lang-ref.py` already finds one).

  Each avoided compile-and-fix cycle saves an agent a round trip.
- **Macro expansion viewers** (Racket's macro stepper, Clojure's `macroexpand`, `cargo expand`)
  show what library definitions become in place. The prelude is our macro library: a viewer makes
  composed cards cheap to review, and prelude bugs cheap to find.
- **Semantic diff by compiled form.** We already hash cards by IR. "This refactor changed no card's
  IR" is then a proof, not a review. Unison's content-addressed code makes the same use of hashes.
- **Code query languages** (CodeQL, Semgrep) answer "every X inside a Y with option Z". For a
  corpus this regular, ast-grep patterns over the tree-sitter grammar cover most of it, without
  inventing a query language.

## The proposed toolchain, in order

Each step names what it unlocks and what makes it done. The order puts the shared foundations first,
then what cuts tokens, then comfort.

1. **A tree-sitter grammar for `.card`** (`tools/tree-sitter-card/` or a crate, plus the compiled
   library), registered with ast-grep in `sgconfig.yml`.
   - Unlocks:
     - structural search and bulk rewrites over cards with ast-grep;
     - editor highlighting and folding;
     - a lossless tree for the formatter, the index and the language server.
   - Done when:
     - all 8,997 files parse with no error nodes;
     - a gate test checks that the grammar and `tcg-lang`'s reader agree on every file (same forms,
       same spans), so the two parsers can't drift;
     - the code-search skill and the `better-tools` hook treat `.card` like Rust: ast-grep for shapes,
       `rg` for the Oracle text.
2. **A formatter (`tcg fmt`)**: one canonical layout, comments kept in place, on the lossless tree.
   - Unlocks:
     - safe bulk rewrites, since a rewrite is printed by the formatter, not by a regex;
     - readable diffs;
     - no tokens spent on layout;
     - one card written two ways becomes visible.
   - Done when:
     - every file is formatted in one commit and no card's IR hash changes (golden test);
     - the gate checks formatting, as `cargo fmt --check` does for Rust.
3. **A strict compiler with errors that teach** (the ROADMAP's item 1, extended).
   - Every form rejects unknown options. Today only a few forms call `named.finish`.
   - Errors give the expected shape, "did you mean" over that form's options, and one corpus example.
   - Done when an unknown option anywhere is a compile error with a suggestion, and the
     card-conversion skill's pitfall about silently ignored options is deleted.
4. **The index (`tcg index`)**, the ROADMAP's item 2, built on the lossless tree.
   - For each ability: the Oracle sentence above it, its forms as a tree, and the definitions used.
   - Exported as data (JSON lines under `target/`), as clj-kondo's analysis is.
   - Two queries:
     - by sentence: the nearest converted sentences, with the snippet that says each;
     - by use: who uses this form, option or prelude definition.
   - **Line pre-fill** on top: a sentence that matches a converted one exactly, up to its numbers,
     mana and names, gets that code filled in. A line that doesn't match exactly is left to the agent,
     so nothing is approximated.
   - Done when a conversion agent takes its templates from the index instead of `rg`, and a batch's
     tokens per card are measured against `edhrec-2490`'s (585,000 for 100 cards).
5. **A language server for `.card`**, the ROADMAP's item 3, reading the grammar and the index.
   - Diagnostics from the compiler with the prelude loaded.
   - Hover from the `//:` doc lines.
   - Go to a prelude definition; references from the index.
   - Completion of forms and of each form's options.
   - Registered so agents' LSP tool (rust-analyzer's role for Rust) and the owner's editor both use it.
   - Done when the hook's advice for `.card` is the LSP tool, as it is for Rust.
6. **The rest, each when a need shows up:**
   - `tcg expand FILE`: the card with prelude definitions expanded.
   - Prelude hygiene: unused definitions, shadowing, and names captured between a `defverb` and its
     caller. Today definitions avoid capture by hand with prefixed `let` names: `(let msn n)` in
     monstrosity, `ebt`/`ebn` in earthbend.
   - A scenario runner. A short `.scenario` file (board, hand, actions, expected result) runs one card
     in isolation, with no Rust test to write. It targets the scenario step's 300,000–390,000 tokens
     a batch.
   - A semantic diff: two versions of the pool compared by IR, card by card.
   - Codemods for language changes: renaming a form or splitting an option, applied through the
     formatter and checked by the semantic diff.
   - Lint rules written as ast-grep patterns, replacing the regexes of `card-lint.py` as they are
     touched.

## Costs and risks

- **Two parsers.** The tree-sitter grammar and `tcg-lang`'s reader could drift. The guard is the
  agreement test of step 1, over the whole corpus, in the gate. The alternative is making the Rust
  reader lossless (`rowan`-style) and giving up ast-grep and editor support. That keeps one parser
  but loses the largest gain.
- **Formatting churn.** The first `tcg fmt` touches every card file. It is one mechanical commit
  whose IR hashes prove it changed nothing. After it, diffs get smaller.
- **Effort.** Steps 1–2 are small for S-expressions: a grammar of a few dozen rules, and a printer
  with a width and a rule per form kind. Steps 3–4 are moderate. Step 5 is moderate in Rust with
  `lsp-server` or `tower-lsp`, since diagnostics and hover reuse the compiler and `lang-ref`'s data.
  Rough guess: one session each for 1+2, 3 and 4, and one for 5. None blocks card work, which can go
  on between steps.
- **What it doesn't replace.** The blind check and the scenarios exist to catch cards that compile
  but say the wrong thing. Tools make cards cheaper and their errors rarer. They don't make a wrong
  card visible. Pre-filled lines are exact by construction, so the blind check can skip them, but not
  the rest.
- **Measuring.** Every step that claims to save tokens is measured on a real batch (tokens per card,
  compile cycles per card), against the `edhrec-*` figures in the ROADMAP. A step that saves nothing
  measurable is reconsidered before the next.

## For the owner to decide

1. Adopt this as the replacement of the ROADMAP's "Tools over the cards as code" section, or keep
   that section's order (strict options, then index, then language server) and take only some steps.
2. The formatter's style: one form per line past a width (Lisp-style), or the compact style most
   cards have now. Proposed: keep today's layout where it fits, so the first commit is small.
3. Which editor the language server and grammar are set up for first (VS Code, Zed, Neovim, Helix).
4. When: before the next conversion batch (the ~200 cards snow, power-up and earthbend unblocked,
   plus the 95 left from `gaps-2`), so the batch measures steps 1–4; or after it, so the batch is the
   last baseline without tools.
