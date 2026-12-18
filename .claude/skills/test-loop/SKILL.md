---
name: test-loop
description: CORE development skill. How to build and run tests in tcgengine: cargo-nextest (per-test timeouts), test filters for a subset, seeds batched across cores with tcg_harness::par_seeds, the parallel bench, and the scripts/check.sh tiers. Use whenever running, writing or timing tests, or before a commit.
---

# The test loop

## Run tests with cargo-nextest, in release only

- `cargo nextest run --release --workspace` runs every test in its own process, all in parallel.
  `.config/nextest.toml` reports a test as slow at 15 s and **kills it at 60 s**, so a stuck test
  fails on its own within a minute. Never wait out a step limit.
- For a run of more than a few tests, put `python3 -I scripts/with-progress.py "Tests"` before the command:
  the owner then sees a bar ("921/1246") above the prompt. The exit code is the command's. (The gate has its own.)
- Use `--release` always. Building in debug as well compiles everything a second time in another
  profile and leaves the release artifacts stale. That was the cause of the multi-minute gates.
- Plain `cargo test --release` still works, as a fallback when nextest isn't installed. It has no
  per-test kill, so use it only with a tight `timeout` around it.
- Without changes, a test run takes about 20 s. Recompiling after a kernel edit adds about 15 s.
  A run much slower than that is itself a signal: stop and look.

## Batch: run only the tests you need

- **By name:** `cargo nextest run --release -p tcg-harness --test it -- audit_paths` takes a
  substring of the test path. You can give several filters
  (`-- audit_paths::modal commander properties::random`). nextest's `-E 'test(/regex/)'` filtersets
  also work.
- **The quick tier:** `scripts/check.sh quick FILTER` builds the CLI, runs `tcg check` on changed
  cards, and runs the harness tests matching FILTER under nextest. It takes seconds; use it while
  iterating.
- **Run only failing tests:** after a full run, re-run just the failing names. nextest prints them
  in its summary. Don't rerun the whole workspace to check one fix.

## Batch: seeds across cores inside a test

A test that plays many independent random games should spread them across cores:

```rust
// `seeds(30)` is the test file's own helper: 30 seeds, or TCG_SEEDS when it is set.
let results = tcg_harness::par_seeds(0..seeds(30), |seed| {
    // one deterministic game per seed; assert with the seed in the message
});
```

- `par_seeds` runs on all hardware threads; `par_seeds_on(jobs, …)` takes an explicit count.
  Results come back in seed order, so they're identical to a sequential loop, and a panic names
  its seed.
- The engine stays single-threaded: each game runs whole on one thread. Only independent games
  run side by side.
- `TCG_SEEDS=150`, set by the gate, raises the number of random games. Iterate at the default
  of 30.

## The bench

- `tcg bench --games 80 --pool scripts/bench-pool.txt [--jobs N]` reports decisions/s **per
  core**: decisions over the summed time of the games. It's comparable with a single-threaded
  run.
- The default is a quarter of the hardware threads, which keeps the reading steady (about 1.5%
  spread). More threads lower the boost clock and add noise.
- Kernel counters per decision go to stderr, only when nonzero (they are counted in a `TCG_TRACE`
  build, `crates/tcg-cli/src/main.rs`).
- `scripts/check.sh bench [--save]` compares against `scripts/bench-baseline.txt`. The check
  fails below 85% of the baseline. Only `--save` with a reason recorded in the file's comments.
- The bench builds its own binary without incremental codegen (`target/bench/release/tcg`). The
  everyday incremental release build moves by about 4% on a pure code move (codegen units), so never
  judge a change's speed with it. Compare two commits by A/B: build each with `CARGO_INCREMENTAL=0`
  and its own `CARGO_TARGET_DIR`, then alternate their `tcg bench` runs. Background load slows both
  sides alike.

## The gate (before every commit)

`scripts/check.sh commit` runs, in this order: the code map check, the language
reference check, the card lint (`scripts/card-lint.py`), the file sizes (a warning only), the card
images (`scripts/scryfall-images.py --check`), fmt (it formats the code), the card
layout, the verification record (`tcg verify gate --check`: every card's current hash has a gate
row in `cards/verify/`; after changing a card, the prelude or the IR, run
`./target/release/tcg verify gate --write` and commit the new file; `cards/verify/README.md`),
clippy, the tests (nextest, 150 random games), `cargo cr check`, the XMage ratchet, fragarach
(its grammar and passes build and its laws hold: about 5 s warm; skipped with a `⚠ … SKIPPED` line
without `.toolchain/`, which `tcg fragarach setup` installs), golden native == wasm, and the bench. A scenario test compiles only the cards it names (a process per test: the whole pool
would cost each most of a second).

- **Commit only if the script itself exits 0.** Read its exit code (`echo $?` right after it);
  never grep the output for "green".
- If the code map step fails, run `python3 -I scripts/code-map.py` and rerun the gate.
- Never commit `web/package-lock.json`.

## XMage: an outside check, and a ratchet in the gate

XMage's unit tests are small scripted two-player games with exact expected results, written
independently of us. They are a strong outside check, **not the specification**.

- **Setup (once).** `scripts/xmage-import.py` translates the Java tests of a sparse clone of
  `magefree/mage` in `target/xmage/repo` (only
  `Mage.Tests/src/test/java/org/mage/test/cards`) into `target/xmage/tests.sx`. Without that
  file the gate skips the ratchet step.
- **Run.** `./target/release/tcg xmage` takes about 4 s and writes `target/xmage/report.tsv`.
  Each test is one of: pass, fail, error (a panic, with its message), ambiguous (the runner
  guessed a target), missing (a card isn't playable yet), unsupported (the translator
  can't express the test). "Disputed" is not a runner outcome: `tcg xmage` applies it to a Fail
  whose test is listed in `scripts/xmage-disputed.txt` (`arch: verification.xmage.outcomes`).
- **One test.** `./target/release/tcg xmage --only NAME --show` prints why it failed and its
  decisions (`asked: turn step player label -> answer`), and for every test the answers it
  scripted that were never asked for (`UNUSED`; the run summary counts them; reported, not
  failing). `TCG_XMAGE_TRACE=1` adds every decision and the answer given; `TCG_XMAGE_LOG=1`
  adds the game's event log.
- **Two dialects.** The runner (`xmage::run(db, form, dialect)`) reads translated XMage tests
  (`Dialect::Xmage`: XMage's defaults, an unscripted optional choice of objects takes the first)
  and our scenarios (`Dialect::Scenario`: `tcg xmage --file`, the gate's
  `scenarios::card_scenarios_pass`, `tcg verify`): there an unscripted optional choice of
  objects stops and cards put on top in any order keep their order, so a scenario states every
  pick. Scenario forms: `(choice P "a" "b")`, `(choice P done)`, `(choice P 3)`,
  `(choice P (player C))`, `(choice P (planeswalker "X"))`; `(assert asked B sacrifice [N])`,
  `(assert asked-order sacrifice A B C)`, `(assert player-counters B poison 3)`,
  `(assert won A)`/`lost B`/`draw`, `(assert library A "Forest" 2)`,
  `(assert library-at A 1 "Swamp")`; `cant-attack "Card" C`; a Commander game
  `(player A (commander "Name"))`, `(assert command A "Name" 1)`,
  `(assert commander-damage B "Name" 21)`; `(assert monarch B)`/`none`; `turn-face-up "Card"`,
  `cast "Card using Morph"`. An unscripted "up to one" target is left unchosen there.
  `cards/scenarios/README.md` says what each means; `cards/scenarios/runner-forms.sx` and
  `runner-2-forms.sx` have one case of each.
- **The ratchet.** `scripts/xmage-ratchet.py` fails the gate when a test in
  `scripts/xmage-pass.txt` no longer passes, or when a test fails or errors without being
  listed. Ambiguous and disputed tests don't fail it. New passes are added to the list
  automatically, so commit `scripts/xmage-pass.txt` with your change.
- **A failure is judged against the Comprehensive Rules, not obeyed.** Then:
  - our bug, in the engine, a card or the runner (`crates/tcg-harness/src/xmage.rs`): fix it;
  - our bug, not fixed now: add `TEST<TAB>REASON` to `scripts/xmage-known.txt`. The ratchet
    allows it and prints it on every run; delete the line when the test passes;
  - XMage is wrong, or tolerates something illegal: add it to `scripts/xmage-disputed.txt` with
    the rule.

  Never special-case the engine to pass a test.
- **Conversion order.** Cards are converted in the order of the tests they unlock: a card that
  is the only one a test is missing comes first (`tcg xmage` prints the most-wanted missing
  cards). After converting a card, run the tests that name it:
  `rg -n '"Card Name"' target/xmage/tests.sx`, then `tcg xmage --only TEST --show`.
