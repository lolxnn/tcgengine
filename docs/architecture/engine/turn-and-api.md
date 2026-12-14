# Frames, the turn, combat and the game API {#engine.turn-and-api}

Status: **Built**, written from `crates/tcg-kernel/src/{frames,combat,daynight,game,protocol,view,setup,lib}` on 2026-12-14.
Prefixes: `engine.turn.*` (what runs the game) and `engine.api.*` (what a host sees). State and events:
`engine.state.*`, `engine.events.*`. Casting and paying: `engine.casting.*`, `engine.mana.*`. Characteristics, layers,
triggers: `engine.chars.*`, `engine.triggers.*`. Programs: `engine.interp.*`.

The kernel is a machine that runs until it needs a human, then stops. Everything below follows from that:
procedures are data on a stack (so the machine can stop anywhere), a stop is one small question (so a host can be
anything), and the answer log is the whole game (so a replay is just the log).

## Frames and the continuation stack {#engine.turn.frames}

Status: **Built**: `frames/mod.rs`, `game.rs` (`run`, `push`).

A procedure (a game start, a turn, a step, priority, a combat damage assignment, a state-based-action pass, a cast, a
resolution) is a `Frame` value on `Game::frames`, a `Vec`. There is no recursion and no stored closure: a frame holds
its own progress (usually a `stage: u8`, or the lists it has built so far).

| Piece | Meaning |
|---|---|
| `step_frame(frame) -> Next` | Advance the popped top frame by one move. |
| `handle(frame, response) -> Next` | Feed a validated answer to the frame that asked. |
| `legal_into(frame, kind, out)` | List the answers the frame accepts (`engine.api.legal`). |
| `Next::Pop` | The frame is done. |
| `Next::Keep(f)` | Replace it with `f` (usually a later stage). |
| `Next::Call(f, child)` | Keep `f`, run `child` above it first. |
| `Next::Then(child)` | Pop it and run `child` in its place (a tail call). |
| `Next::Ask(f, player, kind)` | Keep `f` and stop: a decision is pending. |

`Game::run` pops, steps, pushes until a decision is pending or the game has an outcome. `respond` pops the asking
frame, calls `handle`, pushes, and runs again.

Why a stack of values and not nested calls:

- **Stopping anywhere.** Any frame may ask; the host answers later, maybe in another process. Nested calls would need
  coroutines.
- **`Clone` is a snapshot.** `Game: Clone` copies the stack with the state, so a clone resumes mid-procedure. Search,
  rollback and the invariant checker rely on it.
- **A frame changes the game only by proposing events** (`Frame::Propose`, `engine.events.*`) and asks players only
  through a decision. So replacement effects see every change and the log is complete.
- **Debuggable.** `Game::debug_frames` prints the stack.

The stack at game start is `[Turns, Start]` (`Start` runs first). `Turns` never pops: each time it runs it begins the
next turn (`engine.turn.turns`). The frames, by file:

| File | Frames |
|---|---|
| `frames/start.rs` | `Start`, `Mulligan`, `OpeningHand` |
| `frames/turn.rs` | `Turns`, `Turn`, `Step`, `Cleanup` (priority is in `mod.rs`) |
| `frames/mod.rs` | `Priority`, `Sba`, `Legend`, `CommandReturn`, `Propose`, `Cast`, `Pay`, `Ignore`, `ManaAbility`, `Resolve`, `Program`, `Triggers` |
| `frames/attack.rs` | `Attackers`, `AttackOptions`, `AttackTax`, `Blockers`, `Damage` |
| `frames/events.rs` | the batch machinery behind `Propose` (`engine.events.*`) |

Traps:

- `handle`'s last arm is `unreachable!`: `respond` has already checked the answer against `legal`, so a frame may rely on
  its answer being one of its own.
- A frame that calls a child and reads its result uses a `Game` field (`last_pay`, `last_bound`), not a return value.
- **725.1c**: while a turn is ending early, `step_frame` pops `Priority`, `Attackers`, `AttackOptions`, `Blockers`,
  `Damage` and every non-cleanup `Step`, and cuts the turn's plan to its cleanup step. This is a check at the top of
  `step_frame`, not in each frame.

## Game start {#engine.turn.start}

Status: **Built**: `frames/start.rs`.

`Start` is a staged frame, one stage per rule step of 103:

| Stage | Does | Rule |
|---|---|---|
| 0 | Propose `ChooserDetermined` (the chooser is drawn from the seed: events carry randomness, `engine.events.*`) | 103.1 |
| 1 | Ask the chooser `ChoosePlayer(StartingPlayer)`; the answer becomes `StartingPlayer` | 103.1 |
| 2 | Shuffle every library, one batch. With `Options::scenario`, the frame ends here | 103.3 |
| 3 | Draw seven for each player in turn order from the starting player, one batch | 103.5 |
| 4 | Run `Mulligan` | 103.5 |
| 5 | Run `OpeningHand` | 103.6 |

Why one batch for all draws: opening hands are drawn simultaneously, and the replacement step must see them together.

**Mulligans** (`Mulligan`, London): rounds of declarations in turn order, each a `YesNo(Mulligan)`; those who take one
are collected, then all together shuffle their hand into the library, shuffle, and draw seven (stages 0 to 3). The cards to
put on the bottom are then asked in APNAP order (101.4), one `ChooseObject(MulliganBottom)` per card (`engine.api.atomic`).
Those who took one declare again; the frame ends when a round has no taker. A player stops being offered a mulligan when
the counted mulligans reach the hand size. **103.5c**: in a game of more than two players the first mulligan is free (not
counted for the bottom cards nor the limit): `counted_mulligans` reads the player count, not an option. The comment there
notes that Brawl, which frees it too, is not a variant here.

**Opening-hand actions** (103.6): for each card in a hand with an `OpeningHand` ability, starting player first, then turn
order, ask once `YesNo(OpeningHand(card))`. A yes reveals the card to all (it stays revealed until the first turn begins,
103.6b) and then runs the ability's program as a `Program` frame.

**Scenario games** (`Options::scenario`) skip stages 2 to 5: libraries stay in the order given (last card on top), no
hands are drawn. Cards the setup places in hand, battlefield, graveyard and exile are the whole position. The XMage
translation and rules tests use this (`engine.api.setup`).

## The turn: order, plan, steps {#engine.turn.turns}

Status: **Built**: `frames/turn.rs`.

`Turns` picks who goes next, then calls `Turn` for that player. The order of preference:

1. An extra turn (500.7), the most recently created first. Never before turn 1.
2. Turn 1: the starting player.
3. Otherwise the player after the last *regular* turn's owner (`regular_turn`), among players still in the game
   (`turn_order_from` lists only those). So extra turns never move the order.

Leaving the game (`engine.turn.leaving`) touches this in two places: a player who left never begins a turn (800.4k), and
for each seat skipped between the previous and next turn owner `turn_would_have_begun` ends effects "until your next
turn" of that player (800.4m).

The turn number is checked against `Limits::max_turns` here (`engine.api.limits`). A turn is begun by proposing
`TurnBegan` (so triggers and the log see it).

**The plan.** A `Turn` frame holds `plan: Vec<(Step, phase_id)>`, a stack (next step last), built from `Step::TURN`.
Why a vector and not a fixed sequence: effects add phases (500.8) and skip steps and phases (614.10, 500.11), and the
plan is the one place that can change.

- Between two phases (when the next step starts a phase), `take_added_phases` appends added phases, the most recently
  created first. An added main phase is a postcombat main (505.1a); an added combat is the full `Step::COMBAT` sequence.
  The `phase_id` marks which added phase a step belongs to.
- A skipped beginning of combat truncates the whole combat phase from the plan (500.11). Other skips (`Mod::SkipStep`)
  are judged "as it would begin" and just drop the step.
- Turn 1 of a two-player game drops the starting player's draw step (103.8a). The check is on the player count, so with
  more players the first player draws.

**A step** (`Step` frame, stages) does, in order: stage 0 propose `StepBegan` (steps with nothing to do and no attackers,
declare blockers and combat damage, are skipped here, 508.8); stage 1 the turn-based action of the step; stage 2 priority
(none in untap, 117.3a, and none in cleanup unless needed); stage 3 `CombatEnded` at the end of combat (511.3); stage 4
empty mana pools (106.4), keeping what effects keep (`kept_mana`), and for combat damage possibly loop to a second step.

| Step | Turn-based action | Rule |
|---|---|---|
| Untap | Phase in the active player's permanents (and what phased out with them), then day/night check, then untap | 502.1 to 502.3, 702.26g, 502.2 |
| Precombat main | A lore counter on each of the active player's Sagas with chapters | 715.3c |
| Draw | The active player draws (not if they left) | 504.1 |
| Declare attackers | Run `Attackers` (`engine.turn.attack`) | 508 |
| Declare blockers | Run `Blockers` | 509 |
| Combat damage | Run `Damage`, once or twice (first strike) | 510 |
| Cleanup | Run `Cleanup` | 514 |

Untap is ordered phase-in, day/night, untap with a re-entry (`stage: 1` is called again) so each is its own batch: an
untap proposed while a permanent is still phased out would be dropped (702.26b), and the day/night change must not be
decided twice (see `engine.turn.daynight`).

**Combat damage with first strike** (510.4): stage 1 computes who has first or double strike. If none, one damage step.
Otherwise it proposes `CombatDamageStep` (a marker in the log: combat remembers `first_strike`, `second_step`), runs a
`Damage` frame with `deals` = the first strikers, then a second pass of the same step (stage 4 loops to stage 0) with
`deals` = everyone not in the first group plus the double strikers. `Damage.deals = None` means all.

**Cleanup** (514): stage 0 discard to hand size, asked one card at a time as a discard (701.9a, so "whenever a player
discards" sees it); max is 7 (402.2) modified by `Mod::MaxHandSize` effects in timestamp order, or none with
`NoMaxHandSize`. Stage 1 in one batch: damage removed (also from phased-out permanents), "until end of turn" effects end,
"this turn" delayed triggers end (514.2). Stage 2: if a state-based action would apply or a trigger waits, give the
active player priority and then run another cleanup step (514.3a); else pop.

## Priority {#engine.turn.priority}

Status: **Built**: `frames/mod.rs` (`Frame::Priority`, `handle`), `legal_into`.

`Priority { player, passes, sba }`. One `step_frame` does at most one of these, in order:

1. The player has left the game: pass to the next player still in it (800.4a, 800.4j). The active player too.
2. `sba` set: call `Sba` (117.5), with `sba` cleared.
3. A trigger waits: call `Triggers` (603.3), then come back with `passes: 0, sba: true`, so state-based actions are checked
   again.
4. Otherwise ask `DecisionKind::Priority`.

Answers (`handle`):

| Answer | Result |
|---|---|
| `Pass` | If `passes + 1` reaches the players still in the game: the top of the stack resolves (`Resolve`), after which the active player has priority (117.3b); with an empty stack the frame pops (the step ends). Else the next player in turn order, `passes + 1`. |
| `Cast`, `Activate`, `ActivateMana`, `PlayLand`, `PlayLandBack`, `TurnFaceUp`, `UnlockDoor`, `Ignore` | Call the action's frame and come back to the same player with `passes: 0, sba: true` (117.3c). |

Why `sba` is a flag and not a call at the top: every route into priority (after a resolution, after any action, after
triggers) sets it, so the invariant "state-based actions, then triggers, then repeat, then ask" holds in one place.

Why the pass count is "players still in the game": 117.4 asks that all players pass in succession; a player who left is not
one of them (`turn_order_from` lists only those in). Nothing here is two-player.

Special actions that don't use the stack (play a land, turn face up, unlock a door) are answers at priority, not frames of
their own. The two kernel-written ones (turn face up 702.37e; unlock 709.5e) are built as a small `Program` (pay, then
if paid do the verb) and run by the interpreter (`engine.interp.*`). Why: paying a cost has one implementation, the one a
card's own programs use.

`legal_into` for `Priority` is the union of everything the player can do: `Pass`, lands, face-up and door actions,
`castable`, `activatable`, mana abilities, ignorable static abilities. It is built from the same checks the actions
themselves use, so a listed answer cannot fail (`engine.casting.*`; `Game::unplayable` explains the same checks to a host).

## State-based actions {#engine.turn.sba}

Status: **Built**: `frames/sba.rs`, `frames/mod.rs` (`Frame::Sba`, `Legend`, `CommandReturn`).

`sba_events()` is a pure function of the state: every 704.5 action that applies now, as `(Cause, Event)`. `Sba` runs it:

- **Nothing applies**: end the check, and then state triggers (603.8) are proposed; if there are none, pop.
- **Something applies**: propose all of them as one batch (704.3, simultaneously), keep `Sba { proposed: Some(log length) }`,
  and look again.
- **Those same events again, and the log hasn't grown**: every action was replaced or forbidden into nothing (a creature
  with lethal damage that can't be destroyed). The check is then complete, not repeated forever. This is the one case
  where 704.3's "repeat until none" would never end.

Two actions need a choice and are frames with a decision, tried before the pure pass: the legend rule (704.5j; the
controller picks the permanent to keep via `ChooseObject(LegendRule)`) and a commander in a graveyard or exile (903.9a,
704.6d; its owner answers `YesNo(CommandZone)`). Both re-enter `Sba` afterwards.

Notes on what `sba_events` knows:

- Players who can't lose (101.2) are skipped. Loss by life, empty library, poison (10) and commander damage (setup
  option, `engine.api.setup`) is one event `LoseGame` per player, with a `LossReason`.
- Lethal damage and deathtouch are `Cause::DestroyForDamage`, so regeneration and indestructible apply (701.8); toughness
  0 is a plain move to the graveyard (704.5f).
- A saga whose lore counters reach its last chapter is sacrificed only when none of its chapter abilities is waiting or on
  the stack (704.5s).
- Auras and equipment have separate unattach and graveyard rules (704.5m, 704.5n, 704.5p).

**Checked mode** (`State::checked`): `sba_pass` panics if a pass finds the same events though nothing was logged, or if a
check needs more than 1000 passes. The invariants are `engine.state.invariants`.

## The end of the game and leaving it {#engine.turn.game-end}

Status: **Built**: `frames/sba.rs` (`check_game_over`), `state/apply` (`GameOver`), `frames/leave.rs`.

`check_game_over` runs after each applied batch: no player left is a draw (104.4a), one left wins (104.2a). It applies
`Event::GameOver`, and `run` clears the pending decision when an outcome exists.

A loss is only the state `lost = Some(reason)`. A loser is not in the game for any further decision (the next two sections
are what that means), but is still a player for triggers about the loss (603.10f: `losers_are_players`).

Outcomes: `Win(p)`, `Draw`, `LimitDraw { limit, turn }` (`engine.api.limits`).

### Leaving a multiplayer game {#engine.turn.leaving}

Status: **Built**: `frames/leave.rs`, `frames/mod.rs`, `game.rs` (`push`, `concede`).

A game with more than two players goes on after a loss (104.5: a player who loses leaves the game). Leaving is **not** a
state-based action (800.4a): `leave_game(players)` runs as soon as the loss is applied.

1. Propose `PlayerLeft` per player, and `LeftGame` for each object they own (library, hand, graveyard, battlefield, phased
   out, stack, exile, command) and for spell copies and abilities they control on the stack. Effects giving them control
   of objects end, because the projection never gives control to a player who left (800.4b).
2. 726.4: if they were the monarch, the monarchy goes to the active player, else the next player in turn order still in.
3. Then objects they still control (owned by others) are exiled. Recorded bound: this exile is applied as a procedure and
   not proposed to replacement effects.

The rest of 800.4 is a rule applied where the choice would be asked, so no frame needs to know it:

| Rule | Where |
|---|---|
| 800.4a, 800.4j: no priority for a player who left | `Frame::Priority` skips them |
| 800.4h: a choice they'd make is made by the next player in turn order | `Game::push` on `Next::Ask` |
| 800.4k, 800.4m: no turn, their "until your next turn" effects end | `step_turns`, `turn_would_have_begun` |
| 800.4e: no combat damage to them | `attack_target` |
| 800.4i: turn history still counts them | `Game::departed` flag |
| 504.1 with 800.4j: no draw step when the active player left | `Step::Draw` arm |

Recorded bound: 800.4g (an object's choice when its controller left) uses the 800.4h rule, an approximation the code names.

**Concession** (104.3a) is a host command, allowed at any time, applied outside replacement and `Forbid`. It proposes a
`LoseGame` like any loss (so triggers see it), leaves, and then if the frame on top is priority, or the pending decision was
theirs, discards the pending decision, forces a state-based-action pass and re-runs: the decision passes on as above.

## Combat {#engine.turn.attack}

Status: **Built**: `frames/attack.rs`, `combat.rs`.

State of a combat lives in `State` (`combat()`: attackers with their defender, `at_planeswalker`, blocks, `blocked`, `removed`,
`lost_targets`, first-strike markers). The frames only read it and propose events that change it.

**Who can be attacked** (`defending_players`, 506.2, 802, 803): the active player's opponents in turn order, narrowed by the
setup `AttackOption`: `Multiple` (all; each attacker picks), `Left` (the next player in turn order, 803.1a), `Right` (the
previous, 803.1b). With two players all three mean the same. Planeswalkers those players control can be attacked too
(508.1b). Why a setup option and not code: the rules make it an option fixed before play (806.2); `engine.api.setup`.

**Declare attackers** (`Attackers`, `AttackOptions`, `AttackTax`): the active player answers `Attack{attacker, defender}` or
`AttackPlaneswalker` one pair at a time, then `Done`. The frame offers only legal pairs (`attack_candidates`: untapped, not
summoning sick unless haste, no `CantAttack`, a permitted defender via `CantAttackUnless`). Requirements (508.1d) are
enforced by offering: each creature is judged alone, only attacks that obey as many requirements as any legal attack of it
that has no cost are offered, and `Done` is withheld while a creature that could obey is not attacking. This covers
"attacks each combat if able" and goad (701.15).

Then, in rule order: optional costs (`AttackOptions`: exert, asked per attacker, 508.1g, 701.43d); the total attack tax
(`attack_cost`: each attacker's taxes for the player it attacks, locked in as read by its own effect, 508.1h); `AttackTax`
pays it as a `Pay` frame. **If unpaid the declaration is illegal and made again** (508.1): `AttackTax` returns to an empty
`Attackers`. If paid, `finish_attackers` proposes in one batch: exert effects, `AttackerDeclared` per attacker, and `Tap`
for those without vigilance (508.1f).

**Declare blockers** (`Blockers`, 509, 802.4): each attacked player, in APNAP order (`attacked_players`), declares all their
blocks, `Block{blocker, attacker}` then `Done`, judged on their own blocks (802.4b: `own_blocks`). A defender with no possible
block is skipped. The frame offers only block pairs that can lead to a legal declaration (`engine.turn.blocks`).
`finish_blockers` proposes in one batch `BlockerDeclared`, `AttackerBlocked` once per blocked attacker (509.3c), `Blocks` once
per blocker (509.3a), and `AttackerUnblocked` for the rest (509.1h).

**Combat damage** (`Damage`, 510): assignment is a loop that either finishes an attacker's assignment or asks.

- An unblocked attacker deals its power to what it attacks (`attack_target`: its planeswalker if still there, else the player
  if still in the game).
- A blocked one divides among its blockers (510.1c). When there is one blocker and no trample, no question is asked. Otherwise
  the controller answers `ChooseNumber(CombatDamageTo(blocker))` blocker by blocker, the last blocker getting the rest
  (the number range is from the lethal minimum when tramples). Trample (702.19b) requires lethal to all blockers before
  the remainder may go to the player; deathtouch makes any nonzero amount lethal (702.2c); a blocked trampler with no blockers
  left deals all to the player (702.19e).
- "Assign as though it weren't blocked": a `YesNo(AsThoughUnblocked)` per attacker.
- A blocker blocking several attackers divides its damage the same way (510.1d).
- A creature's damage is its power, or its toughness with `DamageByToughness` (510.1a); zero or less assigns none.
- All assignments become one batch of `Event::Damage` (510.2: simultaneous), each carrying deathtouch, wither and infect read
  from its source's characteristics at that moment.

Why a division question per blocker, not "give the whole assignment": it keeps a decision atomic (`engine.api.atomic`).

### Whole-declaration validity of blocks {#engine.turn.blocks}

Status: **Built**: `combat.rs`.

Some block rules can only be broken by the declaration as a whole: menace ("can't be blocked except by two or more", 702.111b)
and requirements ("must block if able", Lure-like "must be blocked by all", 509.1c). Yet the protocol answers one pair at a
time. `block_choices(defender, declared)` solves it by search so that **the player never reaches a dead end**:

- It enumerates, for the blockers able to block a constrained attacker, every set of attackers each may block (within its
  `block_capacity`, 509.1a) and keeps the assignments that break no restriction, then the ones that obey the most
  requirements (509.1c: as many as any legal declaration).
- A pair is offered only if some surviving assignment contains it and is still reachable from what has been declared.
  `Done` is offered only if the declaration so far is itself one of the surviving assignments.
- Only blockers that could block a constrained attacker are enumerated; the rest cannot affect legality.
- Recorded bound: above `SEARCH_LIMIT` (65 536 assignments) the check is skipped and only per-pair rules (`block_options`)
  apply.

## Day and night {#engine.turn.daynight}

Status: **Built**: `daynight.rs`, the untap arm of `frames/turn.rs`.

Day/night (732) is public state (`State::day_night`), changed by the event `DayNight`. Three entry points:

| Function | When | Rule |
|---|---|---|
| `day_night_check` | Untap step, after phasing, before untapping; reads the previous turn's active player's casts from the log | 732.2, 502.2 |
| `day_night_now` | After each batch (as an "immediately" rule, not an SBA); with neither, a daybound permanent makes it day, else nightbound night; also transforms what must | 702.145c to 702.145g |
| `enters_at_night` | A daybound double-faced card entering at night enters transformed | 702.145b |

The previous turn is "between the last two `TurnBegan` entries in the log, whoever began it" (an extra turn included), never
"the opponent". `day_night_game` is a setup-time flag (does any card of this game have or grant either keyword), so a game
without them never scans the battlefield after each batch.

## The game API {#engine.api}

Status: **Built**: `game.rs`, `lib.rs`, `protocol.rs`.

The kernel is **sans-I/O and host-driven**. It holds no thread, clock, random source of its own (randomness is the seeded
generator in `State`, `engine.state.*`), file or network. `Game` is the entire interface; the crate is `no_std`.

| Call | Does |
|---|---|
| `Game::new(db, setup)` | Validate the setup, place cards, run to the first decision |
| `pending()` | The one decision, if any |
| `legal(&mut out)` | Fill `out` with every acceptable response, in canonical order |
| `respond(id, response)` | Answer; error leaves the game unchanged |
| `concede(p)` | 104.3a |
| `outcome()` | `Some` once the game is over |
| `view(audience)`, `events(audience)` | What an audience may know (`engine.api.views`) |
| `replay()`, `from_replay` | The log of host commands, and playing it back (`engine.api.replay`) |
| `state_hash`, `full_hash` | Rules-state hashes |
| `unplayable`, `decision_context`, `way_costs`, `paying*`, `commanders`, `debug_frames` | Read-only helpers to present a decision and explain greyed-out cards |

`Game::new` fails with a `SetupError` and builds nothing partial (`engine.api.setup`). A host crate re-exports what it needs
from `lib.rs` (the only module list that is public).

Helpers that read the game do not take `&mut`: `Game` holds a number of `Cell`/`RefCell` probe fields (`projecting`,
`casting_probe`, `x_probe`, `departed`, ...). They are scratch state for hypothetical questions ("could this card be cast?")
and are **not part of the state**: not hashed, not replayed. Trap: a probe field set across a nested call must be restored
by the setter.

### The decision protocol {#engine.api.protocol}

Status: **Built**: `protocol.rs`, `game.rs` (`push`, `respond`).

There is **one pending decision at a time**. `Pending { id, decider, for_player, kind }`.

- `id` is a monotone `DecisionId`; a response names it, so a late or duplicated answer is rejected
  (`RulesError::WrongDecision`).
- `for_player` is whose decision it is under the rules; `decider` is who answers. They differ only when another player
  controls them (724.1: `controlled_by`) or when they left (800.4h, the next player in turn order).
- `kind` is from a **closed set**:

| Kind | Asks |
|---|---|
| `ChoosePlayer`, `YesNo`, `ChooseNumber` | One player of `among`; a boolean; a number in `min..=max` |
| `ChooseObject { from, remaining, can_stop }` | One object; `remaining` more of the same kind follow; `Done` ends "up to" |
| `ChooseTarget { slot, among, can_stop }` | The target for a slot (601.2c) |
| `Attacking` | What a creature put onto the battlefield attacking attacks (508.4) |
| `ManaAbilities`, `Pay` | Before and during paying a cost (601.2g, 601.2h) |
| `Priority` | Take an action or pass (117) |
| `Declare(Attackers or Blockers)` | Pairs, then `Done` |

Every kind carries a `Reason` (about forty) that says why it is asked, so a host can word the question without engine
knowledge. A new situation adds a `Reason`, not a kind. `Response` is also closed (`Pass`, `Cast`, `Activate`, `Spend`,
`Attack`, `Block`, `Done`, `Cancel`, ...).

Why a closed set: any host (a terminal, a web page, a search, a random player, a scripted test) can drive any game, and
`legal` can be total.

#### Atomic choices {#engine.api.atomic}

Status: **Built**: `protocol.rs`, every frame that asks.

A combinatorial choice is a **sequence of small ones**: choose three cards to discard is three `ChooseObject`s with
`remaining` 3, 2, 1; attackers are `Attack` pairs then `Done`; a divided assignment is a number per target; mulligan bottom is
one card at a time; the order of triggers is `TriggerOrder` repeatedly. Why:

- `legal` stays small and enumerable (a set, not a powerset). Search and random play need that.
- Each answer is validated by itself, and a replay is a list of tiny commands.
- It is rules-faithful: the rules ask for these things in steps (601.2 is a sequence), and the earlier choices constrain
  the later ones, which a list of small decisions expresses without a special case.
- A host can show partial progress (the declaration view, `engine.api.views`).

Constraint that goes with it: the frame must offer **only** answers that can lead to a legal whole, and `Done` only when the
whole so far is legal, so the player never reaches a dead end (`engine.turn.blocks`, the attack requirements in
`engine.turn.attack`). A decision is never "illegal later".

#### `legal` and `respond` {#engine.api.legal}

Status: **Built**: `game.rs`, `frames/mod.rs` (`legal_into`).

`legal` asks the frame that asked (`legal_into(frame, kind, out)`), and is cached for one epoch (log length and decision id),
so `respond`'s validation reuses what the host computed. Order is canonical: it is the order the frame builds, which
depends only on the state. `respond` is `legal.contains(r)`, then: record the command, clear pending, pop the asking
frame, `handle`, `push`, `run`, `after_action` (the invariant hook in checked mode). On error nothing changed.

The legal set is the **authority**. Anything a host shows (`unplayable`, `decision_context`) is built from the same checks;
if they disagree, `legal` is right.

### Setup {#engine.api.setup}

Status: **Built**: `setup.rs`, `game.rs` (`new`).

`Setup { players, seed, limits, options }` is plain data and is the first half of a game's identity (`engine.api.replay`).

- **2 to 64 players**, seated in turn order. A `PlayerSet` is 64 bits.
- `PlayerSetup`: the `deck`; for scenarios `battlefield`, `hand`, `graveyard`, `exile`; for the Commander variant `commanders`
  (at most two, partners).
- Setup places a battlefield card with its printed loyalty and with the counters its own unconditional "enters with" would give
  it, because it did not enter. Setup refuses unknown cards, cards the engine does not support (the capability gate
  `db.support`), non-permanents on the battlefield, and more objects than `max_objects`.

**Multiplayer options are setup data, never code paths.** `Options { attack, commander, scenario }`:

| Option | Is | Read where |
|---|---|---|
| `attack: AttackOption` | Who may be attacked (806.2) | `defending_players` |
| `commander: Option<CommanderOptions>` | The Commander variant: starting life, commander-damage loss, whether to check deck construction (903.5) | `Game::new`, `sba_events` |
| `scenario` | A rules scenario, not a game (`engine.turn.start`) | `step_start` |

Why: the rules make these choices before the game, and code that branches on the *number* of players is a two-player
assumption waiting to break. Where a rule really depends on the count (103.5c the free multiplayer mulligan, 103.8a the first
draw skip), the code reads the count and cites the rule, which is the rule's own wording. Not implemented, by the setup
doc: limited range of influence (801), deploy creatures (804), shared team turns (805), team variants (807 to 811). A feature
that needs one is a new option, and `Setup::canon` must include it.

`commander_deck` (903.3, 903.5, 702.124) checks commanders, partner pairs, 100 cards, color identity and singleton at setup
only if asked: scenarios turn it off.

### Limits {#engine.api.limits}

Status: **Built**: `setup.rs` (`Limits`), `state/apply/mod.rs` (`count_batch`, `end_on_limit`), `frames/turn.rs`.

Four declared bounds. Reaching one **ends the game as a draw** (`Outcome::LimitDraw { limit, turn }`).

| Limit | Default | Checked |
|---|---|---|
| `max_objects` | 65 536 | At setup, and when applying an event that makes an object |
| `max_magnitude` | 2^31 - 1 | When applying an event that changes a game integer (life, damage, P/T) |
| `max_batches_per_turn` | 100 000 | Before each batch is applied (`count_batch`) |
| `max_turns` | 1 000 | When a turn would begin |

Why: the engine must not hang or run out of memory on any card combination, and no loop detection is attempted (a rules
infinite loop is not decided by the engine). A bound ends it deterministically, the same on every host, and the draw is a
normal outcome in the log (`GameOver`), so it replays. The limits are setup data so a test can lower them.
`end_on_limit` is the one place that sets an outcome outside an event (it logs `GameOver` itself).

### Views and hidden information {#engine.api.views}

Status: **Built**: `view.rs`, `game.rs` (`events`, `viewer`).

`Audience` is `Player(p)`, `Spectator` or `Omniscient`. `view(audience)` returns the whole public picture (life, zones,
stack, combat, day/night, outcome) with hidden information removed. **The kernel is the only place hiding is decided**, so a
host cannot leak by forgetting.

- Each object has `known_to` (a player set). An `ObjectView` shows `card` only if the audience knows it, or the object is in
  a public zone and not face down. Power, toughness and counters are shown whenever the card is known **or** it is a
  face-down permanent or spell in a public zone (708.2a: a 2/2 is public, which card it is isn't).
- Hands are listed with unknown cards as `card: None`. Libraries are only a size, plus the top card while an effect lets the
  audience see it (`PlayFromTop`, `RevealTop`, `LookAtTop`; 401.5).
- A **declaration in progress is public**: the view merges the attackers and blocks declared so far in the top frame
  (`Attackers`, `AttackOptions`, `Blockers`) with the combat, so a host can show them as they are declared.
- The controller shown is the projected one (613.1b).
- `events(audience)` is the log with private events redacted: each log entry carries a `Visibility`, and
  `visible_to(log, viewer)` drops or hides the card of an event the viewer may not see.
- `library(p)` and `debug_frames()` are **omniscient** escape hatches for tests and debuggers. They are outside `View` on
  purpose.

`full_hash` includes who knows which card, `state_hash` does not (`engine.api.replay`).

### Replays and determinism {#engine.api.replay}

Status: **Built**: `game.rs` (`Command`, `Replay`, `from_replay`).

**A game is a pure function of (card database, setup, commands).** No clock, no host randomness, no I/O: the seed and the
state's generator give every die, shuffle and chooser. So:

- `Game::commands` records `Respond(id, response)` and `Concede(p)`, only successful ones (a rejected response changes
  nothing and is not logged).
- `Replay { setup, db_hash, commands, final_hash }`. `from_replay` refuses a different database (`CardDbMismatch`; the hash
  covers every card as compiled), builds the game from the setup, replays the commands (`Desync { index }` if one is not
  accepted at that point), and checks the final `state_hash`.
- Why a hash at the end: it catches a determinism bug (a `HashMap` order, a float, a changed rule) that still produced a
  legal-looking game.
- A snapshot is `Clone`, mid-procedure included (`engine.turn.frames`). A host can rewind by replaying a prefix, or by
  cloning.
- `Setup::canon` is how the setup is hashed. Trap: it must write every field that changes a game.

## Other things to know {#engine.turn.notes}

Status: **Built**.

- `lib.rs` is the crate's public face: only `stats`, `subtypes` and the re-exports are public, every module is private.
- `frames/mod.rs` also holds playing a land (305, from hand or from where an effect allows, and a modal double-faced card's
  land back face), because it is an answer at priority. Rules for it: `land_check` (active player, main phase, empty stack,
  a land drop left, `ExtraLandDrops`), `land_forbidden` (`CantPlayLands`, judged on the face it would be played as).
- `exert_events` makes the exert effect: "doesn't untap during your next untap step" as a `Forbid` that lasts through that
  untap step (701.43a).
