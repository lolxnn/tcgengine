# tcgengine: guide for agents

A Magic: The Gathering rules engine in Rust. Cards are S-expression files (`cards/oracle/*.card`)
compiled by `tcg-lang` to an IR (`tcg-ir`) and interpreted by a kernel (`tcg-kernel`) that knows
the rules but no card.

## Which document is authoritative for what

| Question | Read |
|---|---|
| What is being worked on now: the plan of record and its status | `docs/MASTER_PLAN.md` (the final leg; read it first) |
| Where the project is, open items outside the plan, how work is ordered | `docs/ROADMAP.md` |
| How everything is designed and why: engine, language, cards, authoring, fragarach, verification, tools, web, variants, principles | `docs/architecture/` (start at its `README.md`; cited from code by section id: `arch: engine.events.batch`) |
| Where a piece of code lives | `docs/code-map.md` (generated: `python3 -I scripts/code-map.py`) |
| How to convert a card, and how to choose between forms | skill `card-conversion` |
| What one form of the card language means, its options, a card using it | `python3 -I scripts/lang-ref.py NAME`; all documented forms: `docs/language-reference.md` (generated) |
| How to look up, cite and annotate a rule | skill `cr-lookup` (`cargo cr`) |
| How to build, test, bench and pass the commit gate; the XMage ratchet | skill `test-loop` |
| How to find and change code (LSP, ast-grep, rg as the fallback) | skill `code-search` |
| What blocks which cards | `cards/gaps.tsv` (`scripts/gaps.py`) |
| Cards left out on purpose | `docs/corpus/problematic-cards.md` (policy: `arch: cards.quarantine`) |
| What happened in a past session | `docs/reports/` (dated records) |

`docs/archive/` holds superseded designs (`v0.5.md`, `ir-v2.md`, `web.md`, ...), plans, drafts, opinions and old
reports. They are records: don't read them for how things work, don't follow them, don't update them. The code is the
source of truth; `docs/architecture/` is its compression and follows its own rules (`docs/architecture/README.md`):
every section has an id that is never renumbered or deleted, a design change adds a section or marks one superseded,
with the owner's approval.

## Standing rules

- **Never approximate a card.** If the language can't say exactly what the card does, don't write
  the card: report it blocked with the id of its row in `cards/gaps.tsv`. Compose from existing
  forms before proposing new vocabulary.
- **Rule numbers come from `cargo cr`**, never from memory.
- **Commit only when `scripts/check.sh commit` itself exits 0.** Read its exit code, not grepped
  output. Push each green commit.
- **Never commit `web/package-lock.json`.**
- **Release builds only** (`--release`); a debug build compiles everything a second time.
- **Every test or diagnostic run has a time limit.** The gate's tests run under cargo-nextest,
  which kills a test at 60 s. Wrap anything else in `timeout`, including background and
  `--ignored` debug runs, and check afterwards that no test process is left running. A test
  running past a minute is stuck: stop and diagnose, don't wait.
- **The engine is n-player.** No two-player assumptions; multiplayer options are setup data.
- **XMage tests are a strong outside check, not the specification.** A failing one is judged
  against the Comprehensive Rules, then fixed, disputed with the rule, or listed with its reason.
  Never special-case the engine to pass a test.
- **Dungeons, venture and the initiative are quarantined** by the owner, with the other rows of
  `docs/corpus/problematic-cards.md`. Don't build or convert them.
- **Don't put the owner's name, email or project details into requests to outside services.**
- After a batch of cards or a new construct, regenerate the coverage numbers
  (`python3 -I scripts/coverage-map.py`), update the Status table of `docs/MASTER_PLAN.md`, and update
  `docs/ROADMAP.md` if an item there closed.
- **Fix classes, not cards.** A fix lives in the compiler, kernel or prelude, never keyed to a card name or
  a gap id: `rg -i` for any card name or gap id you touched must find nothing new under `crates/`.
- **A number comes with the query or command that produced it.** Anything expected to take more than
  about a minute runs in the background; a command suddenly much slower than usual means stop and look.
- **Design decisions are the owner's.** Where a plan says "propose" (a syntax, a file format, a name),
  stop and ask; don't pick silently.

## Searching and editing

- **Use Bash where it earns its place** (running things, computing, text search, bulk changes), not
  as the default. The owner follows the work live: prefer the tool that shows it most clearly.
- **Read with `Read`; edit with `Edit`/`Write`**, not Python, sed, `cat >>` or heredocs.
- **Code (Rust, TypeScript, Python, fragarach's Haskell): the `LSP` tool for symbols, `ast-grep` for code
  shapes and bulk rewrites, `rg` only as the fallback** (say when LSP or `ast-grep` failed). fragarach's
  grammar (`.gf`) is text: `rg`. Cards (`.card`, `.sx`): the
  `LSP` tool too (`tcg-lsp`: forms, uses, "how is this sentence said?"), and
  `ast-grep --custom-languages allow --lang card` for shapes. **Never `rg`/`grep` on card files, Oracle
  text included**: `workspaceSymbol` finds a sentence. `rg` is the tool for text: `cards/raw`, rulings,
  docs, messages, `gaps.tsv`, `.svelte`. How, with patterns that work here:
  skill `code-search`. A hook enforces this (`.claude/hooks/better-tools.py`): it parses each Bash
  command and refuses programs not on its list, `rg` over code or cards, shell reads and edits of
  source files, heredocs into files and inline programs (`python3 -c`, `python3 - <<EOF`: Write a
  script to the scratchpad and run it). One search needs no excuse: a form's name as the quoted string
  literal it is in the compiler, `rg -n '"NAME"' crates/tcg-lang/src/compile/` (after `lang-ref.py NAME`
  when it has no doc line). A `# why: <reason>` comment excuses only a search (LSP can
  fail) or a program not on its list, never a read, an edit or an inline program (Read, Edit, Write and
  a scratchpad script always can). At the start of a session, after a summary and for each subagent it
  says to load the LSP tool, which is deferred (ToolSearch `select:LSP`).

## Writing documents

- A plan, an opinion or a report is dated and becomes a record once acted on: move it to
  `docs/archive/` then, and carry what still holds into `docs/MASTER_PLAN.md`, `docs/ROADMAP.md` or
  `docs/architecture/`. Session reports stay in `docs/reports/` as dated records.
- A change to the code that changes what an architecture section says updates that section in the same commit
  (a correction to match the code needs no approval; a design change does: `docs/architecture/README.md`). Code cites
  the section it follows as `arch: ID`.
- The plan is in one place: `docs/MASTER_PLAN.md` says what is being worked on; `docs/ROADMAP.md` says
  where the project is and what is open outside it, and points to the plan. Don't add a third place.
- A form of the card language is documented where it is compiled: `//:` lines above its arm in
  `crates/tcg-lang/src/compile/` (shape, then meaning with its rules; `scripts/lang-ref.py`
  explains the convention). The gate requires it for the families already complete, and
  checks that `docs/language-reference.md` is up to date (regenerate it with
  `python3 -I scripts/lang-ref.py`). The card-conversion skill keeps only what needs judgement.
