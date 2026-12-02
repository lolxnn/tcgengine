# Step 6: runtime invariants, proposal (2026-12-02)

Master plan, phase 1, step 6. Drafted by a read-only agent (probe in the session scratchpad `step6/`), for
the owner's approval.

## Probe (public API only)
The gate's random games (150 two-player + 100 multiplayer with concessions): 332,699 decisions (252,644 at
priority), checks cost +8.3% (3.02 s over 36.2 s, mostly building the omniscient view; a kernel-side check
avoids that). 0 violations of: one zone per object, player references, damage cleared at turn start
(514.2), toughness ≤ 0 at priority (704.5f), attachments, a living player at 0 life. 7 flags, all prepare
copies in exile (723.3c, the expected exception `sba_events` applies). Current cost of the property tests:
`TCG_SEEDS=150 … properties::random` 8.2 s wall; ≈1,677 decisions per two-player game; ≈109 µs per decision.

## 1. The checked build
Hook after `run()` returns in `Game::respond` (game.rs:315) and `Game::concede` (game.rs:337), and at the end
of `Game::new`; never inside `run()` (mid-resolution state is unsettled). Priority-only checks when the pending
decision is `Priority` (704.3, 117.5); nothing once `outcome()` is set.
- A: cargo feature `checked` (rebuilds the kernel's dependents in the gate: the "second build").
- **B (recommended): always compiled, switched at runtime**: `Game::check_invariants() -> Result<(), Vec<Violation>>`
  in the kernel; `Game::set_checked(bool)` (a `Cell`, outside hashes and replays); on: `respond`/`concede`
  check and panic with violation, rule and decision number; off: one branch per action.
- C: `debug_assert!` in release (a new profile): rejected.
On in: `properties::random_games_terminate_and_conserve_cards` (150), `…with_any_number_of_players` (100),
`…replays_round_trip…` (30), `commander::random_commander_games` (10), the Inspirit test; `tcg run --seed N
--checked`. Optional: scenario and XMage runners; a `check.sh deep` tier with more seeds. Expected +5–15% on
those tests (≈0.5–1.5 s wall).

## 2. The four invariants
1. **Cards conserved** (every decision): each live object's `zone` matches exactly one membership in that
   zone's list; library/hand/graveyard are the owner's (400.3); every listed id live; no duplicates; physical
   `instance` values unique, and with those that left (`LeftGame` events) equal the set at `Game::new`
   (800.4a, 400.11). Tokens (incl. card copies) excluded, placed by 704.5d; emblems only in the command zone
   (114.1, 408.2); `stack_data` keys live on the stack; `phased` ⊆ battlefield (702.26d); `transformed` only
   on double-faced or modal cards (701.27d); face-down only on battlefield/stack/exile (708.9, 406.3); staging
   empty unless a `Propose` frame is open. Merged permanents/meld not modelled (stated).
2. **SBAs at a fixed point** (at priority): `sba_events()`, `legend_violation()`, `commander_returns()`,
   `triggers()`, `state_triggers()` empty; no journal scope open (704.3, 117.5, 603.3, 603.8, 704.6d, 734.1).
   **2b termination**: `Frame::Sba` (frames/mod.rs:265) repeats while `sba_events()` returns anything, but
   704.3 repeats only if actions were performed: an SBA event replaced into nothing could loop; checked mode
   counts passes and names the repeating event (candidates, untested: regeneration with `deathtouched` set,
   701.19/704.5h; a forbidden Saga sacrifice, 704.5s). **2c (optional)**: an independent check of the
   simplest conditions (life ≤ 0, poison ≥ 10, toughness ≤ 0, loyalty 0, token off the battlefield, Aura
   attached to nothing, 303.4d) to catch an SBA missing from `sba_events()`. Not implemented today per
   reading: 704.5e (covered via tokens), 704.5k (`prose/world-rule`), 704.5r, 704.5z, 704.5aa.
3. **Player references** (every decision): owners (800.4a); controllers on battlefield and stack (800.4a,
   800.4d); pending `decider`/`for_player` (800.4h, 800.4g, 724.1); priority player (800.4a, 800.4j);
   `player_control` (800.4a); `monarch` (726.4); `attached_player`. Exempt with rule: `active` (800.4j),
   combat defenders (800.4e), effects' `ctx.you` and bound players (800.4i), targeted players (608.2b).
4. **No read of the new object**: ids are never reused (`tcg-base/src/arena.rs`; `relocate`, apply.rs:1228)
   and bindings are read in one place (`Expr::Var`, eval.rs:451), so the risk is only where code
   deliberately follows an object: `State::successor` (access.rs:207; 15 sites: eval.rs:124 `ManaCostOf`
   with no form, eval.rs:437 `NewObject`, eval.rs:880 `Pred::Commander`, triggers.rs:982/1269/1408,
   cast/pay.rs:314, seven in apply.rs), `State::card_of` (access.rs:214, `CopyCard`), `Capture::Moved`
   (exec.rs:777), and `relocate`'s rewrite of effect sets (400.7a/b). Route each through
   `follow(old, Why)`, `Why` ∈ {`NewObjectForm` (400.7e/f/j), `CostMoved` (400.7j), `SameBatch`,
   `CardIdentity` (903.3; 707.12 ruling)}, validated in checked mode from the `Move` event in the log; a follow
   with no reason is a violation. Candidates to test (unverified): apply.rs:676–702 `Attach`/`AttachPlayer`
   follow `successor` whenever the object is dead, not only within the batch; triggers.rs:1408 without a batch
   condition; `Capture::Moved` binding new objects in hidden zones (400.7j covers public zones). Target leg
   (608.2b): assert after resolve.rs:152–209 that dead targets are `None` or dropped. Optional (high
   false-positive risk): flag a characteristic read of a dead id returning `None` while LKI exists.

## 3. Further invariants, ranked
1 no journal scope open at priority (734.1); 2 zone lists are the owner's (400.3); 3 damage and
`deathtouched` cleared at each turn's first decision (514.2); 4 combat consistent (on the battlefield,
phased in, attackers the active player's, `combat` None after end of combat; 506.4, 511.3, 508.1);
5 attachments at priority point at a live battlefield object other than itself (704.5m–n, 704.5p, 303.4d);
6 objects in public zones known to all unless face down (400.2, 708); 7 mana pools empty at a new step's
first decision unless the emptying was replaced (106.4, 500.5; medium false positives); 8 turn order
(500.1, 500.8; medium false positives, lower value). Already true by construction: counters and damage are
`u32`; negative life is legal; the legend rule is in (2). "Damage only on creatures" is not an invariant
(damage stays until cleanup).

## Decided (owner, 2026-12-02): as recommended
1 runtime switch (B); 2 on in the random games and also the scenario and XMage runners; 3 150 seeds in
the gate plus an on-demand `check.sh deep` tier; 4 build 2c, and fix `Frame::Sba` to repeat only when
something was performed once 2b proves a case; 5 every follow states its reason (`follow(id, Why)`),
`Moved` captures into hidden zones flagged and judged, the optional LKI-skipped check not built; 6
further invariants 1–6; 7 budget ≈ +1 s, measured after the build.

## Decisions for the owner (as proposed)
1. Runtime switch (B) or cargo feature (A). 2. Runners: random games only, or also scenarios and XMage.
3. 150 seeds, or also a background `check.sh deep` tier. 4. Build 2c; fix `Frame::Sba` to repeat only when
something was performed once 2b finds a case. 5. Invariant 4's `follow(id, Why)` reasons; `Moved` captures
into hidden zones; the optional LKI-skipped check. 6. Which further invariants (recommended 1–6). 7. The
gate's time budget (expected ≈ +1 s; bench unchanged when off).
