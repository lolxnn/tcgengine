---
name: test-loop
description: CORE development skill. How to build and run tests in tcgengine: cargo-nextest (per-test timeouts), test filters for a subset, seeds batched across cores with tcg_harness::par_seeds, the parallel bench, and the scripts/check.sh tiers. Use whenever running, writing or timing tests, or before a commit.
---

# The test loop

## Run tests with cargo-nextest, in release only

- `cargo nextest run --release --workspace` runs every test in its own process, all in parallel.
  `.config/nextest.toml` reports a test as slow at 15 s and **kills it at 60 s**, so a stuck test
  fails on its own within a minute. Never wait out a step limit.
- Use `--release` always. Building in debug as well compiles everything a second time in another
  profile and leaves the release artifacts stale. That was the cause of the multi-minute gates.
- Plain `cargo test --release` still works, as a fallback when nextest isn't installed. It has no
  per-test kill, so use it only with a tight `timeout` around it.
- Without changes, a test run takes about 20 s. Recompiling after a kernel edit adds about 15 s.
  A run much slower than that is itself a signal: stop and look.

## Batch: run only the tests you need

- **By name:** `cargo nextest run --release -p tcg-harness --test it -- audit_paths` takes a
  substring of the test path. You can give several filters
  (`-- audit_paths::modal xmage properties::random`). nextest's `-E 'test(/regex/)'` filtersets
  also work.
- **The quick tier:** `scripts/check.sh quick FILTER` builds the CLI, runs `tcg check` on changed
  cards, and runs the harness tests matching FILTER under nextest. It takes seconds; use it while
  iterating.
- **Run only failing tests:** after a full run, re-run just the failing names. nextest prints them
  in its summary. Don't rerun the whole workspace to check one fix.

## Batch: seeds across cores inside a test

A test that plays many independent random games should spread them across cores:

```rust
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
- Kernel counters per decision go to stderr.
- `scripts/check.sh bench [--save]` compares against `scripts/bench-baseline.txt`. The check
  fails below 85% of the baseline. Only `--save` with a reason recorded in the file's comments.

## The gate (before every commit)

`scripts/check.sh commit` runs the code map, fmt, clippy, the tests (nextest, 150 random games),
`cargo cr check`, golden native == wasm, and the bench. It takes about 40 s warm.

- **Commit only if the script itself exits 0.** Read its `gate exit N`; never grep the output for
  "green".
- If the code map step fails, run `python3 -I scripts/code-map.py` and rerun the gate.

## XMage ratchet (in the commit gate)

`scripts/check.sh commit` runs `tcg xmage` (about 0.3 s) and `scripts/xmage-ratchet.py`. The step
fails when a test in `scripts/xmage-pass.txt` stops passing, or when any test fails or errors.
New passes are added to that list automatically, so commit it with your change. A failure is
judged against the Comprehensive Rules, not obeyed. XMage is a strong outside check, not the
spec: fix the engine or the card, or put the test in `scripts/xmage-disputed.txt` with the rule
that shows XMage is wrong. Never special-case the engine to pass a test. To see one test:
`tcg xmage --only NAME --show`, with `TCG_XMAGE_TRACE=1` for every decision.
A failure of ours that isn't fixed yet (an engine or runner bug) can go in `scripts/xmage-known.txt`
with the reason. The ratchet then allows it but lists it on every run; when the test passes, delete
the line.
