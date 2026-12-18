# Verification {#verification}

Status: **Built**, written from the code on 2026-12-14, except `verification.agreement` (**Designed**). Covers the tests
(`crates/*/tests/`, `crates/tcg-harness/`, `crates/tcg-golden/`), `scripts/check.sh` and the scripts it runs,
`.config/nextest.toml`, `.github/workflows/ci.yml`, `cards/scenarios/`, `cards/verify/`.

What makes a change safe to commit. Four outside checks sit behind the unit tests: random games with the runtime
invariants on, scenarios written from Oracle text, XMage's tests translated, and hashes pinned across machines. One
script, `scripts/check.sh`, runs them in an order that fails cheap checks first. This file says what each guards, what
its limit is, and how a failure is judged.

Where other files pick up: the invariants themselves, `engine.state.invariants`; hashes of cards, `language.normal.*`;
the verification record's meaning for a card, `cards.*`; how a card is checked on its way in, `authoring.*`; the
commands (`tcg`, `cargo cr`, the scripts), `tools.*`.

## The rule behind it {#verification.principle}

Status: **Built** (a standing rule: `CLAUDE.md`).

Nothing is checked by the thing it checks. A card is judged by scenarios written without reading the card's code
(`verification.scenarios`), the engine by tests written by someone else (`verification.xmage`), the rules by random play
against independent invariants (`verification.random`). XMage is a strong outside check, **not the specification**: the
Comprehensive Rules decide (`verification.xmage.judging`). A test is never made to pass by special-casing the engine.

Every run has a time limit. A step that runs past it is killed and reported, not waited out: a test over a minute is
stuck, so stop and diagnose.

## Where the tests are {#verification.layout}

Status: **Built**.

| Where | What | Notes |
|---|---|---|
| `#[cfg(test)]` modules in `crates/*/src/` | unit tests of one module (the RNG's reference vectors, the arena, the reader, ...) | cheap, no card pool |
| `crates/tcg-base/tests/`, `tcg-derive/tests/`, `tcg-kernel/tests/k1.rs` | SipHash vectors (`siphash128.txt`), the derive macro, the first kernel exit tests | |
| `crates/tcg-lang/tests/` | the language: `lang` (compile), `format` and `lossless` (the formatter changes layout only), `grammar` (the card grammar read against the whole corpus with `ast-grep`, so it needs it installed; CI installs it), `strict_options`, `unread_names`, `x_defined` (compiler checks as tests) | |
| `crates/tcg-lsp/tests/server.rs`, `tcg-play/tests/` | the language server; the simulator's session, inspection and profile | |
| `crates/tcg-harness/src/lib.rs` | not tests: the card pool, the random agent, `Driver`, `scenario*`, `par_seeds` (`verification.random`, `verification.scenarios`) | |
| `crates/tcg-harness/tests/it/*.rs` | **one test binary** (`main.rs` lists the modules: one link, not one per file); about 1,100 tests (`#[test]` count over `crates`, 2026-12-14: harness 1133 of 1262) | below |
| `crates/tcg-harness/src/xmage.rs` | the scenario runner (`verification.xmage.runner`) | |
| `crates/tcg-golden/` | the golden game (`verification.golden`) | |

The harness tests are named for what they pinned, not what they test: `k2`..`k9_*` (the kernel's milestones), `forms_*`,
`gap_round_*` (a round that closed gaps), `step6_invariants`, `properties`, `commander`, `k8_multiplayer`, ... A test is a
Rust function that builds a game from named cards, drives it and asserts. Each carries `/// CR: 704.3, 101.2` lines:
the rules it covers, which `cargo cr` reads to say which rules have tests (`verification.cr-check`).

Two ways to write a game test:

- `scenario(Spec, Spec)` / `scenario_n(Vec<Spec>, Options)` start a game with named cards in named zones, at the first
  player's precombat main phase, and return a `Driver` (`cast`, `activate`, `pay`, `pass_until`, `answer`, `find`). The
  driver goes through the public protocol only (`engine.api.protocol`): it can answer only what is legal, and panics
  otherwise. `scenario_with` adds invented `CardDef`s (compiled from an inline source) for a rules test that needs a card
  shape no printed card has.
- The `.sx` scenarios (`verification.scenarios`), for cards.

A scenario test compiles only the cards it names (`named_pool`: files whose stem starts with the card's slug, plus the
five basic lands). The whole pool costs most of a second, and every test is its own process. A name with no file falls
back to the whole pool.

`Driver::start` turns the runtime invariants on (`set_checked(true)`): every scenario and every `.sx` test runs checked.

## nextest {#verification.nextest}

Status: **Built**: `.config/nextest.toml`; `scripts/check.sh` uses it when `cargo nextest` exists, `cargo test` otherwise.

Every test is its own process, all in parallel. Profile `default`: a test is reported slow at 15 s and **killed at 60 s**
(`slow-timeout = 15s, terminate-after = 4`), `fail-fast = false` (a run lists every failure), failures only in the
output. Profile `deep` (`-P deep`): 60 s period, killed at 10 minutes, because the checked random games at many seeds are
long on purpose.

Why per-process and a kill: a stuck test (a game that loops) fails by itself within a minute instead of holding the gate
until its step limit; a test that takes a minute is a bug to find, not a number to raise. Release only: a debug build
compiles everything a second time and leaves the release artifacts stale.

Limits to know:

- Without nextest, `cargo test` has no per-test kill. The gate's step limit is then the only guard; put `timeout` around it.
- CI (`.github/workflows/ci.yml`) runs plain `cargo test --workspace --release`, **not** nextest, and not the XMage
  ratchet, the verification record, the bench or the card layout. The gate is local; CI is the cross-platform check
  (x86-64 and aarch64 runners, so the pinned golden hash is verified on each), clippy and `fmt --check`, `cargo cr check`,
  and the wasm32 build with the golden comparison.
- `--ignored` tests (the hidden-zone capture) run only when asked, in `deep`.

## Random games {#verification.random}

Status: **Built**: `crates/tcg-harness/src/lib.rs`, `tests/it/properties.rs`, `commander.rs`, `step6_invariants.rs`.

`random_response` is the agent: one legal response at random, with biases that keep a game finite (pass three times in
four with something on the stack; `Cancel` one time in sixteen; `Done` in a mana payment only once the pool covers what
is owed). Each bias answers a game that never ended (a free repeatable ability; a mana-neutral ability paying for
itself), and says so in a comment. The rules leave a loop to the players (no loop detection:
`engine.api.limits`), so the agent is what stops it. `play_out` plays to the end and panics past `MAX_DECISIONS`
(100,000) so that a loop fails at once naming its last decisions.

`random_setup[_n]`: 40-card decks, 17 lands and 23 spells (any land of the pool, not only basics) drawn at random from the
playable, non-generated cards of the whole pool; `random_commander_setup`: each player a random legendary creature as
commander and 99 cards made by repeating that player's random 40-card deck (decks not checked: the pool can't build
singleton decks of every identity). Setup data takes the player count and options: games with 2 to 6 players, under
each attack option (`Multiple`, `Left`, `Right`), with players conceding at random moments.

What the property tests assert, per seed:

| Test (`properties.rs`) | Asserts |
|---|---|
| `random_games_terminate_and_conserve_cards` | an outcome; none ends on a default limit; the number of physical cards never changes at any step |
| `random_games_with_any_number_of_players` | the same for 2-6 players with concessions; and `from_replay(g.replay())` gives the same `full_hash` |
| `snapshot_resume_*` | a clone taken at every decision, played on, ends with the same hash (a snapshot is complete) |
| `replays_round_trip_and_detect_tampering` | a replay reproduces the game; changing the seed is rejected |
| `invalid_responses_change_nothing` | a wrong response or decision id errors and leaves `full_hash` unchanged |
| `spectators_never_see_hidden_cards` | a spectator's view has no hand card; the player's own are visible |

The three random-game tests (`random_games_*`, `replays_round_trip_*`) run checked (`set_checked(true)`), so a random game
also exercises every runtime invariant; the snapshot, invalid-response and spectator tests do not. A panic from
inside a kernel check doesn't know its seed; `par_seeds` adds it.

### `par_seeds` and `TCG_SEEDS` {#verification.random.seeds}

Status: **Built**: `lib.rs` (`par_seeds`, `par_seeds_on`), each test file's `seeds(default)`.

`par_seeds(0..n, |seed| ...)` runs the closure for each seed on all hardware threads (scoped threads, seeds dealt
round-robin) and returns the results **in seed order**, so the outcome equals a sequential loop's. A panic in a seed is
re-raised as `seed N: message`. The engine stays single-threaded: each game is whole on one thread; only independent
games run side by side. `.sx` scenarios use it too (one test per thread).

The number of games is the test file's own `seeds(default)`: 30 (a few for the multiplayer test, which caps its turns at
24 and its seeds at 20 per player count), or the environment's `TCG_SEEDS`. The gate sets 150; `deep` sets 1000 by
default. Iterate at the default.

Trap: a test that plays random games must set its own limits and never read a deadline from the clock. Determinism is
the point: a failure is reproduced by its seed alone (`tcg run --seed N --stream 3 --checked`: the property tests use
agent stream 3, the replay test 5, `tcg run` defaults to 1; `tcg stuck --seed N` replays a game
that doesn't end and prints its last decisions; `tcg fired` reports which triggered abilities random games ever fired).

## Scenarios {#verification.scenarios}

Status: **Built**: `cards/scenarios/*.sx` (121 files, 2026-12-14; `cards/scenarios/README.md` is the author's guide),
`crates/tcg-harness/tests/it/scenarios.rs`.

A scenario is a small scripted game with the exact result derived **before** it is run, from the Oracle text
(`cards/raw`), the rulings (`cards/rulings`) and the rules (`cargo cr`), by an author who has **not** read the card's
`.card` file. That is the point: the card is checked from outside. A scenario tests one sentence of the text or one
ruling, and prefers a case where a plausible wrong card differs ("up to", "another", "you may", whose creature, which
zone, a target that became illegal, zero of something).

`card_scenarios_pass` reads every `.sx` file, runs each `(test ...)` form in parallel under the **Scenario** dialect, and
fails listing every form that isn't `Pass`. An `Ambiguous` result fails there (it passes silently under XMage): script
the targets. `runner_forms_fail_when_wrong` pins the runner itself: each assertion form must fail, with exactly one
reason, when what it states is wrong (an assertion that can't fail tests nothing).

A failing scenario is judged by the rules: the card, the engine, the runner or the scenario is wrong. Only a scenario
that is itself wrong is changed, with the reason said; one the runner can't express is left out and reported.

While writing: `./target/release/tcg xmage --file cards/scenarios/FILE.sx --show [--only NAME]` (no report is written).

## The runner and its dialects {#verification.xmage.runner}

Status: **Built**: `crates/tcg-harness/src/xmage.rs` (`run`, `run_full`, `Dialect`, `Outcome`, `parse_assert`,
`eval_assert`), `crates/tcg-cli/src/main.rs` (`tcg xmage`).

One runner reads both XMage's translated tests and our scenarios: the same S-expression form, so a scenario can be
promoted or compared without translation.

```
(test "NAME"
  (player A (hand ..) (battlefield ..) (graveyard ..) (exile ..) (library ..) (no-library) (commander ..))
  (action TURN STEP PLAYER cast|land|activate|attack|block|wait|turn-face-up|cant-attack|check ..)
  (choice P ..) (target P ..)   (assert ..)   (stop TURN STEP))
```

Players are `A` to `H` in turn order (A is `P0` and starts), as many as the highest named, at least two. Zones are set
exactly: no shuffle, no opening hands (`Options::scenario`); the library is the listed cards on top (the last on top) over
filler (40 Mountains; 30 Plains for `scenario()`), unless `(no-library)`. An action is performed when its player has
priority or declares at that turn and step; costs are paid with what the player has; a scripted answer (`choice`,
`target`) is queued per player and spent in the order asked. An action scheduled after `stop` fails the test.

The script says *what* happens; the engine decides legality. The forms (their meaning is in `cards/scenarios/README.md`
and in the doc comments of `xmage.rs`; `cards/scenarios/runner-forms.sx` and `runner-2-forms.sx` hold one case of each):
actions above; answers `(choice P "a" "b" | done | 3 | (player C) | (planeswalker "X") | yes | no)`; assertions on
zones, life, P/T, counters, tapped, types, the stack, mana value, library (`library`, `library-at`), player counters, the
winner (`won`, `lost`, `draw`), who was asked (`asked`, `asked-order`), `monarch`, `day-night`, `command`,
`commander-damage`. Assertions also work as mid-game `check`s.

**Dialects** decide only what an *unscripted optional choice* gets:

| | `Dialect::Xmage` (`target/xmage/tests.sx`) | `Dialect::Scenario` (`cards/scenarios`, `tcg xmage --file`, `tcg verify scenarios`) |
|---|---|---|
| optional choice of objects ("you may cast", a search, "up to one" target) | the first object, as XMage's test player does | stops (`Done`): finds nothing, casts nothing, leaves the target unchosen |
| cards put on top in any order (401.4) | the order offered | keep their current order |

Why: an XMage test was written against a player that takes defaults; ours is written by someone stating every pick, so
a missing pick is a hole in the scenario, not something to guess. Hence the rule "state every pick".

Decision log: every decision is logged as `asked: turn step player label -> answer` (label from the decision's kind and
reason in kebab case: `sacrifice`, `discard`, `order-top`, `target`, `may`, ...). A **question** is a run of decisions of
the same player and label (a sacrifice of two is one). Scripted answers never used are kept: `--show` prints them as
`UNUSED`, and the run summary counts them; reported, never failing. `TCG_XMAGE_TRACE=1` adds every decision and
answer; `TCG_XMAGE_LOG=1` adds the event log.

### Outcomes {#verification.xmage.outcomes}

Status: **Built**: `xmage.rs` (`Outcome`), `crates/tcg-cli/src/main.rs` (the `xmage` arm, `disputed`).

`tcg xmage` writes `target/xmage/report.tsv` (`test`, `status`, `detail`) and prints a summary.

| Status | Meaning | Fails the ratchet? |
|---|---|---|
| `pass` | every assertion held | no (it is added to the pass list) |
| `fail` | an assertion or a scripted action failed | **yes**, unless in `xmage-known.txt` |
| `error` | the run didn't reach its stop point (a decision limit), or panicked (the message and place are kept) | **yes**, unless in `xmage-known.txt` |
| `ambiguous` | it failed after the runner guessed a choice the test leaves to XMage's player (a target with no scripted answer) | no: not a disagreement until the guess matches |
| `disputed` | it failed and is listed in `scripts/xmage-disputed.txt` | no |
| `missing` | a card of its players isn't playable (all listed, in order; the sole-blocker count feeds the "most-wanted missing cards" line) | no |
| `unsupported` | the translator couldn't express a part (`(unsupported "why")`) | no |

`disputed` is applied to a `fail` only: a disputed test that starts to pass is just a pass. A test in the pass list
that becomes `disputed`, `ambiguous` or `missing` is **lost** (it must be `pass`).

## The XMage import and ratchet {#verification.xmage}

Status: **Built**: `scripts/xmage-import.py`, `scripts/xmage-ratchet.py`, `scripts/xmage-pass.txt`,
`scripts/xmage-known.txt`, `scripts/xmage-disputed.txt`.

XMage (`magefree/mage`, MIT) has thousands of card tests written from real games by its community: set up a board,
script casts and choices by turn and step, stop, assert. They are an oracle written independently of us.

**Import.** `scripts/xmage-import.py [REPO] [OUT]` translates the Java test methods of two-player (and more) classes of a
sparse clone at `target/xmage/repo` (only `Mage.Tests/src/test/java/org/mage/test/cards`) into
`target/xmage/tests.sx`, one `(test "File.java::method" ...)` each. A method using anything it can't express is written
with `(unsupported "why")` so the runner counts it instead of guessing. The clone and the file are in `target/` (not
committed): **without `tests.sx` the gate skips the ratchet silently** (`verification.gate`), as it skips a step whose
toolchain is missing. A fresh machine needs the clone (`tools.*`).

**Run.** `./target/release/tcg xmage` (about 4 s: `time` on 2026-12-14, 1,960 tests run). `--only S` (names containing S), `--show` (reasons, the
decision log of a failure, `UNUSED` answers), `--file F` (ours, Scenario dialect, no report). `scripts/xmage-pass.txt`
(about 1,900 tests) is the ratchet's memory.

**Ratchet.** `scripts/xmage-ratchet.py` reads the report and:

1. fails if a test in `xmage-pass.txt` is not `pass` now (**lost**);
2. fails if any test is `fail` or `error` and not in `xmage-known.txt` (**bad**);
3. prints each known failure with its reason on every run, and a known failure that now passes (delete its line);
4. if neither failed, rewrites `xmage-pass.txt` with every test that passes now (it only grows). **Commit it with the change.**

Files, each `TEST<TAB>REASON` with `#` comments: `xmage-pass.txt` (names only); `xmage-known.txt` (42 entries: our bug
not yet fixed, the reason says engine or runner); `xmage-disputed.txt` (the rule that XMage contradicts).

### How a failure is judged {#verification.xmage.judging}

Status: **Built** (the policy: `CLAUDE.md`, `scripts/xmage-ratchet.py`).

A failing XMage test is a triage item, not a verdict: the translation, the test's assumptions about XMage defaults, the
runner, a card, or the engine can be wrong. Judge it against the Comprehensive Rules (`cargo cr`), reading the
decisions (`tcg xmage --only NAME --show`). Then exactly one of:

| Verdict | Action |
|---|---|
| our bug (engine, a card, the runner, the translator) | fix it (in the class: the compiler, kernel or prelude, never keyed to the test or the card) |
| our bug, not fixed now | `xmage-known.txt`: `TEST<TAB>reason`. Allowed, listed on every run; delete the line when it passes |
| XMage is wrong, or tolerates something illegal | `xmage-disputed.txt`: `TEST<TAB>rule and reason` (the rule number from `cargo cr`, and the ruling when there is one) |

Never special-case the engine to pass a test. The disputed list is short on purpose (8 entries): each entry is a claim
about the rules the owner can read. Examples of what it holds: XMage caps a player's tokens at 500 (701.7a sets no
limit); XMage expects an older token name (111.4).

Conversion order follows XMage too: cards are converted in the order of the tests they unlock (`tcg xmage` prints the
most-wanted missing cards; a card that is the only one missing from a test comes first). After converting a card, run the
tests that name it.

## The gate {#verification.gate}

Status: **Built**: `scripts/check.sh`.

`scripts/check.sh TIER`. Every step is timed, runs under a time limit (a perl alarm kills its process group, exit 124 =
"TIME LIMIT"), prints a heartbeat every 15 s, stops the script on its first failure, and is appended to `target/check.log`
(`tail -f` follows it; a progress row above the prompt reads it). `scripts/with-progress.py` wraps the counted steps
(nextest's "(921/1246)"). Do not edit `check.sh` while it runs.

**Commit only when `scripts/check.sh commit` itself exits 0**: read the exit code, never grep for "green".

### Tiers {#verification.gate.tiers}

Status: **Built**.

| Tier | When | What |
|---|---|---|
| `quick [FILTER]` | while iterating; seconds | build the CLI (300 s); `tcg check` on the changed `cards/oracle/*.card` per `git status` (120 s; any line other than `playable` fails); the harness tests matching FILTER under nextest (300 s; 30 random games, the default) |
| `commit` | before every commit | the steps below |
| `deep [SEEDS]` | on demand, in the background | the checked random games at SEEDS (default 1000), then the hidden-zone captures |
| `bench [--save]` | a speed question | `verification.bench` |
| `page [--save]` | the page changed | build the page, then its performance (`web.*`) |

### The commit tier, in order {#verification.gate.commit}

Status: **Built**. Limits are the step's own, in seconds.

Cheap checks first: they fail in a second instead of after the tests.

| # | Step (limit) | Guards | Failure means |
|---|---|---|---|
| 1 | code map up to date (30) `scripts/code-map.py --check` | `docs/code-map.md` matches the files | run `python3 -I scripts/code-map.py` |
| 2 | language reference up to date (30) `scripts/lang-ref.py --check` | `docs/language-reference.md` matches the `//:` lines of the compiler; the families already complete are fully documented | run `python3 -I scripts/lang-ref.py`, or document the form |
| 3 | card lint (30) `scripts/card-lint.py` | `verification.lint` | fix the card, or `; lint: RULE reason` |
| 4 | file sizes (30) `scripts/file-sizes.py` | a **warning only**: non-test source over 1,200 lines not in `file-sizes-exceptions.tsv` | split it (`scripts/split-module.py`), or except it with a reason |
| 5 | card images (30) `scripts/scryfall-images.py --check` | every card has a row in `cards/images.tsv`, or the simulator draws a face | run the script (bulk file, no per-card request) |
| 6 | fmt (60) `cargo fmt --all` | **formats** the tree (it does not check); a changed file is then part of the commit | |
| 7 | card layout (300) `tcg fmt --check cards` | cards, the prelude and scenarios in the canonical layout (`language.*`) | `tcg fmt cards` |
| 8 | verification record (60) `tcg verify gate --check` | `verification.record` | `tcg verify gate --write`, commit `cards/verify/` |
| 9 | clippy (400) `--release --workspace --all-targets -D warnings` | no warnings | |
| 10 | page types (120), net convergence (120): only when `web/src`, `messages`, `vite.config.ts` or `package.json` changed | `svelte-check`; simulated peers through every fault end on the same history (`web.*`) | |
| 11 | tests, 150 random games (600) nextest (`TCG_SEEDS=150`), whole workspace | everything in `verification.layout`; the golden hash pin | |
| 12 | cr check (120) `cargo cr check` | `verification.cr-check` | |
| 13 | xmage ratchet (120), **skipped without `target/xmage/tests.sx`** | `verification.xmage` | judge the failure |
| 14 | fragarach (900): `fragarach/bin/build-grammar`, `build-passes`, `laws`; **skipped, loudly, without `.toolchain/`** | the grammar and the Haskell passes build; the IR's 27 laws hold (`test/Laws.hs`, no card data). About 5 s warm, about 6 minutes the first time | fix the grammar or the passes |
| 15 | golden native == wasm (400) | `verification.golden` | |
| 16 | bench (no step limit; its own function) | `verification.bench` | |
| 17 | page performance: only when the page changed, and `chromium` and `vite` are present | frames over 50 ms vs `scripts/page-baseline.txt` | |

Skipped silently: the page steps (without `web/node_modules` or a browser) and the ratchet (without the translated
tests). Skipped loudly: the fragarach step prints `⚠ … SKIPPED` without its toolchain. The golden step is never skipped:
a missing wasm target fails it. A gate should say what it skipped; the opinion
of 2026-12-14 asks for "loud" skips for the agreement ratchet (`verification.agreement`).

`deep` uses nextest's `deep` profile: the random tests (`properties::random`, `commander::random`, `step6_invariants`)
at SEEDS seeds (3000 s), then `step6_invariants::hidden_zone` with `--run-ignored only --no-capture` (3000 s): invariant
4's captures of a reference to a moved object in a hidden zone, printed with their counts for a judgement by the rules
(400.7j speaks of public zones).

### Decided changes to the gate {#verification.gate.designed}

Status: **Designed**, owner, 2026-12-14 (review of this folder). Not built.

- **No card names in code.** A step that refuses a card name or a gap id in lines added under `crates/`
  (`principles.classes`); examples in comments are allowed where the rule says so.
- **The bench gets a step limit** (about 120 s), like every other step.
- **CI runs the cheap steps too**: card lint, the code map and language reference checks, the card layout and the
  verification record, beside what it runs now (fmt as a check, clippy, tests, `cargo cr check`, golden wasm).
- **Skips are loud**: a skipped step prints `SKIPPED: reason` and is counted in the summary (the XMage ratchet, the page
  steps, and the agreement ratchet when it exists).

## The lint {#verification.lint}

Status: **Built**: `scripts/card-lint.py`.

Mistakes that compile and run but cannot mean the Oracle text. Each rule is a mistake a review once found in a converted
card, written as a pattern with the rule that decides it (a for-each outside `together` where the text says one action,
101.4; a status read on a trigger whose source has left, 603.4; `:any-number` with `:min`, 115.6; ...). A finding is judged by a
person: fix the card, or add `; lint: RULE reason` to it when it is right. The rule list is in the script's docstring; a
mistake found in review becomes a rule there, which is how a class is fixed once for every card (the escape rule's
mechanical half: `authoring.*`).

## The verification record {#verification.record}

Status: **Built**: `cards/verify/`, `crates/tcg-cli/src/verify.rs` (`tcg verify`).

What a card has been through, one row per card per check run, append-only TSVs (`cards/verify/README.md` has the columns,
the results and the error classes; the meaning for the corpus is `cards.*`). The gate's part: `tcg verify gate --check`
fails when a card's **current hash** (`language.normal.card-hash`: the normal form of the card and the prelude
keywords it names) has no gate row, or a row of the record is invalid (an unknown check, result or class is refused).
After changing a card, the prelude or the IR, run `tcg verify gate --write` and commit the new file. Layout and comments
do not change a hash (`verify_hashes.rs` mangles a sample of cards and every blind file and checks the hash and the corpus
version are unchanged by it and by `tcg fmt`).

The mechanical checks that write rows: `tcg verify scenarios` (runs `cards/scenarios`; a row only when a result or hash
changed), `tcg verify xmage` (from the report), `tcg verify stale` (rows whose card changed since; for blind and audit
rows, the kernel commits since that touched a form the card uses: a ranking for re-audit, not a verdict).

## `cargo cr check` {#verification.cr-check}

Status: **Built**: `crates/tcg-cr/src/main.rs` (`check`).

Two things must match the pinned Comprehensive Rules (the output prints its date): every **note** (our status and
reasoning for a rule, `cargo cr annotate`) names an entry that exists and whose text hash is the one recorded when the
note was written; and every rule cited by a test (`/// CR: ...` lines) exists. A rules update that changes a rule
makes its notes fail until someone reads the new text and runs `cargo cr rehash RULE`; a renumbered or removed rule is
listed. This is what keeps rule numbers in the code from rotting. Rule numbers are written from `cargo cr`, never from memory.

## Golden hashes and native == wasm {#verification.golden}

Status: **Built**: `crates/tcg-golden/`, `scripts/golden-wasm.mjs`, `tests/it/properties.rs` (`golden_hash_is_pinned`).

The golden game is a fixed setup of invented cards (defined in the crate: wasm has no filesystem) played by a fixed
random agent (seed 2026). Its `full_hash` must be the same on x86-64, aarch64 and wasm32: this is the proof of
`engine.foundations` (no floats, no `usize` in an encoding, no map order). Three places guard it:

- `golden_hash_is_pinned` asserts the hex digest. **If a change is intentional** (a new field in the state, a new logged
  event), re-pin there and nowhere else, with a dated comment saying what changed. A re-pin is a decision: the previous
  hash must come back when the new field is removed. An unintended change is a determinism bug.
- The gate step builds `tcg-golden` for `wasm32-unknown-unknown`, runs it native (`cargo run -p tcg-golden`) and under
  node (`scripts/golden-wasm.mjs` instantiates the module and reads `golden_word(0..4)`), and compares the two strings.
- CI: the pin runs in `cargo test` on both OSes (x86-64 and aarch64); the wasm32 build and native == wasm comparison run
  once, in the `wasm32` job on Linux.

The pin is the whole state hash: any rules-visible change to `Core` shows here. That is its purpose and its cost, so a
change to hashed state is always a re-pin plus a sentence in the commit.

## The bench {#verification.bench}

Status: **Built**: `scripts/check.sh` (`bench`), `tcg bench` (`crates/tcg-cli/src/main.rs`), `scripts/bench-baseline.txt`,
`scripts/bench-pool.txt`.

`tcg bench --games N [--pool F] [--jobs J]` plays N random games (not checked: it measures the engine, not the checks) and prints decisions/s
**per core**: decisions over the summed times of the games, so it is comparable with a single-threaded run. Games run side
by side on `--jobs` threads, by default a quarter of the hardware threads, because more threads lower the boost clock and
widen the noise (measured: 4 threads, 98% of one with 1.5% spread; 8 threads, 85% with 7%). `--pool` draws decks only from
the card names of `scripts/bench-pool.txt` (about 1,300): a **frozen pool**, so adding cards doesn't change the games
measured; a card that is no longer playable is an error.

The gate's `bench`: builds its own binary in `target/bench` with `CARGO_INCREMENTAL=0`, runs 80 games twice and keeps the
**best** (noise only slows a run), and compares with the first non-comment line of `bench-baseline.txt`: **under 85%
fails**. `--save` rewrites the baseline, keeping the comment lines: add a comment with the date, the reason and the machine
(the file is a history). The baseline is a property of a machine: a different computer reads differently (it once read
83-90% of a baseline recorded elsewhere).

Why a non-incremental build: an incremental release build splits each crate into many codegen units, and a pure move of
code shifted the speed by 4%; a non-incremental A/B read level. So the everyday build never judges speed.

Comparing two commits: build each with `CARGO_INCREMENTAL=0` and its own `CARGO_TARGET_DIR` (a worktree each, or
`git stash`), then **alternate** their `tcg bench` runs (A, B, A, B), because load slows both alike and only the ratio is
meaningful. Report the numbers with the command that produced them. A single run is not evidence.

Kernel counters per decision go to stderr when counting is on (`TCG_TRACE` builds; `stats.rs`).

## Designed: the agreement ratchet {#verification.agreement}

Status: **Designed**, decided 2026-12-14 in `docs/archive/opinions/2026-12-14-fragarach-merge.md` ("The authoring pipeline: the
owner's decisions", item 3; D5; the critique's adopted points). **Not built.** Depends on `fragarach.*` and `authoring.*`.

Decided:

- A new gate step in `check.sh commit`, modelled on the XMage ratchet: **fragarach's output for every committed card
  equals the committed card, or the card is on a judged list.** The list records, per card, either *equivalent* (the two
  differ in form, not meaning) or *fragarach wrong*, with the reason.
- Skipped without the toolchain (the Haskell binary and its libraries), as the XMage ratchet is without `tests.sx`.
- The skip is **loud**: the gate says it skipped it and why. The step's time is measured (the target for the related
  generated-files step is under 30 s) so that its cost is known before it is in the gate.
- Why: it makes disagreement between the compiler and the hand-written source a visible, ratcheted number. An agreeing
  pair is evidence for both; a disagreement is a judged item (the card is an escape, or fragarach has a bug fixed by
  class in its backend or core), and the list only shrinks. It also keeps fragarach honest as the corpus grows, as the
  XMage list keeps the engine.
- It is one of two measures against anchoring (a reviewer approving a plausible draft); the other is scenarios written
  without seeing the draft and a blind sample compared with fragarach's (`authoring.*`).
- The first judged list is made by the disagreement audit: about 490 cards where its draft and our committed card differ
  (opinion, "Order of work" step 7): equivalent, its error, or ours. Ours are escapes, fixed and reported apart; they
  don't pause batches.
- Related: the verification record gets a `drafted-by` field on rows of written cards (D6), and `tcg query` (D8) reads
  the data; neither is part of this step.

Until the list exists (merge step 7), gate step 14 (`verification.gate`) stands in for it: fragarach builds and its laws
hold, skipped loudly without the toolchain (owner, 2026-12-18). Its time on a warm build, 5 s, is the measured cost of the
build part of this step.

Not decided (ask the owner before building): the judged list's file name and format; whether "equals" is the card's
normal form (`language.normal`, as the blind check compares) or the IR hash; how a new card with no list row and a
disagreement fails (at commit, presumably, like a failing XMage test); the step's limit.
