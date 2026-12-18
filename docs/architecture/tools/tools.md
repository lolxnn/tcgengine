# Tools {#tools}

Status: **Built**, except the two sections marked Designed (`tools.query`, `tools.fragarach`). Written from the code on
2026-12-14. Covers `crates/tcg-cli`, `crates/tcg-cr`, `scripts/`, `.claude/`, `.config/`, `.github/`, the toolchain files.

What a person or an agent runs to build, check, inspect and change the project, and what each tool reads and writes.
The language's own tools (formatter, grammar, language server, reference generator) are in `language.tools.*`; the tests
and the gate's meaning are in `verification.*`; this file says where each tool is, what it is for, and which the gate runs.

## The workspace {#tools.crates}

Status: **Built**: `Cargo.toml`, `crates/*/Cargo.toml`. A file-by-file map is `docs/code-map.md` (hand-written "where is X"
index, then a generated list; the gate fails when the generated part is stale). It is linked, not copied here.

| Crate | Is | Depends on (workspace) |
|---|---|---|
| `tcg-base` | Deterministic foundations (`engine.foundations`); `no_std`, no dependencies | none |
| `tcg-derive` | `derive(Canon)`, a proc-macro | none (dev: `tcg-base`) |
| `tcg-ir` | The card IR, `no_std` | base, derive |
| `tcg-kernel` | The rules kernel (`engine.*`), `no_std`, no runtime dependencies | base, ir |
| `tcg-lang` | The card language: reader, prelude, compiler, formatter (`language.*`) | base, ir |
| `tcg-golden` | The golden game: one hash, native and wasm32 (`verification.*`); cdylib | base, ir, kernel |
| `tcg-harness` | Game runner, random agent, pools from `cards/raw`, XMage runner, property tests | base, ir, kernel, lang (dev: golden) |
| `tcg-play` | A play session for the page: readable decisions, replays, the pool bundle; cdylib, built to wasm | base, ir, kernel, lang, harness |
| `tcg-cli` | The `tcg` binary (`tools.cli`) | base, ir, kernel, harness, play, lang |
| `tcg-lsp` | The language server for `.card`/`.sx` (`language.tools.lsp`) | lang (+ `serde_json`) |
| `tcg-cr` | The `cargo cr` tool (`tools.cr`) | none (`regex`, `serde`, `serde_json`) |

```
base ──> ir ──┬──> kernel ──┬──> harness ──> play ──> cli
 derive ─┘     └──> lang ────┘
golden: base, ir, kernel      lsp: lang      cr: alone
```

Why this shape: the engine crates (`base`, `ir`, `kernel`) have no platform dependency so that they build for wasm32
and hash the same everywhere (`engine.foundations`); the kernel does not know `lang` (it knows the rules, no card
text), so a card is compiled by `lang` and handed to the kernel as IR. Everything that needs both (a game from card
files) lives in `harness`. `tcg-lsp` and `tcg-cr` depend on nothing of the engine on purpose: they must build and run
even when the kernel does not compile.

`tools/zed-card` (the editor extension, built for `wasm32-wasip2`) has its own `Cargo.toml` outside the workspace;
`tools/tree-sitter-card` is the grammar. The `web/` page is not a crate: it is built by `scripts/web.sh`
(`web.*`).

## The `tcg` command {#tools.cli}

Status: **Built**: `crates/tcg-cli/src/main.rs` (one `match` over the first argument; `USAGE` is the list), `src/verify.rs`.
Built with `cargo build --release -p tcg-cli`; scripts call `./target/release/tcg`.

By purpose, one line each (the language commands are in `language.tools.cli`: `check`, `fmt`, `ir`, `verify`):

| Group | Command | Reads / writes |
|---|---|---|
| The pool | `tcg pool` | prints each card of the pool (`cards/oracle`, via `tcg_harness::db`) with `playable` or `gated: why` |
| | `tcg set NAME` | reads set data; **writes** `cards/sets/NAME.md` (status table of a set) |
| | `tcg bundle` | **writes** `web/src/lib/assets/pool.bundle`, the simulator's card pool (`tcg_play::bundle`) |
| Playing | `tcg run [--seed N] [--stream S] [--log] [--checked]` | one random game; prints the outcome and the state hash; `--checked` runs the runtime invariants after every action (`engine.state.invariants`); `--log` prints the omniscient event log |
| | `tcg replay FILE` | replays a simulator replay file (`web.*`); prints the final state as JSON |
| | `tcg stuck --seed N [--tail K]` | replays a random game to the decision cap and prints its last K decisions: the way to look at a game that does not end |
| Measuring | `tcg bench [--games N] [--pool F] [--jobs N]` | decisions per second per core on random games; the gate's bench uses it with `scripts/bench-pool.txt` (`verification.bench`) |
| | `tcg fired [--games N]` | firing coverage: for each triggered ability, the games its card was in the ability's zone and the times it triggered; **writes** `target/coverage/fired.tsv`. Zero is a list to inspect, not a verdict (a random player may never set it up) |
| XMage | `tcg xmage [--only S] [--show] [--file F]` | runs `target/xmage/tests.sx` (made by `scripts/xmage-import.py`); **writes** `target/xmage/report.tsv`; `--file F` runs our own scenario file instead, no report; reads `scripts/xmage-disputed.txt` |
| The record | `tcg verify hash / record / gate / scenarios / xmage / stale` | `cards/verify/*.tsv`: append-only rows per card, one file per run (`cards/verify/README.md`; `verification.record`) |

Conventions: every command finds the repository from the working directory (`tcg_harness::repo_root`); a failing command
exits non-zero (`check`, `fmt --check`, `verify gate --check`, `replay`); a command that writes names what it wrote.
`tcg xmage` and `tcg fired` install a panic hook and catch panics per game or test, so one bad game is reported, not
fatal.

Trap: the module doc at the top of `main.rs` still reads "`tcg pool | run | bench`"; the `USAGE` string is the list.

## `cargo cr`: the Comprehensive Rules tool {#tools.cr}

Status: **Built**: `crates/tcg-cr/src/{lib,main}.rs`; alias `cr` in `.cargo/config.toml` (`run -q --release -p tcg-cr --`);
data in `docs/cr/cr.txt` (the rules text, pinned) and `docs/cr/annotations.json` (our notes). Skill: `cr-lookup`.

Why it exists: a rule number written from memory has been wrong before. Every rule number in code, tests, documents and
these architecture files comes from the tool (`cargo cr show RULE --brief`, which prints the parent rule as a breadcrumb
first, then the rule asked for).

| Command | Does |
|---|---|
| `show ID… [--brief]` | An entry with sub-rules, examples, our note and the tests citing it (an ID is a rule, a section or a chapter) |
| `search WORD… [--regex] [--in PREFIX] [--status S] [--glossary] [--limit N]` | Entries whose text, examples or note hold every word |
| `refs ID` | What a rule cites and what cites it |
| `term WORD…` | A glossary entry |
| `annotate ID [--status S] [--reasoning T] [--code PATH]… [--design REF]… [--tag T]… [--replace] [--clear]` | Writes our note on a rule; lists append unless `--replace` |
| `status [--status S] [--in PREFIX] [--tests]` | Notes by status; with `--tests`, tested rules that have no note |
| `check` | Notes on unknown or changed rules; test citations that are not in the CR. **Exits non-zero**: the gate runs it (and CI) |
| `rehash ID…` | Accept the current text of a rule whose change was reviewed |
| `reset` | Every note back to `needed`, code links dropped (done once, at the rewrite) |

Parsing: `Rules::parse` reads `cr.txt` on every run (about 0.1 s) into entries (rule, sub-rule, example, glossary term)
with parent, children and the rules each cites. It handles the text's quirks (a stray period, a missing period,
indented continuation lines, ranges with an en dash or a hyphen). Sub-rule letters skip `l` and `o`; two-letter
sub-rules exist.

Annotations: one note per rule: `status` (`needed`, `implemented`, `partial`, `gated`, `out-of-scope`), `reasoning`
(why, the pitfall, the ruling that settles it), `code` (paths), `design` (references to design documents), `tags`, and
`text_hash` (FNV-1a 64 of the rule's text). A changed rule makes its note **STALE** until reviewed and rehashed; this is
what makes a new CR edition a checklist instead of a silent drift. Notes are saved in CR order, pretty-printed, so diffs
are small. `coverage-map.py` reads `annotations.json` for its rules map.

The citing convention:

- A **test** cites the rules it checks with `/// CR: 601.2a-i, 509.1b (comment)` on, or up to four lines above, its `fn`.
  Ranges expand; text in parentheses is dropped. `scan_test_citations` reads every `.rs` under `crates/`; `show` and
  `status --tests` list the tests per rule; `check` fails on a citation that resolves to nothing.
- **Code** cites a rule in a comment next to the line that implements it, by number (as `engine.*` does). A note's
  `code` list is where a rule's implementation is named; after a module split, `scripts/repoint-cr-notes.py` points
  notes at the new files.
- **Design documents** cite sections by id (`// arch: engine.events.batch`); a note's `design` list holds such references.
- Update a rule's note in the same commit as the code or design change it describes.

## Scripts {#tools.scripts}

Status: **Built**: `scripts/`. Python scripts use only the standard library and run as `python3 -I scripts/NAME.py`
(`-I`: isolated, so a stray module in the working directory is never imported). Each has a docstring that is its manual.

### The gate and the loop {#tools.scripts.gate}

Status: **Built**: `scripts/check.sh`, `scripts/with-progress.py`, `scripts/file-sizes.py`, `scripts/card-lint.py`.

`scripts/check.sh` (tiers; each step has a time limit, a step over it is killed and reported; everything is appended to
`target/check.log`, which the progress row above the prompt reads). The tiers and what they check are in
`verification.gate`; here, only what it needs installed (`tools.machine`). Helpers: `with-progress.py` (shows a command's
"(921/1246)" count in `target/progress/`), `file-sizes.py` (warns about source files over the limit, listing those named
in `file-sizes-exceptions.tsv`; never fails), `card-lint.py` (mistakes that compile: a card whose code cannot mean its
Oracle text; a finding is fixed or excused with `; lint: RULE reason`).

| Run by the commit gate | Script |
|---|---|
| Code map and language reference up to date | `code-map.py --check`, `lang-ref.py --check` |
| Card lint, file sizes, card images present | `card-lint.py`, `file-sizes.py`, `scryfall-images.py --check` |
| XMage ratchet (skipped without `target/xmage/tests.sx`) | `xmage-ratchet.py` after `tcg xmage` |
| Golden native == wasm | `golden-wasm.mjs` |
| Bench against its baseline (fails below 85%) | `bench-baseline.txt`, `bench-pool.txt` via `tcg bench` |
| Page performance (when `web/` changed and a browser exists) | `page-perf.mjs`, `page-profile.mjs`, `page-baseline.txt` |

### Generated documents {#tools.scripts.generated}

Status: **Built**: the scripts in the table.

Never edited by hand; the gate fails when stale.

| Script | Writes |
|---|---|
| `code-map.py` | the generated part of `docs/code-map.md` (path, size, `//!` doc line, items of every source file) |
| `lang-ref.py` | `docs/language-reference.md`, `compile/signatures.rs`, `crates/tcg-lsp/src/forms.rs` (`language.tools.reference`); `lang-ref.py NAME` answers about one form |
| `coverage-map.py` | `docs/coverage.svg` and the numbers between the markers in `README.md` (cards, rules, gaps, keywords); run after a batch of cards or a new construct (`CLAUDE.md`) |

### Corpus, coverage and gaps {#tools.scripts.corpus}

Status: **Built**: the scripts in the table.

The corpus store is `target/corpus/` (git-ignored), built once from Scryfall's bulk files. Scryfall etiquette: bulk files
only, cached by `scryfall_bulk.py` (at most one metadata request a day), never one request per card.

| Script | For |
|---|---|
| `scryfall_bulk.py` | download and cache Scryfall bulk files in `target/scryfall/` |
| `corpus.py` | build `target/corpus/cards.jsonl` and per-set lists (the scope: `cards.*`) |
| `scryfall-import.py` | write `cards/raw/*.txt` and `cards/rulings` for a set or named cards |
| `scryfall-images.py`, `scryfall-token-images.py` | `cards/images.tsv`, `cards/token-images.tsv` |
| `gaps.py` | the gap registry `cards/gaps.tsv`: `sync`, `list`, `rank`, `loose`, `show ID`, `register FILE`, `merge` |
| `certain-gaps.py`, `gap-frequency.py`, `oracle-analysis.py`, `constructs.py`, `corpus-estimate.py`, `probe.py`, `backtest-predictors.py`, `forge-survey.py` | corpus analysis (what blocks cards, how common, what the language already offers); their records are in `docs/archive/` |
| `rank-status.py` | how much of the most-played cards is playable |
| Batches: `next-batch.py`, `batch-packets.py`, `batch-check.py`, `template-cards.py`, `blind-workspace.py`, `census-blind.py`, `sample-unchecked.py` | the conversion pipeline (`authoring.*`): pick a batch, write drafts, check a batch in one command, make a copy without a batch's cards for a blind second conversion, compare it, sample unchecked cards for audit |
| `verify-backfill.py` | one-shot, run 2026-12-02; kept as a record, not to be run again |

### XMage {#tools.scripts.xmage}

Status: **Built**: `scripts/xmage-import.py`, `scripts/xmage-ratchet.py`, `scripts/xmage-*.txt`.

`xmage-import.py` translates the Java tests of a sparse clone of `magefree/mage` (`target/xmage/repo`, only
`Mage.Tests/src/test/java/org/mage/test/cards`) into `target/xmage/tests.sx`; `tcg xmage` runs them;
`xmage-ratchet.py` (the gate) fails when a test of `xmage-pass.txt` stops passing or any test fails or errors unless it
is in `xmage-known.txt` (ours, with reason) or `xmage-disputed.txt` (XMage is wrong, with the rule). New passes are added
to `xmage-pass.txt` automatically: commit it with the change. The meaning of the ratchet is `verification.xmage`.

### Reports, the simulator and analysis {#tools.scripts.web}

Status: **Built**: the scripts named below.

- `reports.py` triages bug reports from the simulator's Report button (saved in `reports/` by
  `web/src/routes/api/report/+server.ts`, with
  the replay): `list`, `show REPORT`, `replay REPORT` (writes `target/report.replay` and prints the command that replays
  it to that moment), `done REPORT STATUS NOTE` (files it in `reports/done/`; STATUS is `fixed`, `not-a-bug`,
  `cant-reproduce` or `duplicate`).
- `web.sh` builds the engine to wasm, runs `tcg bundle`, copies `cr.txt`, compiles the messages, then runs the dev server
  (`web.sh`), the production build (`build`), `preview` or `serve` (`web.*`).
- `choice-audit.mjs` plays random games through the wasm session and checks every pending decision can be shown by the
  page; `online-e2e.mjs` plays a real WebRTC game between browsers with injected faults (not in the gate);
  `page-profile.mjs`, `page-perf.mjs` profile and gate the page's frame times; `net-usage.py` summarizes the online
  connection log (`web.online.tests`).

### Code structure {#tools.scripts.code}

Status: **Built**: the scripts named below.

- `split-module.py PLAN.json` splits a Rust module into a directory of submodules by moving items verbatim and refuses
  to write when an item is missing, unknown or listed twice; afterwards it checks that every non-blank line is still
  somewhere. A file past about 800 lines is split with it (a checked pure move, so a review need not read it).
  `repoint-cr-notes.py` follows it, for notes of `cargo cr`.
- `event-producers.py` lists the kernel sites that construct each event kind (a heuristic for the duplicated-path audit:
  an event with several producers is a suspect until each path is shown to carry the same properties).
- `card-grammar.sh` regenerates the tree-sitter parser (`language.tools.grammar`); the gate does not.

## Agent tooling {#tools.agent}

Status: **Built**: `.claude/settings.json`, `.claude/hooks/better-tools.py`, `.claude/skills/`, `.claude/tcg-plugins/`.

The owner follows the agents' work live and has asked repeatedly for the better tool, so the rules in `CLAUDE.md`
("Searching and editing") are enforced, for subagents too, not left to memory.

### The hook {#tools.agent.hook}

Status: **Built**: `.claude/hooks/better-tools.py`, registered in `.claude/settings.json` for `SessionStart`,
`SubagentStart` (both only print the instruction to load the deferred LSP tool, the tools above and the `# why:` rule) and
`PreToolUse` on `Bash` (the check). `python3 -I .claude/hooks/better-tools.py --selftest` runs its examples; add an
example when changing a rule.

It tokenizes a command into simple commands (pipes, `&&`, `;`, `$( )`, redirects, heredocs, `for`/`case`, tracking `cd`
and plain variables so a path is judged where it points) and checks each:

| Refused | Why |
|---|---|
| A program not on `ALLOWED` | an unknown command is a decision for the owner to see; a path to a program (`./target/release/tcg`, a project script) is allowed |
| `sg` in any form | one name in every command, `ast-grep`, so the owner reads what runs (owner's decision 2026-12-10); no `# why:` excuses it |
| `rg`/`grep` over Rust, TypeScript, Python, Haskell (fragarach's `src`, `app`, `test`, `harness`, `tracker`) | symbols are for the LSP tool, shapes for `ast-grep`; except one search: a form's name as the quoted string literal it is, inside `crates/tcg-lang/src/compile/` (owner's decision 2026-12-03). fragarach's grammar (`.gf`) has neither, so it is text: `rg` searches it, `Edit` changes it |
| `rg`/`grep` over `.card`/`.sx` files, Oracle text included | cards are code: the language server (`workspaceSymbol` for sentences, `findReferences` for a form) or `ast-grep --custom-languages allow --lang card` answer exactly |
| `cat`/`head`/`tail`/`sed`/`awk` on a source file (code, cards, docs, configuration) | `Read` shows it to the owner and handles ranges |
| `sed -i`, `perl -i`, a redirect or `tee` into a source file, a heredoc into a file | `Edit`/`Write` show the change |
| An inline program (`python3 -c`, `node -e`, a heredoc or a pipe into an interpreter) | a script in the scratchpad can be read and rerun; one the project keeps goes in `scripts/` |

Free (never refused): `rg`/`grep`/text tools on a pipe's output or on data (`.tsv`, `.txt`, `cards/raw`, rulings, docs,
`.svelte`), and anything on logs, task outputs, `target/`, `/tmp` and the scratchpad.

The exception: a `# why: <reason>` of at least two words at the end of the command excuses a **search** (the LSP tool can
fail) or an **unknown program**. It never excuses a read, an edit or an inline program, because `Read`, `Edit`, `Write`
and a scratchpad script always can do the job. A parser error in the hook allows the command and prints a note to stderr:
the hook must never block work by its own bug.

### Skills {#tools.agent.skills}

Status: **Built**: `.claude/skills/*/SKILL.md`. Each starts with a description that says when to use it; the skills keep
what needs judgement, and what a tool can generate it generates (`language.tools.reference`).

| Skill | For |
|---|---|
| `card-conversion` | Converting Oracle text to a card file, and deciding between forms; composition over vocabulary; quarantined cards; batches |
| `cr-lookup` | `cargo cr`: reading, annotating, and citing rules (`tools.cr`) |
| `code-search` | LSP, `ast-grep`, `rg`, `Edit`/`Write`: which tool for which question, with patterns that work in this repository |
| `test-loop` | Building and running tests (nextest, filters, `par_seeds`), the bench, the gate tiers, the XMage ratchet |

### Language servers {#tools.agent.lsp}

Status: **Built**: `.claude/tcg-plugins/plugins/tcg-lsp/.lsp.json` and `fragarach-hls/.lsp.json` (local plugins enabled
in `settings.json`), `crates/tcg-lsp`, `fragarach/bin/hls`.

The agent's LSP tool is deferred and loaded once per session (`ToolSearch select:LSP`). The repository's plugins define
two servers: `tcg-lsp` for `.card` and `.sx`, a project binary at `target/release/tcg-lsp` (build it
with `cargo build --release -p tcg-lsp`; it replaces itself with a rebuilt binary before the next message), and
`fragarach-hls` for `.hs`, the Haskell Language Server of fragarach's toolchain (`fragarach/bin/hls --lsp`; `hie.yaml`
maps each folder to its cabal component; the first answer takes about 20 s). The others
come from the machine's own Claude Code setup, not from this repository (`tools.machine` lists what must be installed):
rust-analyzer (`.rs`), typescript-language-server (`.ts`, `.mjs`, the `.svelte.ts` stores; no `.svelte` support: `rg`),
pyright (`scripts/*.py`, `fragarach/harness/*.py`). The language
server's requests are in `language.tools.lsp`.

Trap: the hook's start message and the skills must stay true to each other; a change to what the hook allows is a change
to `CLAUDE.md` and `code-search` in the same commit.

## Toolchain and a new machine {#tools.machine}

Status: **Built**: `rust-toolchain.toml`, `.cargo/config.toml`, `.config/nextest.toml`, `scripts/check.sh`, `web/package.json`,
`.github/workflows/ci.yml`.

Pinned: Rust `1.100.0` with `clippy` and `rustfmt` and the targets `wasm32-unknown-unknown` (the engine in the page)
and `wasm32-wasip2` (the Zed extension); upgrading is a deliberate commit, so local work and CI use one compiler.
Edition 2024; `cargo fmt --all` runs in the gate (it formats); `rustfmt.toml` holds the layout. Release builds only:
the release profile is `incremental = true`, except the bench, which builds into `target/bench` with
`CARGO_INCREMENTAL=0` (an incremental build's codegen units moved speed by 4% on a pure move).

A fresh machine needs:

| Needed | For | Missing means |
|---|---|---|
| `rustup` (reads `rust-toolchain.toml`) | everything | no build |
| `cargo-nextest` (`cargo install cargo-nextest --locked`) | the gate's tests, `.config/nextest.toml` (a test slow at 15 s, killed at 60 s; profile `deep` at 10 min) | the gate falls back to `cargo test` with no per-test kill |
| `ast-grep` (CI pins `@ast-grep/cli@0.51.3`) and a C compiler (`cc`) | the grammar test and structural search over cards (`sgconfig.yml` loads `target/tree-sitter-card/card.so`) | the grammar test fails; the hook sends agents to a tool they do not have |
| `rust-analyzer` (`rustup component add rust-analyzer`) | the Rust LSP | the plugin exits 1 (the rustup proxy exists without it) |
| Node, `typescript@6` and `typescript-language-server`, `pyright` (global npm) | the TypeScript and Python LSP (TypeScript 7 has no `tsserver.js`) | no LSP for those files |
| Node and the packages of `web/package.json` (`npm --prefix web install`) | the page, `golden-wasm.mjs`, `test:net` | no page; the gate's golden step needs `node` |
| Chromium (`$CHROME`) | the page-performance step | the step is skipped |
| `tree-sitter` CLI (`npm i -g tree-sitter-cli`) | only to regenerate the card grammar (`card-grammar.sh`); the parser source is committed | nothing, unless `grammar.js` changes |
| `timeout` (`brew install coreutils` on macOS) | the time limit CLAUDE.md puts on every run (`check.sh` itself uses a `perl` alarm) | commands without a limit |
| XMage sparse clone in `target/xmage/repo`, then `scripts/xmage-import.py` | the XMage ratchet | the gate **skips the ratchet silently**: check `tcg xmage` matches the count in `docs/ROADMAP.md` |
| `duckdb` CLI (pinned version) | `tcg query` (`tools.query`, Designed) | not built yet |
| fragarach's toolchain in `.toolchain/` (`tcg fragarach setup`: GF, GHC, cabal, HLS, uv and the venv; about 6 GB, each download checked by sha256; `SKIP_HLS=1` leaves out the editor server). Optional, as the XMage clone is | fragarach: `tcg fragarach build` and `measure`, the gate's fragarach step, the Haskell LSP | the gate **skips the fragarach step loudly**; no Haskell LSP |
| The Scryfall bulk files (`python3 -I scripts/corpus.py`, once: `default_cards` and `oracle_cards`) | `tcg fragarach measure` reads the cached files and never downloads (`scryfall_bulk.cached_path`) | measure stops at its first step, naming the script |

CI (`.github/workflows/ci.yml`) is narrower than the gate: `cargo fmt --check`, clippy, `cargo test --workspace --release`
(with the pinned golden hash on Linux and macOS), `cargo cr check`, and the wasm32 build and golden comparison. It does not
run the card lint, language reference, code map, card layout, verification record, XMage ratchet or bench: those are the
local gate's (`verification.gate`).

## `tcg query` {#tools.query}

Status: **Designed**: decided 2026-12-14, owner's decision D8 in `docs/archive/opinions/2026-12-14-fragarach-merge.md`. Not built.

SQL over all the project's data, for the whole project (not only fragarach): the corpus, `cards/gaps.tsv`, the
verification record (`cards/verify/*.tsv`), the XMage report (`target/xmage/report.tsv`), batch lists (`cards/sets/`),
`fired.tsv`, and fragarach's measurements.

Decided:

- The engine is the **DuckDB command-line binary** (v2.0.1 on the owner's machine), pinned in the new-machine setup.
  No Python package and no Rust crate: the project gains no dependency to build.
- **One file of named views** over the files as they are in git or `target/`. It is also the documentation of the data:
  a view's name and columns say what a file holds.
- **Read-only.** The TSV and JSONL files stay the data; DuckDB is how they are queried. Nothing is written back.
- `tcg query "select …"` is the entry. The hook lets it through (today `tcg` is not on its `ALLOWED` list, only a path to
  the binary is, and `duckdb` is not either: the change is part of building this).
- A number in a report cites its query (`CLAUDE.md`: a number comes with the query or command that produced it).
- It replaces fragarach's own `bin/q` and `harness/q.py` (D7).

Decided in the slice-2 review (owner, 2026-12-14): the views live in **`tools/query/views.sql`**, one view per data
source, named after it (`cards`, `gaps`, `verify`, `xmage`, `reports`, ...); the DuckDB version is pinned in
**`tools/query/VERSION`** (2.0.1 today), and `tcg query` refuses to run with another version. Column naming within a
view follows the file it reads.

## `tcg fragarach` {#tools.fragarach}

Status: **Designed**: decided 2026-12-14, owner's decision D3 in `docs/archive/opinions/2026-12-14-fragarach-merge.md`.
Built in part: `setup`, `build`, `measure` and `draft` (`crates/tcg-cli/src/fragarach.rs`, running `fragarach/bootstrap.sh`,
`bin/build-grammar` with `bin/build-passes`, `run.sh`, and `bin/draft`); not `say`. `draft OID...` takes oracle ids and
reads the build of the last `measure` (2026-12-18, `fragarach.tiers`); `scripts/batch-packets.py` calls it for a batch. The gate runs `bin/build-grammar`,
`bin/build-passes` and `bin/laws` directly (`verification.gate`). On Linux x86_64, 2026-12-18, `measure` took about 21
minutes, against the 11 minutes of the usage text (not yet timed on a quiet machine).

The one entry to the Oracle-text compiler once it lives in this repository (`fragarach/`, D1; design in `fragarach.*`):
a `tcg` subcommand with `setup`, `build`, `draft`, `measure` and `say`, which runs the Haskell binary and the Python
harness. It replaces fragarach's five executables, `run.sh` and its bootstrap scripts; the pins move to
`fragarach/toolchain.json`.

Decided: the subcommand names; that build products, drafts and measurements go to `target/fragarach/` (git-ignored); that
a draft is written as `target/fragarach/drafts/<slug>--<oracle_id>.card` and formatted by `tcg fmt`; that the commit gate
runs an agreement step, skipped without the toolchain (D5), as it skips the XMage ratchet.

Not decided or not built: each subcommand's flags and output. The toolchain on a new machine: `tools.machine`. The
meaning of the draft tiers and the authoring flow is `authoring.*`.
