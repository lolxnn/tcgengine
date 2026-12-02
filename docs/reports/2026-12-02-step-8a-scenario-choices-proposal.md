# Step 8a: scenarios say who makes each choice, proposal (2026-12-02)

Master plan, phase 1, step 8a. Drafted by a read-only agent (probes and measurements in the session
scratchpad `step8a/`), for the owner's approval.

## What exists (checked against `crates/tcg-harness/src/xmage.rs` and probes)
- Per-player answers already work for A–H: `choices`/`targets` are per-player queues; each arm pops the
  queue of `p.decider`; the kernel asks one decision at a time, simultaneous choices in APNAP order (101.4,
  `interp/exec.rs:210`). Probes: Innocent Blood with three players, Diabolic Edict targeting C: pass.
- Missing is **strictness**: an answer queued for the wrong player is silently unused and the real decider
  gets `first()` (probe passed wrongly); no form asserts who was asked or in what order; the translator drops
  `assertAllCommandsUsed`/`setStrictChooseMode`.
- `ChoosePlayer` can't be scripted (only `StartingPlayer`); `Attacking` (508.4) falls to `first()`.
- Number choices need `"X=n"`; a bare `(choice A 1)` is silently ignored.
- Poison/energy are in `PlayerView.counters` but no assertion reads player counters (28 XMage tests blocked).
- No game-result assertion (`g.outcome()`, `PlayerView.lost` exist; 5 XMage tests).
- `cant-attack` can't name a defender.
- Library order unreadable: no `Game` accessor (assertLibraryCount by name: 109 XMage tests).
- **Stop-or-pick quirk confirmed**: an unscripted optional `ChooseObject` takes the first object (`Done` is
  listed last); an unscripted "order on top" reverses the cards.

## Proposed
1. **Who answers**: keep `(choice P V)`/`(target P …)` (P = `Pending.decider`); add `(choice P (player C))`
   and `(choice P (planeswalker "Name"))` for `ChoosePlayer`/`Attacking`; `(choice P 3)` for any number
   choice (`"X=n"` kept for XMage); `(choice P "a" "b")` several values; `(choice P done)` to stop.
   A decision log (turn, step, decider, label from `Purpose`/`Reason`, answer) and `(assert asked B sacrifice
   [N])`, `(assert asked-order sacrifice A B C)` (101.4), also inside `(check …)`. Unused answers reported.
2. **Assertions**: `(assert player-counters B poison 3)` (122.1f, 107.14); `(assert won A)`, `(assert lost
   B)`, `(assert draw)` (104.2a, 104.3, 104.4a, 800.4a); `cant-attack "Card" C` / `(planeswalker "X")`
   (508.1c); `(assert library A "Forest" 2)`, `(assert library-at A 1 "Swamp")` (1 top, -1 bottom; 401.4,
   701.22a, 701.25a). Needs a read-only omniscient `Game::library(p)` (outside `View`).
3. **Defaults in the scenario dialect**: an unscripted optional object choice answers `Done`; an unscripted
   top ordering keeps the current order. XMage dialect unchanged. Measured: 37 of 2,970 scenarios flip
   (each to be scripted); in XMage dialect it would flip 25 ratchet tests, hence the dialect split.
   Measured but not proposed: declining unscripted "may" (27 scenarios, 28 XMage); unused answers failing
   (150 scenarios, 131 XMage).
4. **Compatibility**: `run` takes a dialect from its three callers (`tcg-cli/src/main.rs:437` `--file` =
   scenario; `tcg-cli/src/verify.rs:616`; `tests/it/scenarios.rs:28`); XMage behaviour unchanged, ratchet
   untouched; new forms additive. Optional translator additions (`assertWonTheGame`/`LostTheGame` 5,
   `assertCounterCount` player 28, library count by name 109, `setChoiceAmount` 14, players C/D 6+) in a
   separate commit with triage.
5. **Effort**: runner ≈400–600 lines, kernel accessor ≈10, scripting 37 scenarios; ≈150–250k tokens. Tests:
   `cards/scenarios/runner-forms.sx` (one passing scenario per form at 2/3/4 players) and a harness test
   expecting `Fail` for each wrong form.

## Decided (owner, 2026-12-02): as recommended
1 the names as proposed; 2 bare integer number answers (`"X=n"` kept for XMage); 3 dialect chosen by the
caller; 4 stop on unscripted optional object choices (script the 37 scenarios), keep order on top, "may"
unchanged; 5 unused answers reported, failing only after the 150 are triaged (later), never in XMage;
6 add `Game::library(p)`; 7 translator additions later, separately.

## Decisions for the owner (as proposed)
1. Names: `asked`/`asked-order`; labels derived from `Reason`/`Purpose`; `player-counters`; `won`/`lost`/
   `draw`; `library-at N`; `done`. 2. Number answers as a bare integer. 3. Dialect chosen by the caller.
4. Defaults: stop on optional object choices (37 scenarios to script), keep order on top; not decline "may".
5. Unused answers reported first, failing after triage; never in XMage dialect. 6. `Game::library(p)`.
7. Translator additions now or later.
