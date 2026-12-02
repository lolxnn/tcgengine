# Step 6: runtime invariants (2026-12-02)

Master plan, phase 1, step 6. The specification is `docs/reports/2026-12-02-step-6-invariants-proposal.md`
with the owner's decisions ("Decided": all as recommended).

**Built in two runs.** A first agent built most of it and was stopped at about 300k tokens with nothing
committed: its work was left in the tree on top of b511a152 (the switch, the four invariants, 2b, 2c, the
further invariants, `follow(id, Why)` at every site, the runners switched on, `tcg run --checked`, one kernel
bug found and its test written but not fixed). A second agent continued from that tree: fixed what was
broken, completed what was missing, ran the sweeps, fixed the two kernel bugs, measured and committed. Its
own use: about 160k tokens (an estimate: the agent can't read its meter).

## Built

- **Switch (decision 1, B).** Always compiled, switched at run time: `Game::set_checked(bool)` (outside the
  rules state: not encoded, hashed or replayed), `Game::check_invariants() -> Result<(), Vec<Violation>>`,
  checked after every `respond` and `concede` (and at once when switched on); a violation panics with the
  invariant, its rule and the command number. Code: `crates/tcg-kernel/src/invariants.rs` (the checks that
  read the game), `crates/tcg-kernel/src/state/check.rs` (those that read the state's fields, and the
  switch's bookkeeping).
- **Invariants 1–3, 2b, 2c** as specified (1 cards conserved, 2 state-based actions and triggers at a fixed
  point at priority, 2b a check that performs nothing isn't repeated, 2c the simplest SBAs re-derived, 3
  player references), and **further 1–6** (journal scope at priority, zone lists are the owner's, damage
  cleared at a turn's first decision, combat consistent, attachments at priority, public objects known to
  all).
- **Invariant 4.** Every follow of an object to what it became states its reason: `State::follow(id, Why)`
  (`NewObjectForm`, `CostMoved`, `SameBatch`, `CardIdentity`; `Entering` for `relocate`'s carried effects),
  15 sites; `State::successor` is private to `state`. Checked mode verifies each against the `Move` in the
  log. `SameBatch` is now *enforced* (below). Targets that left are checked dropped as a spell resolves
  (608.2b). `Moved` captures into a hidden zone are flagged (`Game::take_capture_flags`) for judgement.
- **On in**: the random games (`properties::random_games_*`, the replay round trip, `commander::random_*`
  and the Inspirit games), every scenario (`Driver::start`: all `.sx` scenarios and harness scenario tests),
  the XMage runner (`tcg xmage`), `tcg run --seed N [--stream S] --checked`.
- **`scripts/check.sh deep [SEEDS]`** (on demand, background): the checked random games at SEEDS seeds
  (default 1,000) under nextest's new `deep` profile (10-minute kill), then the hidden-zone captures over
  them printed for judgement.

## Violations found

All runs: `TCG_SEEDS=150 cargo nextest run --release --workspace` (1,147 tests), `tcg xmage` (1,479 run, 0
error, 1,439 pass as before), and the scenario tests.

| Found by | Where | Rule | Verdict | Fix |
|---|---|---|---|---|
| 4, `SameBatch` follow across batches (scenario `this_turn_tap_and_counters_after_it_died`, first agent) | `trigger_matches` on `PutCounters` (turn history): "counters were put on a tapped creature this turn" read the untapped card the creature became when it died in a *later* batch | 400.7, 122.6, 608.2i | **kernel bug** | `State::follow` enforces `SameBatch`: it follows only to the object a move of the same batch made. Test `forms_4::this_turn_counters_on_a_creature_that_died_judged_as_it_was` (now runs checked) |
| F4 "attacker isn't the attacking player's" (`act_of_treason_until_end_of_turn_with_haste`, `ninjutsu_attacks_the_same_player`, `echo_after_control_change`, 8 scenario seeds) | the check read `Object::controller`, the base controller | 613.1b | **false positive** | the check reads the controller the layers give (`Game::controller`) |
| 2b "performed nothing, and the check repeats" (constructed: a creature that can't be destroyed, lethal damage or deathtouch) | `Frame::Sba` repeated while `sba_events()` found anything: a destruction forbidden into nothing was proposed forever. **A real hang** in unchecked games | 704.3, 101.2, 704.5g, 704.5h | **kernel bug** | `Frame::Sba { proposed }` remembers the log's length when it proposed; if nothing was logged since, the check is complete (704.3). Tests `step6_invariants::lethal_damage_on_a_creature_that_cant_be_destroyed_doesnt_loop`, `deathtouch_on_a_creature_that_cant_be_destroyed_doesnt_loop` |
| 2 "state-based actions left at priority" (same scenarios, after the fix) | a forbidden SBA stays found and unperformed | 101.2, 704.3 | **false positive** | invariant 2 leaves out SBA events that are forbidden (`Game::forbidden`) |

The 150-seed random games found nothing else (the first agent's 30-seed sweep and this one).

## The candidates

1. **Equip/attach following `successor` when the object is dead** (apply.rs `Attach`/`AttachPlayer`). An
   Equipment flickered while its equip ability waits: the ability proposes no `Attach` at all (701.3b; the
   test asserts no `Attach` event), so the path isn't reached. It can't misfire any more either: `SameBatch`
   is enforced, so a follow to an object made by another batch's move returns nothing. Test
   `step6_invariants::equip_of_an_equipment_that_was_flickered_does_nothing`. Not a bug as reached; closed by
   construction. The same holds for `triggers.rs`' `PutCounters` follow (the bug above).
2. **An SBA loop on an event replaced into nothing.** Proven by a constructed scenario (random games don't
   reach it): a creature with "can't be destroyed" (a `forbid` of its destruction, not indestructible) and
   lethal or deathtouch damage hung the game. Fixed in `Frame::Sba` as above. Regeneration against deathtouch
   (the proposal's other example) holds: `step6_invariants::regeneration_against_deathtouch_holds`.

## Hidden-zone captures (judged)

`TCG_SEEDS=150 cargo nextest run --release -p tcg-harness --test it --run-ignored only --no-capture --
step6_invariants::hidden_zone`: 9 flags, all Arid Archway (it returns a land to its owner's hand; "if another
Desert was returned this way"). **Right**: the card reads the land's type through `was c` (last known
information, 608.2h: "if the effect has moved it from a public zone to a hidden zone, the effect uses the
object's last known information"); the captured hand object is used only to know that it reached the hand.
`scripts/check.sh deep 300` (checked games clean, 15 s; captures 12 s): 19 flags, the same Arid Archway
kind and Ancient Excavation ("discard a card for each card drawn this way"), which binds the drawn cards
(library to hand) only to count them. **Right**: a number of cards drawn is no information from the objects
(608.2h).

## Time

The gate's test step, `TCG_SEEDS=150 cargo nextest run --release --workspace` (nextest's Summary, three runs
each, the same build with `set_checked` forced off for "off"):

| | run 1 | run 2 | run 3 | median |
|---|---|---|---|---|
| checks off | 28.5 s | 28.0 s | 27.7 s | 28.0 s |
| checks on | 30.3 s | 28.8 s | 28.7 s | 28.8 s |

**+0.8 s** (budget ≈ +1 s). The longest test, `properties::random_games_terminate_and_conserve_cards`,
13.8 → 14.4 s (median). Bench with checks off (the switch is one branch per action), b511a152 built in a
worktree against this tree, alternated, `tcg bench --games 80 --pool scripts/bench-pool.txt`: before 8,043 /
8,102 / 7,948 decisions/s per core, after 7,843 / 8,127 / 7,981 (best 8,102 → 8,127): **unchanged**, and
the same games (2,170 decisions per game both).

## For the owner

- `SameBatch` changed from verified to enforced (a kernel behaviour change, with its test): the spec said
  "validated in checked mode"; enforcing it fixed the class instead of the one site.
- `Frame::Sba` now ends the check when a pass performed nothing (decision 4: "once 2b proves a case": proven).
- The optional LKI-skipped check was not built (decision 5).
