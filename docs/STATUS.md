# Implementation status vs SPEC v0.3

> **Superseded (2026-11-17).** Status of the v0.3 engine, which is being rewritten per
> `docs/architectures/v0.5.md`. Deleted at K1 (§9.1).

| Milestone | State |
|---|---|
| M0 Skeleton | Done. Arena + generational IDs, frames, `apply()` choke point, undo journal, read/write sets, PCG64 + shuffle + hash (pinned by vectors), replay, decision protocol, views, `checked` oracles. |
| M1 Game flow | Done. 103 setup + London mulligan, TurnPlan, 117 priority loop, SBA registry with candidates, basic lands, mana pool, land drop, concession, decking. |
| M2 Casting & stack | Done. 601.2a–i with journal rollback, Hall-condition affordability, 608 resolution + target re-check, bytecode. |
| M3 Combat | Done. Restriction checker, multiple blockers, free damage division (510.1c), flying/reach/haste/vigilance/defender. |
| M4 DSL toolchain | Done. Card language is S-expressions (for the LLM and the interpreter, not for humans): reader with spans, prelude selectors, name resolution, type checker, read-set analysis, comment-preserving formatter, capability report (`tcg check`). Grammar: `docs/card-authoring.md`. |
| **M5 Architecture probe** | **Passed**, with `checked` on: ETB trigger (Lantern Owl), until-end-of-turn +3/+3 in layer 7c (Surge of Vigor), damage-prevention shield via the replacement index (Stoneward Sigil), dies trigger reading LKI (Mournful Herald), plus APNAP trigger ordering. See `crates/tcg-harness/tests/probe.rs` and `probe_cards_under_random_play`. |

## M12 progress (branch `m12`)

`tcg set-status cards/sets/m12.tsv` reports progress. After wave 3a: **82 / 234 playable**.

| Wave | Content | State |
|---|---|---|
| 1 | S-expression card language, Oracle-ID identity, per-card extraction | done |
| 2 | First/double strike, trample, deathtouch, lifelink, menace, intimidate, landwalk, hexproof, protection, indestructible, block restrictions; for-each, grant-until-eot, color/keyword selectors | done |
| 3a | Activated & mana abilities ({T}, mana, sacrifice-this costs), tokens (704.5d), regeneration, enters-tapped (incl. check lands), tap/untap/bounce/exile/mill, plain artifacts | done |
| 3b | Choices during resolution (discard, sacrifice-a, search), graveyard targets, counters, bloodthirst, conditionals | next |
| 4 | Triggers on other events, delayed triggers, targeted/optional triggers | |
| 5 | Statics and full layers, control change, copy, Auras, Equipment, attack/block requirements | |
| 6 | Planeswalkers | |
| 7 | The few genuine one-offs | |

## Crates

| Crate | Contents |
|---|---|
| `tcg-ir` | IR, canonical encoding, hash, analysis, Rust builders. `no_std`, zero deps (opt. `serde`). |
| `tcg-engine` | Rules kernel. `no_std + alloc`, `forbid(unsafe_code)`, zero deps (opt. `serde`). Builds for wasm32. |
| `tcg-dsl` | Card language → IR. `cards/{prelude,mvp,probe,gated}.card`. |
| `tcg-assist` | Optimal auto-pay (max-matching of pips to lands), pass policy, attack/block composites. Public protocol only. |
| `tcg-cli` | `tcg check | fmt | run | replay | bench`. |
| `tcg-harness` | Card pools, random agent, scripted `Driver`, CR scenarios, property tests, stats example. |
| `tcg-wasm-golden` | Cross-platform determinism probe; `scripts/wasm-golden.mjs` runs it under Node. |

## Verified

- 60 tests: CR scenarios (`docs/cr/coverage.md`, generated), property tests (termination, every legal
  response accepted, invalid responses leave state unchanged, replays round-trip, tamper detection,
  rollback restores the exact hash, snapshots resume mid-procedure via JSON, card conservation,
  hidden information, every offered cast is payable), DSL tests (Rust pool ≡ DSL source, gating,
  formatter idempotence, type errors with spans, a 20k-case mutation fuzz, deep-nesting guard).
- **Cross-platform determinism**: the golden game hash is identical natively (aarch64) and as
  wasm32 under Node (`node scripts/wasm-golden.mjs`). CI runs x86-64, aarch64 and wasm32.
- MVP behaviour is unchanged by M5 (identical 200-game statistics before and after).
- ~520 random games/s, ~780k decisions/s single-threaded (`tcg bench`, Apple Silicon, random agent included).

## Departures from the spec (deliberate)

1. **103.1**: `DecisionKind::ChooseStartingPlayer` — the randomly chosen player decides who starts.
2. **Player count**: setup rejects anything but 2 players until 800.4 is implemented. `PlayerSet` caps at 64.
3. **`external_entropy`**: rejected at setup (needs a host-entropy decision kind).
4. **Decision IDs** stay monotonic across rollback; `state_hash` excludes them.
5. **Casting**: every casting decision offers `Cancel`; `PayCost` finishes automatically and exposes
   `remaining`.
6. **Single-option declarations are skipped** (`DeclareAttacker`/`DeclareBlocker` with only `Done`).
7. **Damage division** (510.1c): one `AssignCombatDamage` per blocker except the last.
8. **Cleanup discard**: `ChooseObjects { reason: DiscardToHandSize }`, one card at a time.
9. **Replays** store `Response` values (not legal-list indices), so not ≤ 8 B/response yet.
10. **Oracle cadence**: after every kernel step rather than inside `apply()` (the characteristics
    oracle needs the `CardDb`, which `State` doesn't hold).
11. **`View`** is owned; **`EngineFault`** carries a `Cow<'static, str>`.
12. **Replacement ordering (616.1)**: only fixed-amount damage prevention exists; such effects commute,
    so they're applied without a `ChooseReplacement` decision. The decision is needed with the first
    non-commuting replacement.
13. **Trigger ordering**: `OrderTriggers { ids }` answered with `Number(i)` = put the i-th next.
14. **DSL**: S-expressions instead of a natural-language syntax with a lossless CST; the formatter keeps
    comments. Real cards are identified by Scryfall Oracle ID (`CardDef::oracle_id`), one file per card.

## Gaps / next

- Selectors scan players + battlefield + stack; compiling them to index intersections (§5.7) is not done.
- Affordability cache invalidates all players on any `{Tapped, Zones, Mana, Control}` write.
- Hand/graveyard removal is linear in zone size; listener-index maintenance is O(listeners) per zone change.
- No complexity-scaling benches yet (§12).
- Not yet supported (gated): event-based and targeted triggers, intervening-if, static continuous effects
  (anthems: need layer dependency handling and affected-set maintenance), non-prevention replacements,
  activated abilities, mana abilities beyond basic lands, X, modes, other keywords, tokens, multiplayer.
