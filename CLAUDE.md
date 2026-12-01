# tcgengine: guide for agents

A Magic: The Gathering rules engine in Rust. Cards are S-expression files (`cards/oracle/*.card`)
compiled by `tcg-lang` to an IR (`tcg-ir`) and interpreted by a kernel (`tcg-kernel`) that knows
the rules but no card.

## Which document is authoritative for what

| Question | Read |
|---|---|
| What is being worked on, what is open, how work is ordered | `docs/ROADMAP.md` |
| How the engine is designed (cited from code by section: "v0.5 §5.3.2") | `docs/architectures/v0.5.md` |
| How the card language is designed (cited as "ir-v2 §6") | `docs/architectures/ir-v2.md` |
| Where a piece of code lives | `docs/code-map.md` (generated: `python3 -I scripts/code-map.py`) |
| How to convert a card, and how to choose between forms | skill `card-conversion` |
| What one form of the card language means, its options, a card using it | `python3 -I scripts/lang-ref.py NAME`; all documented forms: `docs/language-reference.md` (generated) |
| How to look up, cite and annotate a rule | skill `cr-lookup` (`cargo cr`) |
| How to build, test, bench and pass the commit gate; the XMage ratchet | skill `test-loop` |
| How to find and change code (LSP, ast-grep, rg as the fallback) | skill `code-search` |
| What blocks which cards | `cards/gaps.tsv` (`scripts/gaps.py`) |
| Cards left out on purpose | `docs/corpus/problematic-cards.md` |
| Granted abilities, the Commander variant, the stress catalog | `docs/architectures/granting-abilities.md`, `commander.md`, `stress-catalog.md` |
| The simulator as a web app (routes, data, the component kit); online play | `docs/architectures/web.md`, `multiplayer.md` |
| What happened in a past session | `docs/reports/` (dated records) |

`docs/archive/` holds superseded plans, drafts, opinions and old reports. They are records:
don't follow them and don't update them.

Section numbers of `v0.5.md` and `ir-v2.md` are cited from about 270 places in code. Never
renumber or delete a section; add to it or mark it.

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
  (`python3 -I scripts/coverage-map.py`) and update `docs/ROADMAP.md` if an item there closed.

## Searching and editing

- **Use Bash where it earns its place** (running things, computing, text search, bulk changes), not
  as the default. The owner follows the work live: prefer the tool that shows it most clearly.
- **Read with `Read`; edit with `Edit`/`Write`**, not Python, sed, `cat >>` or heredocs.
- **Code (Rust, TypeScript, Python): the `LSP` tool for symbols, `ast-grep` for code shapes and bulk
  rewrites, `rg` only as the fallback** (say when LSP or `ast-grep` failed). Cards (`.card`, `.sx`): the
  `LSP` tool too (`tcg-lsp`: forms, uses, "how is this sentence said?"), and
  `ast-grep --custom-languages allow --lang card` for shapes. **Never `rg`/`grep` on card files, Oracle
  text included**: `workspaceSymbol` finds a sentence. `rg` is the tool for text: `cards/raw`, rulings,
  docs, messages, `gaps.tsv`, `.svelte`. How, with patterns that work here:
  skill `code-search`. A hook enforces this (`.claude/hooks/better-tools.py`): it parses each Bash
  command and refuses programs not on its list, `rg` over code or cards, shell reads and edits of
  source files, heredocs into files and inline programs (`python3 -c`, `python3 - <<EOF`: Write a
  script to the scratchpad and run it), unless the command carries a `# why: <reason>`; at the start of a session, after a summary and for each subagent it
  says to load the LSP tool, which is deferred (ToolSearch `select:LSP`).

## Writing documents

- A plan, an opinion or a report is dated and becomes a record once acted on: move it to
  `docs/archive/` then, and carry what still holds into `docs/ROADMAP.md` or the design docs.
- Don't add a second place that says what the plan is. `docs/ROADMAP.md` is the only one.
- A form of the card language is documented where it is compiled: `//:` lines above its arm in
  `crates/tcg-lang/src/compile/` (shape, then meaning with its rules; `scripts/lang-ref.py`
  explains the convention). The gate requires it for the families already complete, and
  checks that `docs/language-reference.md` is up to date (regenerate it with
  `python3 -I scripts/lang-ref.py`). The card-conversion skill keeps only what needs judgement.
