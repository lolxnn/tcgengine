# Implementation status vs SPEC v0.3

Milestones **M0–M3 are implemented**. M4 (DSL toolchain) and M5 (architecture probe) are not started.
Cards are currently written in Rust through `tcg_ir::build`.

## Crates

| Crate | State |
|---|---|
| `tcg-ir` | IR types, canonical encoding, in-tree 128-bit hash (pinned by test vectors), read-set/listener analysis, Rust builders. `no_std`, zero deps (optional `serde`). |
| `tcg-engine` | Rules kernel: M0–M3. `no_std + alloc`, `forbid(unsafe_code)`, zero deps (optional `serde`), builds for `wasm32-unknown-unknown`. |
| `tcg-harness` | MVP card pool, random agent, scripted `Driver`, property tests, CR scenarios, stats example. |
| `tcg-assist`, `tcg-dsl`, `tcg-cli` | Not started. The harness `Driver` has a greedy auto-payer; the real one (optimal, via the §5.6 structure) belongs in `tcg-assist`. |

## Departures from the spec (deliberate)

1. **103.1**: the CR has a randomly chosen player *choose* who starts, so there is a
   `DecisionKind::ChooseStartingPlayer`.
2. **Player count**: setup rejects anything other than 2 players (`UnsupportedPlayerCount`) until
   800.4 (leaving the game) is implemented. The model is N-player throughout; `PlayerSet` caps at 64.
3. **`external_entropy`**: rejected at setup; it needs a host-entropy decision kind.
4. **Rollback and decision IDs**: IDs stay monotonic across a rollback; `state_hash` excludes them.
5. **Casting**: every casting decision offers `Cancel` (illegal-action reversal through the journal).
   `PayCost` finishes automatically once the cost is paid; there is no explicit "finish".
6. **Single-option declarations are skipped**: a `DeclareAttacker`/`DeclareBlocker` whose only
   legal response would be `Done` is not asked.
7. **Damage division** (510.1c, current CR): a sequence of `AssignCombatDamage` decisions, one per
   blocker except the last, any split allowed.
8. **Cleanup discard** uses `ChooseObjects { reason: DiscardToHandSize }`, one card at a time.
9. **Replays** store `Response` values, not legal-list indices, so the "≤ 8 B per response" budget
   is not met yet. Concessions are recorded as `Response::Concede`.
10. **Oracle cadence**: `checked` runs every oracle after every *kernel step* (each applies a small
    batch of events) rather than inside `apply()`, because the characteristics oracle needs the
    `CardDb`, which `State` does not hold.
11. **`View`** is an owned struct rather than `View<'_>`.
12. **`EngineFault`** carries a `Cow<'static, str>` (to be deserializable), not a reproducing
    replay yet; `Game::replay()` gives one.

## Known gaps (to do)

- Target enumeration and selectors scan players + battlefield + stack (O(P + S)); compiling
  selectors to index intersections (§5.7) is not done. The indices exist and are verified by the oracle.
- The affordability cache is invalidated for all players on any `{Tapped, Zones, Mana, Control}` write.
- Hand and graveyard removal are linear in zone size (battlefield removal is O(1)).
- No benches, fuzzing, or CI (cross-platform golden-hash run) yet. `golden_hash` exists; CI needs
  to run it on x86-64, aarch64 and wasm32.
- Event redaction hides object IDs of library↔hand moves from other players; nothing else is
  private in the MVP.

## Numbers

- Hot object row: ≤ 64 B (compile-time assert). `Event`: ≤ 32 B (compile-time assert).
- 200 random games (~48 turns each) in ~0.6 s release on Apple Silicon, single-threaded, without `checked`.
