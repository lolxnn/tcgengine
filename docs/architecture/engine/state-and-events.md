# State and events {#engine.state-and-events}

Status: **Built**, written from the code on 2026-12-14. Covers `crates/tcg-base/` and, in `crates/tcg-kernel/src/`,
`state/`, `events/`, `frames/events.rs`, `ids.rs`, `invariants.rs`, `stats.rs`.

The kernel's data and its one way of changing: a `State` (what is true), `Event`s (what can happen), and `State::apply`
(what each event does). Everything else in the kernel decides which events to propose; this file is about what they
are, how a batch of them is judged and applied, and what is kept so that the game can be hashed, replayed and rolled back.

Where other files pick up: frames and the turn, SBA, the game API, views: `engine.turn.*`, `engine.api.*`. Casting
(it opens the scopes): `engine.casting.*`. Characteristics, layers, trigger matching, the card database:
`engine.chars.*`, `engine.triggers.*`, `engine.db.*`. The interpreter that proposes most events: `engine.interp.*`.

## The deterministic foundations {#engine.foundations}

Status: **Built**: `crates/tcg-base/src/` (`#![no_std]`, `#![forbid(unsafe_code)]`).

`tcg-base` exists so that nothing in the engine can depend on the platform. Its rule: no floating point, no `usize`
in any encoded form, no dependence on hash-map order. The same seed and the same commands give the same game, byte
for byte, on any machine (`no_std` keeps it portable).

### Arena and ids {#engine.foundations.arena}

Status: **Built**: `arena.rs`.

- An `Id` is `(slot, generation)`. `remove` bumps the slot's generation, so an id is never reused and a stale id is
  found in O(1) (`get` returns `None`). A slot whose generation can't be bumped is retired.
- Free slots are reused last-freed-first; iteration is in slot order. Both depend only on the sequence of operations,
  so they are deterministic.
- `Arena::canon` encodes slots with their generations and the free list: two arenas encode equal iff every future
  operation behaves the same. This is why an object's slot number is part of the state hash.
- Why: 400.7 says a zone change makes a new object with no relation to the old. The arena makes that structural: an
  `ObjectId` (`ids.rs`, a wrapper of `Id`) that names a dead object can never name a live one.

`ids.rs` also has `PlayerId(u8)` (a seat, index in turn order from setup), `PlayerSet` (a `u64` bitset: up to 64
seats), `EventId`, `BatchId`, `DecisionId`. All encode with fixed widths.

### Canonical encoding {#engine.foundations.canon}

Status: **Built**: `canon.rs`.

`Sink` is where bytes go (a hasher, or a `Vec<u8>` in tests); `Canon::canon` writes a value. Fixed little-endian
widths; lengths as `u32` (`Sink::len`, which panics beyond `u32`); `Option` as a `0/1` tag; a fixed-size array without
length; collections in their stored order (so the *callers* keep them in a canonical order). An enum encodes with a tag
byte "chosen by the implementer, never the Rust discriminant layout": see the trap in `engine.state.encoding`.

A sink can also read a value instead of hashing it, through three hooks whose defaults write exactly the bytes above:
`str` (every string), `tag` (a `derive(Canon)` variant's name, written as a string) and `ty` (a derived struct's name,
written as nothing). The hygiene check reads the strings (`language.prelude.hygiene`); `tcg verify stale` reads the
types and variants a card is made of (`cards.verify`).

### The random generator {#engine.foundations.rng}

Status: **Built**: `rng.rs`.

PCG XSL-RR 128/64 (pcg-c `setseq`), `below(n)` by Lemire's unbiased method, `shuffle` by Fisher-Yates from the end.
Pinned by the pcg-c reference output and by vectors from an independent implementation (tests in the file). State and
increment are plain `u128`s: the generator is part of the rules state, so it is hashed, snapshotted and rolled back
with the game. The stream is fixed ("tcg-engine"); the seed is the setup's.

### The hasher {#engine.foundations.siphash}

Status: **Built**: `siphash.rs`.

SipHash-2-4 with 128-bit output, streaming (it is a `Sink`), with one fixed engine key. The key doesn't authenticate;
the hash detects desyncs. `Hash128` is the 16 digest bytes.

## What the state is {#engine.state}

Status: **Built**: `crates/tcg-kernel/src/state/`.

### The two layers {#engine.state.layers}

Status: **Built**: `state/mod.rs`.

| Type | Holds | Hashed | Rolled back |
|---|---|---|---|
| `Core` | the rules state: every fact a rule can ask for | yes | yes |
| `State` | `Core`, the event `log`, the open `scopes`, `revealed`, `limits`, `checks` | `Core` only | `Core` only |

Fields of `Core` are private to `state/`; the rest of the kernel reads through accessors (`access.rs`) and writes only
through `apply` and a short list of bookkeeping mutators (`engine.events.writer`). `limits` is fixed at setup and
`checks` (checked mode, `engine.state.invariants`) is deliberately outside the rules state.

What `Core` holds, by kind (not field by field; read `state/mod.rs`):

| Kind | Examples |
|---|---|
| Objects and zones | `objects: Arena<Object>`; per-player `library`/`hand`/`graveyard`; `battlefield`, `exile`, `command`, `stack`, `phased`, `staging`. A zone is a list of ids; an object also carries its own `zone` (they must agree: invariant 1) |
| Players | `Player`: life, mana pool, counters, `lost`, `left`, land plays |
| Per-object data off the object | `stack_data` (what a spell or ability on the stack carries), `designations`, `memory` (what an object remembers, 614.12a), `links` (610.3), `pairs`, `plotted`, `foretold`, `cast_via`, ... |
| Continuous effects | `effects: Vec<RecordedEffect>` (611.2: rules and the sets they affect, fixed when they began) |
| Triggers | `triggers` (waiting for the stack, 603.3), `delayed` (603.7) |
| Turn structure | `turn_number`, `active`, `step`, `combat`, extra turns, added phases |
| Turn history | `drawn_this_turn`, `damage_history`, `successors`, `lki`, `entered_as`, `history`, ... (`engine.state.history`) |
| Counters for determinism | `rng`, `next_timestamp`, `next_event`, `next_batch`, `next_instance` |
| End | `outcome` |

Two orders to know: `library` and `graveyard` have the top as the **last** element (`Position::Top` is a push);
`stack` is bottom first; `battlefield` is in entering order.

### Objects and what survives a zone change {#engine.state.objects}

Status: **Built**: `state/mod.rs` (`Object`), `state/apply/mod.rs` (`relocate`).

An `Object` is one card, token, emblem or ability on the stack, in one zone. `instance` is the *physical card*: it is
constant across zone changes (and `NO_INSTANCE` for abilities); the commander designation, card conservation and the
"revealed" set are keyed by it, never by `ObjectId`.

`relocate` (called by the `Move` and `Draw` effects) is the only place a zone change happens: it removes the object
from the arena, removes it from its zone's list, builds a **new** `Object` (fresh timestamp, no damage, no counters, no
attachment, untapped unless entering tapped) and inserts it. It decides what the new object keeps: face-down status
and who knows it (708.3, 708.4), transformed (712.8a), prototyped (719.3b), bestowed (702.103b), a token's P/T
(111.3). When a permanent spell becomes a permanent, or a token leaves staging, it also carries across what 400.7a and
400.7b say continues: the sets of recorded effects, what it was cast with (`cast_via`, `paid_with`, mana spent). Every
other reference to the old id is a reference to something that no longer exists, unless code follows it (next
section).

`Zone::Staging` is not a zone of the rules. A token (111.1) is created into staging, and `after_batch` then proposes a
`Move` staging -> battlefield, so that a token enters the way everything does: enters replacements (614.1c, 614.12),
loyalty (306.5b), enters triggers, all from one path. Staging is empty at every decision; invariant 1 checks that.

### Following an object across a zone change {#engine.state.follow}

Status: **Built**: `state/check.rs` (`State::follow`, `follow_hop`), `invariants.rs` (`Why`, `Batch`), `state/access.rs`
(`hop`, `successor`).

400.7 says the new object is unrelated; the engine must never silently read it as the old one. `successors` records
`(old, new)` for each zone change this turn. Code that needs the new object calls `follow(old, why)` and **states a
reason** (`Why`):

| `Why` | Meaning |
|---|---|
| `NewObjectForm` | a form that finds the new object, or an effect that finds what it moved itself (400.7e, 400.7f, 400.7j) |
| `CostMoved` | a cost moved the card to a public zone; the effects of the spell or ability find it (400.7j) |
| `SameBatch(batch)` | an event of the same batch as the move names the object it was: counters put as it enters, an Aura attached as it enters (122.6, 614.1c) |
| `CardIdentity` | what belongs to the card, not the object: commander, a copy of the card (903.3, 707.12) |
| `Entering` | effects on a permanent spell or a just-created token continue on the permanent (400.7a, 400.7b, 111.1) |

`SameBatch` is **enforced**, not only verified: the follow succeeds only if the move that made `new` was in the named
batch. A later move made an object the event never touched. In checked mode every follow is also verified against the
`Move` in the log (`verify_follow`). Why a log lookup: the log, not `successors`, is the proof that the move happened
and under which cause and batch.

The trap: adding a reader that "just uses the latest object with that card" bypasses this and is exactly the bug class
the invariant exists for. Add a `Why` instead.

### Turn history and last known information {#engine.state.history}

Status: **Built**: `state/mod.rs` (`Lki`, `Witness`), `state/access.rs`, `state/apply/turn.rs`, `frames/events.rs`.

Rules ask "as it last existed" (608.2h, 113.7a) and "this turn" questions. `Core` therefore keeps, with expiry at
`TurnBegan`:

| Store | What | Written | Expires |
|---|---|---|---|
| `lki: Vec<(ObjectId, Lki)>` | an object's characteristics, counters, designations, attachments, controller, whether token/tapped/face-down/transformed, zone, and a spell's `Object` + `StackData` as it last existed | `apply_events_after`, before the batch, for each object about to `Move`, be removed, leave the game or phase out, from the projection as it was *before* the batch (so continuous effects are included) | at the next turn, except for objects an effect or delayed trigger still refers to (Reflector Mage) |
| `entered_as` | each permanent that entered this turn, as it was once its batch was applied | after the batch | turn start |
| `history: (event, Vec<Witness>)` | the objects of events a card in the game "looks back" at (`CardDb::looks_back`), as they were (608.2i) | `remember_history` (triggers) | reaches back through the last turn (`turn_marks`) |
| `successors`, `drawn_this_turn`, `damage_history`, `damaged_players`, `triggered_this_turn`, `activated`, `loyalty_used`, `saddled`, `saddlers`, `ignoring`, `lands_played` | "this turn" facts | by their events | turn start |
| `modes_chosen`, `permissions_used` | carry the turn number instead of being cleared | by their events | read with the turn |

Rules of thumb:

- A reader of "an object that has left" goes `object(id)` -> `lki(id)` -> `witnessed(id)`. `lki` returns the *latest*
  entry (entries are only pushed).
- LKI is taken **before** the batch is applied, from the projection, not from the object's raw fields: a creature
  that was 3/3 only through an Anthem was 3/3.
- A hidden zone is not remembered: the guard in `apply_events_after` keeps LKI for battlefield, stack, graveyard and
  exile only ("a discarded card is the card it became").
- Whatever is added to this list must be added to `encode` (`engine.state.encoding`) and to the `TurnBegan` clearing,
  or it will leak across turns or escape the hash.

### Journal scopes and rollback {#engine.state.scopes}

Status: **Built**: `state/access.rs` (`open_scope`, `commit_scope`, `rollback_scope`); opened by `cast/casting.rs`,
`cast/abilities.rs`, `frames/attack.rs`, `interp/exec.rs`.

734.1: an illegal or abandoned action (casting, activating, declaring attackers) is reversed entirely. The mechanism
is the coarse one: `open_scope` pushes `(Core clone, log length)`; `commit_scope` pops it; `rollback_scope` restores
the clone and marks the log entries since as `undone`. Nesting is allowed (a stack of scopes).

What rollback does not undo, and why:

- **The log is append-only.** Entries since the scope opened get `undone = true` (readers that ask "did X happen"
  skip them), and a `RolledBack` entry is appended with ids `0`: it takes no id from the rules state, because
  rollback must restore the state *exactly*, counters included (a test hashes before and after).
- **What players learned (734 doesn't un-reveal).** While any scope is open, `relocate` records the `instance` of each
  card that entered a public zone in `revealed`; after a rollback those cards are `known_to` everyone again.
  `revealed` is cleared when the outermost scope commits.

The cost is one `Core` clone per scope. It is correct and simple; it is not cheap (a scope is opened for every cast and
activation). A finer journal was deferred behind this one.

Traps:

- `Core` is cloned, so a new field is rolled back automatically. A field that must **not** be rolled back (what players
  saw, what the host knows) has to live in `State`, outside `Core`, like `revealed` and `checks`.
- The generator is in `Core`, so a rolled-back shuffle or die roll is *undone*, and the same call after rollback
  gives the same result. 734.1 says an action that shuffled a library can't be reversed; the code reverses it. Decided
  to follow the rule: `engine.state.designed`.

### Limits {#engine.state.limits}

Status: **Built**: `state/apply/mod.rs`, `setup.rs` (`Limits`, `Limit`).

The engine has no loop detection. It has bounds, set in the setup: `max_objects`, `max_magnitude` (absolute value of
any game integer: life, damage, P/T), `max_batches_per_turn`, `max_turns`. `apply` returns `Err(Limit)` when an event
would exceed one; the caller must call `State::end_on_limit`, which sets `Outcome::LimitDraw` and logs a `GameOver`.
The game ends as a draw. Why: a runaway game (an infinite combo) must end, deterministically, in bounded
time, without the engine deciding who wins (the engine does not detect loops).

Trap: ignoring the `Err` from `apply` leaves the game running past a limit. The two callers shown in
`events/propose.rs` and `frames/events.rs` do `end_on_limit` and stop.

## The canonical encoding and the hash {#engine.state.encoding}

Status: **Built**: `state/encode.rs` (`State::encode`), `game.rs` (`state_hash`, `full_hash`, `replay`, `from_replay`).

`State::encode(sink, knowledge)` writes the whole `Core`, in a fixed order, through `Canon`. Two consumers:

| Function | `knowledge` | Used for |
|---|---|---|
| `Game::state_hash` | false | what rollback restores; golden hashes; desync detection |
| `Game::full_hash` | true (adds each object's `known_to`) | replays and online play: a hidden-information divergence is a desync too |

There is **no decoder**. A game is stored as a `Replay`: setup + card-database hash + the commands + the final hash;
`from_replay` rebuilds the game by re-running the commands and compares the hash. Determinism (the same inputs give
the same state on every platform) is what makes that sufficient. "Snapshot" in the engine means `Core: Clone`, as used
by scopes.

Compatibility convention: new state is appended as `if !x.is_empty() { s.u8(TAG); ... }`, "written only when set
(earlier encodings unchanged)". A game that never uses the feature hashes exactly as it did before the field existed,
so the golden hashes of existing scenarios keep holding. A dead field that used to mean something is kept as a
constant (`s.bool(false)`).

Traps:

- **Compound values encode by `derive(Canon)`.** IR values (programs, rules, durations, predicates, costs) and the
  kernel's compound ones (`Chars`, `ManaSource`, `Restriction`, `DelayedTrigger`, `Witness`, `CopySource`,
  `TriggerOrigin`) are written by their derived encoding (`tcg-derive`: a variant by its name, fields in order), never
  their `Debug` text. Renaming a variant or a field's type, or reordering fields, changes every hash with that value
  in it: a re-pin, not a refactor (`verification.golden`).
- **Tag bytes are positional.** The same tag value (`0x54`, `0x59`, ...) is used for different fields in different
  places; a tag is only unique where it is read. Insert a new conditional block *after* the fields that exist and give
  it a tag unused at that spot.
- **Hot enums have explicit tags**: `Zone`, `Step` (from 1: 0 is no step) and `LossReason` (from 1: 0 is not lost)
  write a number from a `match` in their `Canon` impl, never the discriminant; reordering them changes nothing.
- **What is not encoded** (all derivable or transient): `RecordedEffect::source_card` ("follows from the source"),
  `State::{log, scopes, revealed, limits, checks}`. `turn_marks` is written with the history, the only thing it
  decides; `enter_transformed` when not empty. A field that affects rules and is in none of these lists but also not in
  `encode` is a determinism bug waiting for a desync.
- `known_to` is in `full_hash` only; `Pcg64`, the four counters (`next_timestamp`, `next_event`, `next_batch`,
  `next_instance`) and the outcome are always in.

## Events {#engine.events}

Status: **Built**: `crates/tcg-kernel/src/events/`, `crates/tcg-kernel/src/state/apply/`, `crates/tcg-kernel/src/frames/events.rs`.

### What an event is {#engine.events.kinds}

Status: **Built**: `events/mod.rs`.

An `Event` is one CR-defined unit of change: one object moves, one damage is dealt `(source, recipient, amount)`, one
player draws one card, one counter kind is put. The unit is the rule's, because replacement effects are defined over
it (614: "if a creature would deal damage", "if you would draw a card"). `Cause` says *why* (`Cast`, `Cost`, `Effect`,
`Destroy`, `Sacrifice`, `Discard`, `Sba`, `Resolve`, ...); keyword actions are moves with their cause: a destruction
is a `Move` with `Cause::Destroy`, so "dies" is one pattern over zone changes, and 701.8a ("destroy" contains the
move) is a fact about causes, not a second event.

Events also carry what only applying reveals, as `Option`/`Vec` fields **filled in by `apply`**: the new object of a
move (`new`), the drawn card, a token's `created` ids, a coin's `won`, a die's `result`, an effect's `id`. They are
what later events and triggers read back from the log.

Families (the dispatch in `State::apply`; each is one file in `state/apply/`):

| Family | Events |
|---|---|
| zones | Move, Draw, Shuffle, Reveal, Mulligan, CeaseToExist, LeftGame, PhaseOut/In, RandomObjects |
| mana | AddMana, SpendMana, PoolEmptied, ManaSpentOn, ManaActivated |
| faces | Tap/Untap, TurnFace, Transform, Prepare, Unlock, Adventure, Bestowed, Prototyped, ... |
| counters | Put/Remove counters on objects and players |
| stack | AbilityOnStack, Cast, Activated, BecameTarget, Bound, ChooseX, ModesChosen, RolledBack, ... |
| tokens | CreateTokens, CreateEmblem, CopyCard |
| damage | Damage, LifeLoss, LifeGain, DamageRemoved |
| control | ControlPlayer, ControlChanged, Attach/AttachPlayer/Unattach, Pair/Unpair |
| designations | Designate, Saddle, Plot, Warp, Foretell, Link, Encode, Remember, Voted, monarch, day/night, ... |
| turn | TurnBegan, StepBegan, AddPhases, SkipCombat, EndTurn, ExtraTurn |
| combat | AttackerDeclared, AttackerBlocked, Blocks, BlockerDeclared, CombatDamageStep, JoinCombat, RemovedFromCombat, CombatEnded |
| effects | CreateEffect, EndEffect, ShieldUsed, EffectStarted, Ignore, AbilityTriggered, TriggerStacked, CreateDelayed, EndDelayed |
| game | ChooserDetermined, StartingPlayer, CoinFlip, DieRoll, RandomPlayer, LoseGame, PlayerLeft, GameOver, KeywordAction, ExcessDamage |

Some events are **kernel-only**: their doc says so (`ExcessDamage`, `ShieldUsed`, `AbilityTriggered`, `WatchFailed`,
`WillEnterTransformed`, ...). They exist to record a fact in the log (and the state) for triggers, turn history or
the replacement step, and no card pattern can name them. Some change nothing but the log (`Voted`, `KeywordAction`,
`ExcessDamage`): "read from the log" is a design, it is how "whenever you scry" is matched.

To add an event kind: add the variant, add it to exactly one family arm in `State::apply` (the `match` is exhaustive,
so the compiler finds the omission), and say in its doc what `apply` fills in.

### The envelope and the log {#engine.events.envelope}

Status: **Built**: `events/mod.rs` (`EventEnv`, `LogEntry`, `Visibility`, `visible_to`), `state/access.rs` (`envelope`).

Every applied event is wrapped in an `EventEnv { id, batch, lineage, cause, event }` and appended to the log as a
`LogEntry { env, visibility, undone }`.

- `id`: unique, from `next_event`. `batch`: events of one batch are simultaneous (`engine.events.batch`). `lineage`:
  the originally proposed event this one descends from (614.5: a replaced event keeps its lineage in the events that
  replace it); an event nobody replaced is its own lineage.
- **The log is the memory of the game for rules that look back**: triggers (`engine.triggers.*`), "this turn" counts,
  `follow`'s proof, `came_under_control_since_last_upkeep` (it reads event order, not turn numbers). It is append-only
  and its entries are never edited, only marked `undone`.
- **Hidden information (P8).** An entry is `Public` or `Private { to, redacted }`: `redacted` is the same event with
  the secret removed (a draw without the card; a move between hidden zones without the card). `apply` decides it:
  a draw is private to the player, a move between hidden zones (or of a face-down card) is private to its owner,
  a random pick among hidden objects is private to nobody. `visible_to` produces what an audience sees. A
  consequence: the **log itself must never be handed to a client**; `Game::events(audience)` is the only door.
- A hidden zone's order is never known: `Shuffle` sets `known_to` of every library card to empty.

### State::apply: the only writer {#engine.events.writer}

Status: **Built**: `state/apply/mod.rs` and its family files.

"Every write is an event." Every change to a rules fact is the effect of one `Event` applied by
`State::apply(db, env)`, which: dispatches by family; mutates `Core`; fills in what only applying reveals;
decides the entry's visibility; appends to the log; and returns `Err(Limit)` if a bound was hit.

Why this shape: (1) a log of events *is* the history that triggers and "this turn" rules read; (2) a replay or a
hash needs one place that defines how the game evolves; (3) "who changed this field" has one answer, found by reading
`state/apply/`; (4) hidden-information redaction is decided where the change is made.

What `apply` does **not** do: decide whether the event may happen, replace it, trigger anything or run state-based
actions. By the time an event reaches `apply` it is final. That is the job of the propose step (`engine.events.propose`)
and of what follows a batch (`engine.events.pipeline`).

What also mutates `Core` without an event: bookkeeping that is deterministic in the same inputs and is not a rule's
fact. They are: ids and timestamps (`envelope`, `new_batch`, `new_lineage`, `timestamp`), the memory of what
happened (`remember_lki`, `remember_entered`, `witness`), draining queues (`take_combat_skip`, `take_added_phases`,
`take_extra_turn`, `sba_checked`, `set_added_phase`, `set_regular_turn`), and setup (`setup_card`, `setup_life`,
`setup_commander`, `setup_counters`). They are in `Core`, so they are hashed: changing when they run changes the hash.
Do not add a rules fact to this list; add an event.

Rules for an `apply` arm:

- Mutate only `self.core`; never read the projection (the layer system lives in `Game`, not `State`; an arm that
  needs a characteristic gets it from the event, filled in by the proposer, or from the object's raw fields).
- Fill in `Option` fields of the event in place (`*card = Some(...)`); the filled event is what is logged.
- Random results come from `self.core.rng` here and nowhere else (`engine.events.random`).
- Panics (`expect("event on a live object")`) mean the proposer proposed an event for an object that was gone; the
  propose step's `impossible` filter exists to prevent that. Treat such a panic as a bug in the proposer.
- Return `Err(Limit::Objects)` / `Err(Limit::Magnitude)` rather than wrap or saturate silently.
- When an event is applied twice in a batch to the same object, the second sees the first's effect: batch members are
  applied **in order**, one after another, though they are simultaneous in the rules (the replacement step already
  saw them all).

### Batches {#engine.events.batch}

Status: **Built**: `events/propose.rs` (`ProposeFrame`), `frames/events.rs`.

A batch is the events a CR-defined unit happens to do at once (a spell's "destroy all creatures"; all combat damage; all
state-based actions, 704.3). Simultaneity matters because: (1) replacement effects judge each event against the state
*before* any of the batch happened; (2) triggers (603.2) and leaves-the-battlefield look-back (603.10a) read the
state before and after the whole batch; (3) last known information is taken before it.

- A batch is a `BatchId`; all `EventEnv`s of it share it. A batch is proposed as one `Propose` frame
  (`propose(cause, events)`, or `ProposeFrame::mixed` for events with different causes: state-based actions).
- Events are judged one by one through the replacement step (`engine.events.propose`) while **nothing is applied**;
  each survivor moves from `queue` to `done`. When `queue` is empty, `done` is applied together by `apply_events`.
  So all replacements see the state before the batch.
- Exceptions, recorded in the code: draws that something watches (`draw_watched`, 603.11: miracle) are applied one at
  a time, because what an ability does as a card is drawn must finish before the next draw; the other events of an
  `instead` program are applied as their own batches, before the rest of the replaced event's batch (a recorded
  deviation from simultaneity; the program's move of the replaced object does join the batch: `join_replaced`).
- `max_batches_per_turn` counts batches, not events (`count_batch`).

### The propose step {#engine.events.propose}

Status: **Built**: `events/propose.rs` (`step_propose`, `handle_propose`), `events/replace.rs`, `events/modify.rs`.

`step_propose` takes the first event in `queue` and loops until the queue is empty. The order it examines an event
is fixed; it is the part of the engine most worth reading in full before changing. For the first event:

1. The game is over: stop.
2. `impossible`: a move of an object that is gone, or of a token that has left the battlefield (111.8), anything to
   a phased-out permanent (702.26b): dropped (and its companions with it: `drop_first`).
3. Built-in rewrites that need no card: a daybound card enters transformed at night (702.145b); an Aura that enters
   other than by resolving asks its putter what it enchants (303.4f), or stays put with nothing to enchant (303.4g);
   a commander going to a hand or library asks its owner about the command zone (903.9b); damage becomes
   `unpreventable` while a "can't be prevented" effect applies (615.12); a flashback spell moving anywhere moves to
   exile (702.34a); protection prevents damage (702.16e); an indestructible permanent isn't destroyed (702.12b).
4. **`Forbid` rules** (101.2): `forbidden(event, cause)` drops the event. Also here, built in: a player whose life
   can't change doesn't gain or lose life (119.7, 119.8), "can't gain life", and a concession can't be forbidden
   (104.3a). Because the loop re-examines the first event after every rewrite, Forbid is checked before the first
   replacement and again after each, so a rewrite can't turn an allowed event into a forbidden one.
   Forbid is a prohibition, not a replacement: "can't" beats "does" (101.2), and nothing "instead" happens.
5. A permanent with a stun counter that would untap loses a counter instead (122.1d), after prohibitions.
6. **Find the replacement and prevention rules that apply** (`replacements`): from `event_rules()` (the projection's
   rules; `engine.chars.*`), excluding rules already in the event's `applied` list (614.5). For a permanent
   entering, rules and characteristics come from `project_hypothetical`: the permanent as it would exist on the
   battlefield (614.12), with only the entering permanent's *own* rules that affect just it. For counters an
   entering object gets (122.6), the same.
7. Choose among candidates: copy effects first (616.1c), replacements of a destruction before those of the move it
   contains (616.1g). With none: the event is final; `damage_results` and a lifelink gain, loyalty counters (306.5b) join
   the queue and `done` takes the event. With one: apply it (asking first if "you may": `Wait::May`; declining adds it
   to `applied` so it isn't asked again). With several: the affected player (or the affected object's controller)
   chooses (`Wait::Choose`, 616.1; `affected()` falls back to the active player for an event with no clear subject).

The frame waits for a player in `Wait` (`Choose`, `May`, `Commander`, `Aura`, `Shield`, `Attacking`); `handle_propose`
resumes from the response. The frame is `Clone` and is cloned into `Next::Ask`, so its fields should stay cheap to clone.

### Replacement and prevention {#engine.events.replace}

Status: **Built**: `events/replace.rs`, `events/modify.rs`.

A rule is `Rule::Replace { pattern, cond, action, optional, ... }` (`tcg-ir`). `pattern_env` matches the pattern
against the *proposed* event (`View::Proposed`), producing the bindings the action's program reads. `replace_first`
applies the action to the first queued event:

| `ReplaceAction` | Effect on the first queued event |
|---|---|
| `Modify(changes)` | rewrite in place: a new destination or position (`To`), `Tapped`, a new `Amount`, redirect damage to a player, plus tokens, enters with counters / prepared / attacking. A companion event (`PutCounters`, `Prepare`, `JoinCombat`) is **inserted** at queue position 1 and goes through this step too (so Vorinclex sees counters an object enters with) |
| `Prevent(n)` / `PreventThen(n, program)` | reduce the damage's amount (all, or up to `n`); at 0 the event is dropped. `PreventThen`'s additional effect (615.5) is collected in `after` and run **once** for all the batch's damage it prevented (615.13), after the last damage event |
| `AsEnters(program)` | run the program (the "as it enters" choices, 614.12a), then continue |
| `Instead(program)` | remove the event; run the program in its place; the events it proposes inherit lineage and `applied` (`Inherit`) |

Invariants of this step, in the order a change is most likely to break them:

- **A rule applies at most once to an event and to everything descended from it (614.5).** `applied: Vec<RuleKey>` is
  inherited down the rewrite tree: a rewritten event keeps it, an `instead` program's events inherit it through
  `Inherit`. A rule that was offered and declined is also in `applied`. `lineage` is the id of the *original* event;
  `new_lineage` takes an id for an event that never happens. Exception, by the rules: the commander's replacement
  may apply again after others (903.9b), hence `commander_asked`.
- **Amount 0 is nothing**: after a rewrite, a damage, life, counters or tokens event of amount 0 is removed.
- **Unpreventable damage** isn't reduced; shields aren't used up by it; additional effects still happen (615.12).
- **Shields (615.7)** are recorded effects with `used`; `ShieldUsed` adds to it and `EndEffect` retires the shield when
  spent. "Prevent the next N" over several simultaneous damage events asks the player which to prevent (`Wait::Shield`).
- **Tokens (614.16)**: a replacement of "create tokens" applies once to all the creations of one batch under one
  controller (`token_group`), with N the total.
- **Entering as an Aura after copying (303.4f)**: `copied` / `aura_asked` re-ask once the copy effect exists.
- A `Pend` carries `cause`; an `instead` that moves the same object keeps the replaced event's cause where the rules
  keep the action (a discard exiled instead is still a discard: 701.9a; a destruction replaced isn't one: 701.8a).

### Damage results {#engine.events.damage}

Status: **Built**: `events/damage.rs`; lifelink in `propose.rs`.

A damage event, once final, adds its **results** (120.3) to the front of the same batch, where they go through the
step too: life loss, or poison counters for infect (120.3b); toxic poison; `-1/-1` counters for wither/infect;
loyalty removal for a planeswalker; and `ExcessDamage` (120.10) for triggers. The source's controller (read as it last
existed if it left: `chars_or_lki`) puts the counters. Lifelink (120.3f, 702.15e) is *not* one result per damage
event: gains per source accumulate in `gains` and become one `LifeGain` once the batch's damage has all settled
(119.9: to a blocker and to a player trampled over is one gain). Combat damage to a player by a commander is
recorded per physical card (903.10a) in `apply`.

### What happens after a batch {#engine.events.pipeline}

Status: **Built**: `frames/events.rs` (`apply_events`, `apply_events_after`, `after_batch`).

`apply_events(events)` is the one gate for final events. In order:

1. Drop what no longer holds: moves of gone objects; counters that can't be put (122.1, judged on the permanent
   it will be for entering ones, 122.6). Empty: return.
2. `count_batch` (limit). Take `before` (what trigger look-back reads, `before_batch`, or the caller's `earlier`),
   the current projection and controllers.
3. New `BatchId`. Take last known information for objects about to leave (`engine.state.history`).
4. Apply each event in order (`State::apply`), then `check_game_over`.
5. Record what entered as it is now (`remember_entered`).
6. `after_batch` (below), unless the game ended.
7. `remember_history` and `match_triggers` for this batch (`engine.triggers.*`: collects pending triggers into
   `Core::triggers`).
8. Players who lost in this batch leave the game (800.4a, `leave_game`).

`after_batch` derives events that follow *by rule*, not by choice, and applies them as another call of
`apply_events_after` (so it recurses; the recursion's triggers are matched before this batch's, step 7):

- 610.3 returns: a source that left returns what it exiled (queued in `follow_up`, proposed as its own batch right
  after).
- Tokens just created move from staging to the battlefield (with their attack and counters).
- `ControlChanged` for each permanent whose **projected** controller differs from before the batch
  (613.1b): control changes are discovered by diffing projections, not by an effect proposing them (`earlier`
  is passed through so triggers look back across the change, 603.10d).
- Combat consistency: a creature that stopped being a creature, or a walker that stopped being one, is removed
  from combat (506.4).
- Expiry of durations: through-next-untap, during-next-turn, until-your-next-turn/end-step, while-conditions (611.2b),
  until-control-lost; and watch conditions of spells on the stack (611.2b); the city's blessing (702.131b); the top of a
  library that must be revealed; day/night (702.145); reconfigure (702.151b).

State-based actions are **not** here. They are checked whenever a player would get priority (704.3, `engine.turn.sba`)
and proposed as one mixed-cause batch through `propose`, so they get the replacement step like anything else; triggers
waiting in `Core::triggers` are put on the stack there (603.3). `after_batch` only keeps the state consistent *between*
batches in ways the rules require immediately.

### Randomness {#engine.events.random}

Status: **Built**: `state/apply/zones.rs`, `state/apply/game.rs`.

Randomness is an event, not a function: `Shuffle`, `RandomObjects`, `RandomPlayer`, `CoinFlip`, `DieRoll`,
`ChooserDetermined` draw from `Core::rng` **inside `apply`**, and write the result into the event
(`won`, `result`, `chosen`). The log therefore contains every random result; a replay re-draws the same, and a client
that is told the log is told the result. Never call the generator from `Game`, the
interpreter or a card path: it would change the hash on an unrelated path and break replay.

## Runtime invariants {#engine.state.invariants}

Status: **Built**: `invariants.rs`, `state/check.rs`.

A rule of the Comprehensive Rules the engine must never break, whatever the cards do. A violation is a kernel bug (or a
false positive in the check), never a card's fault. Checks are always compiled, switched on with `Game::set_checked`:
off, they cost one branch per action. Checked mode is outside the rules state (not encoded, not hashed, not in
replays); on, `after_action` checks after every `respond` and `concede` and **panics** with the invariant, the
rule, the command number and the step. They are never run inside `run()` (the state between two steps of a
procedure is allowed to be inconsistent).

| # | Holds | When | Rules |
|---|---|---|---|
| 1 | every live object is listed once, in its zone's list (owner's for library/hand/graveyard); no list names a dead object; physical cards are conserved (in game + left = at setup); emblems only in command; stack data only on the stack; face-down only on battlefield/stack/exile; a face-up public object is known to all; staging empty outside a proposal | every decision | 400.1, 400.3, 400.11, 800.4a, 114.1, 708.9, 406.3 |
| 2 | no SBA left to perform, no trigger waiting, no legend-rule or commander return left, no scope open, no state trigger waiting | at priority | 704.3, 117.5, 603.3, 603.8, 704.5j, 903.9a, 734.1 |
| 2b | a state-based-action check that performed nothing is not repeated; the check reaches a fixed point (1000 passes) | in the SBA loop | 704.3 |
| 2c | the simplest SBA conditions re-derived independently of `sba_events`: life, poison, toughness, loyalty, aura, tokens off the battlefield | at priority | 704.5a, c, d, f, i, m |
| 3 | every owner, controller, decider, monarch and controlled player is still in the game | every decision | 800.4a, 726.4, 724.1 |
| 4 | a reference to a moved object is followed only with a stated reason that holds against the log (`engine.state.follow`); a resolving spell's targets that left are dropped | on use | 400.7, 608.2b |
| F3-F6 | damage cleared at turn start; combat consistent; attachments legal; public face-up objects known to all | turn start / decision / priority | 514.2, 511.3, 506.4, 704.5m-p, 400.2 |

Design points:

- 2c is *deliberately duplicate logic*: it re-derives the simple SBAs instead of calling the code that performs them,
  so a bug in `sba_events` doesn't hide itself. Don't "simplify" it into a call.
- A violation found *inside* an action (a bad follow, a target that left) can't panic there: it is stored with
  `State::found` and reported by `check_invariants` after the action.
- `take_capture_flags` is for judgement, not for failure: an effect that bound the object a move put into a hidden zone
  (400.7j speaks of public zones) is recorded for a human to read.
- A condition that is not an invariant of the engine but of the *rules text* (a creature that can't be destroyed
  keeps its lethal damage) is excluded: priority's check skips SBAs that are `forbidden`.

## Counters for tools {#engine.state.stats}

Status: **Built**: `stats.rs`.

Four relaxed atomic counters (`respond`, `legal`, `project`, `chars` calls), cheap enough to stay on. A host reads
`snapshot()`, e.g. a watcher thread that prints what grew each second, to see where a slow run spends its time. Not
part of any state.

## Checklist for a change {#engine.state.checklist}

Status: **Built** (guidance).

| You are... | Do |
|---|---|
| adding a field to `Core` | init it in `State::new`; encode it (conditionally, with a tag, after existing fields); clear it at `TurnBegan` if it is turn history; decide if scopes should roll it back (they do, it is in `Core`); add an invariant if it holds a reference |
| adding an event | variant + one family arm in `apply`; log visibility; fill-ins documented; if a card can name it, `engine.triggers.*` and the IR's `EventKind` |
| changing what a replacement does | read steps 1-7 of `engine.events.propose` first; keep `applied` inherited; keep Forbid re-checked after each rewrite |
| reading an object that may have moved | `follow` with a `Why`; for one that left, `lki`; never the "latest object with that card" |
| needing a random number | an event whose `apply` draws it and logs it |
| changing a `Debug` derive of an IR or `Chars` type | expect every hash that includes it to change; re-baseline the golden hashes on purpose |

## Decided changes {#engine.state.designed}

Status: **Designed** 2026-12-14 by the owner, from the review of this slice; the first and the third item built
2026-12-18, the others not. Each item is built in the code
and then folded into the section it changes, which loses its trap.

- **No meaning read from `Debug` text.** Everything that matches or hashes on the printed IR becomes a structural walk
  over the IR (`Walk`, `language.normal.bindings`): the state hash's compound values (`engine.state.encoding`), the
  database's derived facts (`engine.db.model`), `mentions_x` (`language.compiler.unset-x`), the hygiene leak check
  (`language.prelude.hygiene`), the interpreter's reads of it (`engine.interp.*`), the color identity
  (`variants.commander.identity`), the hashed `grant_args`, and the forms `tcg verify stale` finds a card uses
  (`cards.verify`). After it, a `Debug` change moves nothing. **Built 2026-12-18** for the database's derived facts, the
  color identity and `mentions_x` (`tcg_ir::Visit`, `language.normal.bindings`) and the hygiene check (`Sink::str`),
  folded into their sections; then for the interpreter's read (`exec.rs` `per_object`, a `Visitor`: the text search
  missed an `It` printed last in a struct, `It }`), `tcg verify stale` (`Sink::tag`, `Sink::ty`) and the prelude hash's
  parameter types; then for the state hash's compound values, the hashed `grant_args` and a granted ability's identity
  (`AbilityInst::ident`, which hashed its provenance's `Debug` text), with the next item; then the casting checks
  (`engine.casting`, trap 8), the database's looked-back kinds (typed `EventKind`s), `together`'s check in the compiler,
  and in `tcg-play` auto-pay's "sources alike", object ids and step names. **Built** in full: what is left formats
  `Debug` only to show it (labels, logs, errors).
- **Rollback follows 734.1.** A rolled-back action that shuffled a library, moved cards to one, or moved cards from one to a
  zone other than the stack, keeps the
  generator's state and the library's order (and what was revealed, as now).
- **The hashes are completed once.** `Setup::canon` writes every field (exile, scenario) with tags unique at their place;
  `Zone`, `Step`, `LossReason` get explicit tags; `enter_transformed` and `turn_marks` are encoded or stated derivable.
  The golden hashes are re-baselined once, in that commit. **Built 2026-12-18**, with the item above, folded into
  `engine.state.encoding` (`Setup::canon` had no caller, so it writes every field plainly, in order); the golden hash
  re-pinned once, the games unchanged (80 random games' event logs identical before and after).
- **"Every write of a rules fact is an event."** The principle as written in `engine.events.writer` stands: deterministic
  bookkeeping may write `Core` directly, and its list is closed. The `State::apply` doc comment is corrected to say so.
- **One computation of a spell's total cost** (601.2f), shared by the offer check and casting (`engine.casting.*`).
- Unchanged by decision: the free first mulligan reads the player count (103.5c is worded on it, `engine.turn.start`).
