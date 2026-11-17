---
name: engine-testing
description: Run and interpret the tcg-engine test gates (oracles, random-play coverage, golden hashes, wasm determinism, stats comparison) with bounded runtimes. Use before committing a wave, when a golden hash fails, when tests hang or seem slow, or when deciding whether a behavior change is a rules change.
---

# Testing the engine

## Always bound runtime

macOS has no `timeout`. Use the repo's wrapper, which kills the process group:

```sh
scripts/with-timeout 900 cargo test --workspace --features tcg-harness/checked,tcg-harness/serde
```

Normal timings (Apple Silicon): full suite with oracles ~25 s (debug), M12 gate ~1 s (release),
DSL tests ~6 s, `stats` example ~0.6 s. Anything much longer is a hang, i.e. a bug, not slowness.

## The gates (all must pass before a wave commit)

| Gate | Command |
|---|---|
| Tests + oracles | `scripts/with-timeout 900 cargo test --workspace --features tcg-harness/checked,tcg-harness/serde` |
| Release tests | `scripts/with-timeout 900 cargo test --workspace --release` |
| Lints | `cargo fmt --all && scripts/with-timeout 600 cargo clippy --workspace --all-targets -- -D warnings` |
| Card files | `./target/release/tcg fmt --check cards/*.card cards/oracle/*.card` and `./target/release/tcg check` |
| wasm32 determinism | `cargo build --release -p tcg-wasm-golden --target wasm32-unknown-unknown && node scripts/wasm-golden.mjs` |
| Coverage doc | `scripts/cr-coverage.sh` |

The `checked` feature runs every oracle (characteristics, indices, listeners, affordability, LKI
refs, SBA candidates) after every kernel step. `Game::check_invariants()` runs them on demand.

## Real-card gate (per-card tests don't scale)

`crates/tcg-harness/tests/m12.rs` builds two-color decks (rotated per seed, with colorless cards
and nonbasic lands) from every converted M12 card, plays random games with invariants checked
after every response, verifies replays, and **fails if any converted card was never played, any
activated ability never activated, or any triggered ability never triggered**. Add an equivalent
file for each new set. When it reports a never-played card, check the deck builder first:
colorless cards, lands and deck-slot limits caused every miss so far.

## When the golden hash fails

`golden_hash` (crates/tcg-harness/tests/properties.rs) pins the card DB hash and a game's final
state hash. It moves when:
1. **Encoding changed** (new hashed state, new IR field). Expected.
2. **Card data changed** (e.g. Oracle IDs added). Expected, DB hash only.
3. **Behavior changed.** Must be explained.

Procedure: run `cargo run -q --release -p tcg-harness --example stats` and compare its 200-game
counters with the previous run.
- Identical → only encoding moved. Re-pin the new value in all three places:
  `grep -rl OLD crates scripts | xargs sed -i '' "s/OLD/NEW/g"` (properties.rs,
  tcg-wasm-golden/src/lib.rs, scripts/wasm-golden.mjs).
- Different → find out why. A new legal option changes the random agent's choices. To prove the
  rules are unchanged, temporarily disable the option, confirm the stats match the old baseline
  exactly, restore it, then re-pin.
- Then re-run the wasm check.

## Scenario tests

- `Driver::start` keeps both hands, P0 first. `Driver::board(db, want, lands)` searches seeds until
  both opening hands hold the wanted cards and two lands, then casts them normally and stops at
  P0's main 1 once P0's creatures can attack. Non-permanents in `want` stay in hand.
- If a scenario needs specific luck, assert it (`expect("seed must give …")`) instead of
  `if let`-skipping. A silently skipped assertion was found and fixed once.
- Each declaration that might close itself (single legal option) needs `d.done_declaring()`
  rather than an unconditional `Done`.
