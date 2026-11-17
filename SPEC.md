# SPEC — `tcg-engine`: an embeddable, deterministic Magic: The Gathering rules engine

> **§4, §5 and §10 are superseded by `docs/architectures/v0.5.md`** (2026-11-17), which also
> revises §2 (P10, P13), §7 and §8. Where they disagree, v0.5 wins. Don't implement from the
> superseded sections.

Status: Draft v0.3 · Language: Rust (stable, edition 2024), `no_std + alloc` engine core · Rules baseline: Comprehensive Rules (CR), pinned version stored in `docs/cr/`

---

## 0. What this is

`tcg-engine` is a **library** that implements the rules of Magic: The Gathering as a deterministic, embeddable state machine. It contains **no cards**. Cards are data, written in a DSL and compiled to a versioned intermediate representation (IR) that the engine executes.

The MVP is a *thin vertical slice*: vanilla creatures with simple keywords, a burn spell and a counterspell. The **architecture is the one meant for the full CR**. Everything the full rules need structurally exists from day one, even when it is empty, so that later features are additions and never rewrites.

**Design drivers, in priority order:**
1. **Correctness.** Exact CR behavior for whatever is supported.
2. **Determinism and replayability.**
3. **Computational economy.** Every operation does work proportional to *what changed*, never to *how big the game is*, and every shortcut is verified.
4. **Small footprint and portability.** Compact state, no runtime dependencies in the engine, `no_std + alloc`.
5. **Ease of extension.**

**Explicit non-goal: parallelism.** The engine is single-threaded by design, and no part of it uses threads, locks or atomics. `Game` is `Send` by virtue of being plain data. A host that wants many games running at once can run them on its own threads, but nothing in the engine is designed or optimized for that.

---

## 1. Non-negotiable principles

**P1 — A subset of the rules, never a simplification.** A rule that is supported behaves exactly as the CR says. A rule that is not supported is absent and rejected loudly at load time (§10.6). The engine never approximates a rule.

**P2 — Sans-I/O, host-driven.** The engine never does I/O, never spawns threads, never reads the clock or the environment, and never calls into host code. The host reads the pending decision, submits a response and drains events.

**P3 — Everything is data.** The game state includes the pending decision, the stack of in-progress procedures and the RNG. All of them are plain, serializable values. There are no closures, `async`, coroutines, `dyn` objects or `Rc`. Any state, *including one paused mid-resolution*, can be cloned, serialized and resumed.

**P4 — Determinism is structural.** A game is a pure function of `(rules_version, card_db_hash, setup, seed, responses)`.
- The RNG is specified and implemented in-tree, and lives in the state.
- No iteration order depends on hashing.
- No floating point is used.
- No `usize` appears in any hashed or serialized form.

**P5 — Characteristics are always derived.** Rules code never reads printed values. It reads `characteristics(obj)`, which comes from the CR 613 layer system (§4.4).

**P6 — One choke point for change.** Every mutation follows the same path:

```
proposed event → replacement pipeline (614–616) → apply() → event log → trigger dispatch (603)
```

`apply()` is the only writer, and module privacy enforces this.

**P7 — The IR is the contract; the DSL is one front-end.**

**P8 — Hidden information is first-class.** All information and all events carry a visibility, and views are computed per audience.

**P9 — N players, no fixed capacities.** The model never assumes two players or a maximum board size.

**P10 — Work is proportional to change (§5).** Nothing is recomputed on read. Derived data is recomputed only when an applied event can actually affect it, and that is decided by static read and write analysis rather than by "dirty everything".

**P11 — Every incremental structure has an oracle.** For each cache or index there is a naïve from-scratch implementation. In checked builds, the incremental result is compared against the oracle after every `apply()`. Unverified incrementality is not allowed into the codebase.

**P12 — Zero runtime dependencies in the engine.** Performance comes from data layout and algorithms, not from libraries.

---

## 2. MVP scope

### 2.1 Rules implemented exactly

| Area | CR | Notes |
|---|---|---|
| Starting the game | 103 | Random starting player, shuffle, opening hands, London mulligan (103.5) |
| Ending the game | 104 | Loss by life, by drawing from an empty library, by concession (any time); draws |
| Mana, symbols, costs | 106, 107.4, 118 | `{W}{U}{B}{R}{G}{C}` and generic mana; mana costs only |
| Objects, permanents, zones | 109, 110, 400–406 | All CR zones exist. An object that changes zones becomes a new object (400.7) |
| Targets | 115 | Including "any target" (115.4) and target re-checks on resolution |
| Timing and priority | 117 | Full loop. State-based actions and triggers are handled before priority (117.5) |
| Life, damage | 119, 120 | |
| Card types | 300–305, 307 | Land, creature, instant, sorcery. Intrinsic basic land mana abilities (305.6); one land per turn |
| Summoning sickness | 302.6 | |
| Turn structure | 500–514, 703 | All steps; turn-based actions; mana pools empty between steps (500.4) |
| Combat | 506–511 | Several blockers per attacker; damage division per the current CR (no damage assignment order) |
| Casting | 601 | Full 601.2a–i, with rollback of illegal actions |
| Mana abilities | 605 | Intrinsic land abilities |
| Resolution | 608 | |
| Counter | 701 | |
| State-based actions | 704 | 704.5a, 704.5b, 704.5f, 704.5g |
| Keywords | 702 | Flying, reach, haste, vigilance, defender |

### 2.2 Card pool

- At most **50 invented non-land cards**, plus basic lands.
- The only abilities allowed are MVP keywords and spell abilities built from `deal damage`, `counter`, `draw`, `destroy`, `gain life` and `lose life`.
- There are no static abilities, continuous effects, triggered abilities, replacement effects or non-mana activated abilities. The DSL can express these (§10.3), but the engine gates them out (§10.6).

### 2.3 Built but empty in the MVP

These exist and have tests for their empty behavior:
- the layer system;
- the replacement pipeline;
- trigger dispatch;
- the continuous-effects registry;
- TurnPlan insertion;
- the combat requirement solver;
- multi-face layouts.

---

## 3. Workspace and dependency policy

```
tcg/
├── crates/
│   ├── tcg-ir/        # IR types, versioning, canonical encoding + hash.   deps: none (opt: serde)
│   ├── tcg-engine/    # Rules kernel. no_std + alloc. #![forbid(unsafe_code)]. deps: tcg-ir (opt: serde)
│   ├── tcg-assist/    # Host helpers on the public protocol only: auto-pay, pass policies, composites.
│   ├── tcg-dsl/       # DSL → IR compiler, prelude, formatter. Tooling: deps allowed.
│   ├── tcg-harness/   # Single-threaded game runner, random agent, replay/scenario runner, benches.
│   └── tcg-cli/       # check | fmt | run | replay | bench
├── cards/             # *.card sources + prelude.card
├── tests/{cr,replays}/
└── docs/{cr,adr}/
```

**Dependency rules:**
- `tcg-ir` and `tcg-engine` have **zero non-optional runtime dependencies**. The only optional one is `serde`, behind a feature.
- The PRNG, the shuffle, the hash, the bitsets and small-vector types are all implemented in-tree. Each is a few dozen lines and is fixed by test vectors.
- Tooling crates (`tcg-dsl`, `tcg-cli`) and dev-dependencies (bench and property-test frameworks) may use external crates, because they are never linked into an embedder's engine.

**Portability.** The engine builds for any target that has `alloc`: native, `wasm32-unknown-unknown` and embedded with an allocator. FFI and WASM wrappers are post-MVP crates.

---

## 4. Kernel architecture

### 4.1 State layout

**Object arena.**
- Objects live in a `Vec<Slot>` arena with a free list.
- `ObjectId = (slot: u32, generation: u32)`. The generation is bumped every time a slot is reused, so an ID is never reused, stale references are detected in O(1), and lookup is a single index.
- A zone change frees the old slot and allocates a new one, which implements 400.7 directly.
- The order of the free list is deterministic.

**Hot/cold split.** The arena row stays small: ≤ 64 B is the target and ≤ 128 B the hard limit. Rarely touched data lives out of line.

```rust
struct Object {                    // hot, in arena row
    gen: u32,
    def: DefRef,                   // CardId + face | TokenDef | Ability{of, idx} | Copy
    card: CardInstanceId,          // physical card (u32::MAX = none)
    owner: PlayerId, controller: PlayerId,   // u8 each; base controller (layer 2 may differ)
    zone: ZoneRef,                 // kind + owner + position hint
    status: u8,                    // tapped / flipped / face-down / phased-out bits (110.5)
    damage: u32,
    timestamp: u32,
    control_since: u32,            // turn number, summoning sickness (302.6)
    counters: CounterRef,          // index into side table; NONE in the common case
    cold: ColdRef,                 // index into side table: stack data (targets, modes, X), etc.
}
```

**Players.** Players are stored in a `Vec<PlayerState>`: life, mana pool, land drops used, flags and zone handles.

**Zones.**
- Ordered zones (library, graveyard, stack) are `Vec<ObjectId>`. Unordered zones are a `Vec` plus a membership bitset.
- Libraries draw from the end of the vector, so a draw is O(1).

**Scratch buffers.** These are reused buffers for legal-action lists, selector results and event batches. They live in `Game` but outside the hashed and serialized state, so hot paths do not allocate in steady state.

### 4.2 Procedure stack: explicit continuations

The kernel is an interpreter over a stack of `Frame` values. Examples are `GameStart`, `Turn`, `Step`, `Priority`, `Cast` (one variant per 601.2 sub-step), `Resolve` (an IR program counter plus locals), `DeclareAttackers`, `DeclareBlockers`, `CombatDamage` and `Cleanup`.

`run()` advances frames until a decision is needed or the game ends.

- **Rollback of illegal actions** (for example a failed payment) uses an **undo journal**. The `Cast` frame opens a journal, `apply()` records inverse operations while it is open, and rollback replays them backwards. This costs O(changes), not O(state).
- No async or generators are used (ADR-001).

### 4.3 Event pipeline and dispatch

```
ProposedEvent ──► replacement index lookup by event kind ──► (choose if >1) ──► apply()
                                                                                  │
         write-set (static per event kind) ◄──────────────────────────────────────┤
                    │                                                             ▼
                    ├─► invalidate derived data whose read-set intersects (§5.2)   event log
                    ├─► SBA candidate marking (§5.4)                              (visibility-tagged)
                    └─► trigger dispatch: listeners indexed by event kind (§5.5)
```

- Events are `#[non_exhaustive]` and compact: ≤ 32 B, with large payloads interned.
- Replacement effects and triggers are both found through **indices keyed by event kind**. An event never scans every object (§5.5).
- **Last known information is created on demand.** When an object leaves a zone, an LKI snapshot is kept only if something references the object (a target, an effect source, a pending trigger) or a leave-listener is registered. A reference count per object tracks this, and the snapshot is freed when the count reaches 0.

### 4.4 Characteristics and layers

- `characteristics(obj)` returns a compact, cached `Chars`:
  - type, supertype and subtype bitsets;
  - a color byte;
  - power and toughness;
  - an intrinsic-keyword bitset;
  - an `AbilitySet` handle: printed abilities by reference, plus a delta list only when layer 6 has changed them.

  In the common case nothing is allocated.
- The cache is computed from copiable values plus continuous effects, layer by layer (1–7 and sublayers), ordered by timestamp and dependency (613.8).
- The layer of an effect is derived from what it modifies. Authors never state layers.
- **Recomputation is triggered by invalidation (§5.2), never by reads.** Reads are O(1).
- In the MVP the effects registry is empty, so `Chars` = copiable values plus counters. The path is still the real one.

### 4.5 Turn structure, priority, SBA

- **TurnPlan** is a queue of steps. Extra turns, phases, combats and first-strike damage steps are queue edits. Turn-based actions are a table attached to steps.
- **The priority loop** follows 117.5: SBA fixpoint → triggers to the stack → repeat until stable → give priority → resolve or advance when all players pass in succession.
- **State-based actions** are a registry of checks performed simultaneously as one batch (704.3). Which objects get checked is decided by candidate marking (§5.4), not by a full scan.

### 4.6 Casting

`Cast` frames implement 601.2a–i:
1. announce;
2. modes;
3. X;
4. targets;
5. division;
6. total cost;
7. mana abilities;
8. pay;
9. becomes cast.

Every choice is a decision. Any illegality rolls back through the journal. Activated abilities (602) will reuse the same sub-steps.

### 4.7 Combat

- **Declarations** go through a restriction and requirement checker. Keywords contribute restrictions, for example flying and defender.
  - With restrictions only, which is the case in the MVP, validating a declaration is linear.
  - Maximizing requirements (508.1d / 509.1c) is an optimization problem. With requirements, the engine runs it only when requirements are actually present, and it runs on small instances.
- **`CombatDamage`** is parameterized by a "deals damage this step" predicate, so first strike is a TurnPlan edit plus a predicate.
- **Damage division** among multiple blockers is a decision, per the current CR.

### 4.8 Keywords are abilities

A keyword is an `AbilityDef::Keyword`, so layer 6 can later grant or remove it.

- **Intrinsic keywords** (flying, reach, haste, vigilance, defender, and later trample and similar) implement engine `KeywordRules` hooks.
- **Sugar keywords** (prowess and similar) are prelude macros.
- The intrinsic-keyword *bitset* in `Chars` is a derived cache for O(1) checks. It is not the model.

### 4.9 Mana

- A pool is a small multiset of `ManaUnit { kind, source, restrictions }`. In the MVP `restrictions` is empty.
- Payment is a decision loop.
- **Affordability** is an exact check, not a search (§5.6).

### 4.10 Targets

- Targets are stored as `ObjectId | PlayerId` together with the predicate they were chosen under.
- Re-checking on resolution evaluates the predicate against current `Chars`.
- If the generation does not match, the target is illegal, as 400.7 requires.

---

## 5. Computational model

This section turns P10 into concrete mechanisms. Notation: *P* = number of permanents, *H* = hand size, *E* = number of active continuous effects, *L(k)* = listeners for event kind *k*.

### 5.1 Baseline rule

Every derived fact falls into exactly one of three categories:
- **(a)** computed on demand, and cheap by construction;
- **(b)** cached and invalidated by read and write sets (§5.2);
- **(c)** maintained incrementally as an index.

Every (b) and (c) structure has an oracle (P11), and the `checked` cargo feature compares them after every `apply()`. CI runs the full test suite with `checked` enabled.

### 5.2 Static read and write sets

- **Fields.** The state is partitioned into coarse **fields**: `Zones`, `Control`, `Types`, `Pt`, `Counters`, `Damage`, `Life`, `Tapped`, `Stack`, `Turn` and so on. A field set is a `u32` bitmask.
- **Write sets.** Every event kind has a static write set. For example, `DamageDealt` writes `{Damage, Life}`, and `ZoneChanged` writes `{Zones, Stack, …}`.
- **Read sets.** Every derived structure has a read set:
  - the characteristics cache reads `{Zones, Control, Types, Counters}`, plus whatever the active effects' IR reads;
  - IR read sets are computed by the DSL compiler with a simple abstract interpretation over selectors and quantities.
- **Invalidation** happens only when a write set intersects a read set. For example, damage marked on a creature does **not** invalidate characteristics unless some active effect reads `Damage`.

This is deliberately coarse. It is cheap, predictable and obviously sound (P11). Finer-grained per-object dependency graphs are not used until a profile justifies them.

### 5.3 Characteristics recomputation

- **With no continuous effects** (the MVP): O(1) per object, and only for objects touched by an invalidating event.
- **With effects:** each effect keeps an *affected set*, the result of its selector, which is maintained through the indices of §5.7. Recomputation is limited to objects in the union of the affected sets of the effects that were invalidated, costing O(affected · applicable effects).
- **Layer dependencies (613.8)** are only possible between effects that modify types, abilities, text or control, which is known statically from the IR. When a dependency-capable effect is active and invalidated, the engine falls back to a full layer recomputation, O(P · E). This is rare, and it is correct.

### 5.4 State-based actions

- Each SBA check declares the fields it reads.
- An applied event marks *candidates*: the objects or players in its payload whose fields intersect an SBA read set. For example, `DamageDealt(to = c)` marks `c` for the lethal-damage check, and a toughness change marks the affected objects.
- The SBA fixpoint examines only candidates: O(changed), not O(P).
- The oracle runs a full scan in checked builds.

### 5.5 Triggers and replacements

- Listener indices are `[Vec<ListenerRef>; EventKind::COUNT]`.
- They are maintained when objects with triggered or replacement abilities change zones, or gain or lose those abilities (on characteristics recomputation).
- Dispatching an event costs O(L(kind)). A board of 200 vanilla creatures adds no cost to a draw event.

### 5.6 Mana affordability

- Each mana source contributes the set of mana types it can produce. The pool contributes concrete units.
- Whether a cost can be paid is a bipartite **b-matching** between pips and sources. With at most 6 mana types, it is decided exactly with Hall's condition over subsets of types:
  - O(2^6 · S) per query, where S is the number of sources;
  - no search over tapping combinations.
- Legal-action generation calls this once per castable card: O(H · 64 · S) in the worst case. It is cached until a `{Tapped, Zones, Mana}` write.
- The same structure gives `tcg-assist`'s auto-payer an optimal payment plan.

### 5.7 Selector evaluation and indices

- Battlefield indices are bitsets keyed by **(controller × card type)** and **(keyword)**. They are maintained on zone changes and characteristics recomputation.
- A selector compiles to `index intersection → residual predicate`. For example, "creatures you control with power ≥ 3" becomes `bits[you][Creature]`, a 64-way AND, followed by a power check over the survivors.
- `count(selector)` is a popcount when the selector is fully index-backed.

### 5.8 Effect execution

- IR bodies are lowered once into flat bytecode in `CardDb`.
- Execution makes one pass, with no re-parsing. Selector results go into scratch buffers.
- The per-statement cost is the cost of its selector plus the cost of the events it proposes.

### 5.9 Complexity budget

| Operation | Bound |
|---|---|
| `characteristics(obj)` read | O(1) |
| Event dispatch | O(L(kind)) + O(replacements for kind) |
| SBA check after an event batch | O(candidates) |
| Selector with index-backed type and controller filters | O(P/64 + matches) |
| Priority `legal()` | O(H · 2^6 · S + activatable abilities); cached between relevant writes |
| Target re-check on resolution | O(targets) |
| Clone / snapshot | O(state size): one pass over flat arrays |
| State hash | O(state size), on demand |

A change that worsens any bound requires an ADR.

---

## 6. Memory model

| Item | Budget |
|---|---|
| Hot object row | ≤ 64 B target, ≤ 128 B hard limit |
| Typical 2-player game state (~150 objects), excluding log | ≤ 64 KiB |
| Pathological board (10,000 tokens) | ~1.5 MB: linear, ≤ 150 B per object including indices |
| Event log entry | ≤ 32 B; retention `Full` / `Window(n)` / `None` |
| Replay | ≤ 8 B per response + setup + checkpoints |
| `CardDb` | Shared via `Arc`, not per game; a few KiB per card |

The target of "a whole game in a few MB" therefore holds even in degenerate cases. In a typical game the state is about two orders of magnitude smaller. **What grows is the event log, not the state**, so log retention is the host's choice.

---

## 7. Decision protocol (embedding surface)

```rust
pub struct Pending { pub id: DecisionId, pub player: PlayerId, pub kind: DecisionKind }

#[non_exhaustive]
pub enum DecisionKind {
    Mulligan, PutOnBottom { n: u32 },
    Priority,                                    // play land | cast | activate | pass
    ChooseMode { of: ObjectId }, ChooseTarget { of: ObjectId, slot: u16 },
    PayCost { of: ObjectId },                    // atomic: activate mana ability | spend unit | finish
    DeclareAttacker, DeclareBlocker,             // atomic pairs | done
    AssignCombatDamage { attacker: ObjectId },
    OrderTriggers { ids: Vec<ObjectId> },
    ChooseReplacement { event: EventRef },
    ChooseObjects { reason: ChoiceReason, min: u32, max: u32 },
    ChooseNumber  { reason: ChoiceReason, min: u32, max: u32 },
}
```

- **Atomic decisions are native.** Combinatorial choices are broken down into sequences of small decisions ending in `Done`. Composite helpers live in `tcg-assist`.
- **Canonical order.** `legal()` returns responses in a deterministic order derived from the state, so an index is a stable encoding.
- **Atomicity.** `respond` validates the `DecisionId` and the response. If either is invalid it returns `RulesError` and leaves the state unchanged.
- **Concession** (104.3a) is accepted at any time.

---

## 8. Hidden information

- **Knowledge.** Each object carries `known_to: PlayerSet`. The order of a library is never known unless an effect reveals it.
- **Audiences.** `view(audience)` and `events(cursor, audience)` return redacted projections for `Player(id)`, `Spectator` or `Omniscient`. For example, an opponent sees "P1 drew a card".
- **Secret randomness.** For networked or adversarial hosts, the seed is known only to the host. Alternatively, `SetupConfig::external_entropy` makes every shuffle consume host-supplied entropy, which is recorded in the replay. Clients holding the replay prefix then cannot predict future shuffles.

---

## 9. Determinism, replays, snapshots

- **PRNG.** In-tree **PCG64** (XSL-RR 128/64), fixed by test vectors.
- **Shuffle.** Fisher–Yates with Lemire's unbiased bounded sampling, also in-tree and fixed by test vectors.
- **Replay = commands.**

  ```rust
  pub struct Replay {
      format_version: u32,
      rules_version: Version,
      card_db_hash: Hash128,
      setup: GameSetup,                 // format config, players, decklists, seed
      responses: Vec<(DecisionId, Response)>,
      entropy: Vec<u64>,                // only if external_entropy
      checkpoints: Vec<(DecisionId, Hash128)>, // e.g. every turn: desync detection
  }
  ```

  The event log is derived from the replay and verified against the checkpoints. Replays are also the format for tests and bug reports.
- **Hash.** An in-tree 128-bit non-cryptographic hash (for example XXH3-128 or wyhash-derived), computed over a canonical encoding: fixed little-endian widths, arena slots in order, and no `usize`. It is identical on x86-64, aarch64 and wasm32, and CI enforces this.
- **Snapshots.** `Game: Clone` costs one pass over flat arrays: tens of KiB, microseconds. With the `serde` feature, a full snapshot can be resumed anywhere, including mid-resolution.

---

## 10. Card model and DSL

### 10.1 IR: the minimal definition of a card

The IR stores only what the CR does not derive:
- color comes from the mana cost unless the card has a color indicator (202.2);
- mana value is computed (202.3);
- a basic land's mana ability comes from its subtype (305.6);
- layers are derived from what an effect modifies.

```rust
pub struct CardDef { name: Name, layout: Layout, faces: Vec<FaceDef>, meta: Meta }  // meta: opaque host data

pub struct FaceDef {
    name: Name,
    mana_cost: Option<ManaCost>,         // None ≠ {0}
    color_indicator: Option<ColorSet>,
    supertypes: TypeBits, types: TypeBits, subtypes: SubtypeList,
    power: Option<PtValue>, toughness: Option<PtValue>,   // Fixed(i32) | Cda(Quantity)
    loyalty: Option<u32>, defense: Option<u32>,
    abilities: Vec<AbilityDef>,
}

pub enum AbilityDef {
    Keyword(KeywordInstance),
    Spell(Effect),
    Activated { cost: Cost, effect: Effect, timing: Timing, mana: bool },
    Triggered { trigger: TriggerSpec, condition: Option<Cond>, effect: Effect },
    Static(StaticSpec),                  // Continuous | Replacement | RuleMod
}

pub struct Effect { modes: Option<ModeSpec>, targets: Vec<TargetSpec>, body: Vec<Stmt> }

pub enum Stmt { Act(Action), If{..}, ForEach{..}, Choose{..} }

#[non_exhaustive]
pub enum Action {
    DealDamage { amount: Quantity, to: Ref },
    Counter { what: Ref },
    Draw { who: PlayerRef, n: Quantity },
    Destroy { what: Ref },
    GainLife { who: PlayerRef, n: Quantity },
    LoseLife { who: PlayerRef, n: Quantity },
    Native(NativeId),                    // escape hatch, §10.7
    // post-MVP: Exile, Sacrifice, Discard, Mill, Tap, Untap, Create, AddCounters, ApplyContinuous, …
}
```

The compiler attaches to every `Effect` and `StaticSpec` its **read set** and the **event kinds it listens to** (§5.2, §5.5).

### 10.2 MVP cards

```
card "Bramble Bear"      { cost {1}{G}   type creature — bear      pt 2/2 }
card "Cliffside Roc"     { cost {3}{W}   type creature — bird      pt 2/3   flying  vigilance }
card "Ashen Pup"         { cost {R}      type creature — dog       pt 1/1   haste }
card "Brinewatch Sentry" { cost {1}{U}   type creature — wall      pt 0/4   defender  reach }

card "Ember Bolt" {
    cost {R}
    type instant
    spell {
        target t: any
        deal 3 damage to t
    }
}

card "Hard No" {
    cost {U}{U}
    type instant
    spell {
        target t: spell
        counter t
    }
}

card "Snuff the Spark" {
    cost {1}{U}
    type instant
    spell {
        target t: spell & creature
        counter t
    }
}

card "Forest" { type basic land — forest }
```

### 10.3 Already expressible, gated out of the MVP

```
card "Banner of the Grove" {
    cost {2}{G}
    type enchantment
    static { creatures you control get +1/+1 }            // layer 7c (derived)
}

card "Kiln Keeper" {
    cost {1}{R}
    type creature — goblin
    pt 1/1
    activated {T}: add {R}
}

card "Mournful Herald" {
    cost {2}{B}
    type creature — spirit
    pt 2/2
    triggered when this dies: draw 1
}

card "Stoneward Sigil" {
    cost {1}{W}
    type enchantment
    static replace damage d to you { prevent 1 of d }
}

card "Gale Strider" {
    cost {2}{U}
    type creature — elemental
    pt 2/2
    flying
    ward {2}
}
```

### 10.4 Type system

References are typed: `Player`, `Permanent`, `StackObject`, `Card(zone)` and `Damageable = Player | Creature | Planeswalker | Battle`.

Each action requires a type. For example:
- `counter t` requires `t: StackObject`;
- `deal N damage to t` requires `t: Damageable`.

Errors carry source spans.

Effects always terminate: `for each` ranges over a finite selector, and there is no recursion.

### 10.5 Prelude and pipeline

- **Prelude.** `prelude.card` holds named selectors (for example `any`), intrinsic keyword declarations and sugar keyword macros (for example prowess).
- **Pipeline:**

  ```
  source → lossless CST → AST → macro expansion → name resolution → type check
         → read-set / listener analysis → IR → capability check → canonical encoding → Hash128
  ```

### 10.6 Capability gating

- The engine exports `capabilities()`.
- `CardDb::from_ir` rejects any card that uses an unimplemented feature and names the feature and its CR rule in the error.
- With `--allow-unsupported`, the database still builds but those cards are unplayable, and game setup rejects any deck that contains them.

Cards can therefore be authored ahead of the engine, and the engine never runs a card it would get wrong.

### 10.7 Native escape hatch

Some real cards do not fit any reasonable closed vocabulary. Every serious engine ends up with per-card code, and pretending otherwise turns the DSL into a bad general-purpose language. To keep that from happening:
- `Action::Native(NativeId)` refers to a Rust implementation registered when the `CardDb` is built.
- Native effects use **only** the public kernel interface: proposing events, opening decisions through a `NativeFrame` that carries a small serializable state enum, and evaluating selectors. They must be deterministic and must declare their read set.
- Every native effect is tracked as an open issue against the DSL ("vocabulary gap"). Recurring patterns get promoted into the IR.
- No MVP card uses this mechanism. It exists so that later cards do not distort the language.

---

## 11. Public API

```rust
pub struct CardDb;                       // immutable; share via Arc
impl CardDb { pub fn from_ir(set: CardSet, caps: &Capabilities) -> Result<Self, DbError>; pub fn hash(&self) -> Hash128; }
pub fn capabilities() -> Capabilities;

#[derive(Clone)]
pub struct Game;
impl Game {
    pub fn new(db: Arc<CardDb>, setup: GameSetup) -> Result<Self, SetupError>;
    pub fn status(&self) -> Status;                                   // Pending(&Pending) | Over(&Outcome)
    pub fn legal(&self, out: &mut Vec<Response>);
    pub fn respond(&mut self, id: DecisionId, r: Response) -> Result<(), RulesError>;
    pub fn concede(&mut self, p: PlayerId) -> Result<(), RulesError>;
    pub fn view(&self, a: Audience) -> View<'_>;
    pub fn events(&self, since: EventCursor, a: Audience) -> Events<'_>;
    pub fn state_hash(&self) -> Hash128;
    pub fn replay(&self) -> Replay;
    pub fn from_replay(db: Arc<CardDb>, r: &Replay) -> Result<Self, ReplayError>;
    pub fn set_event_retention(&mut self, r: Retention);
}
```

- Every public enum and every config struct is `#[non_exhaustive]`.
- No panics across the API.
- **Errors:**
  - `RulesError`: the host's input was invalid. The state is unchanged.
  - `EngineFault`: an internal invariant was violated. The game is poisoned and the error carries a reproducing replay.

---

## 12. Testing

- **CR-tagged scenarios.** Each test is annotated `#[cr("…")]`, and `docs/cr/coverage.md` is generated from the annotations. Scenarios use the replay format plus assertions, so tests, replays and bug reports share one format.
- **Oracle checks (P11).** The `checked` feature compares every incremental structure against its from-scratch oracle after every `apply()`: characteristics cache, battlefield indices, listener indices, SBA candidates, affordability cache and LKI reference counts. All tests and fuzzing run with it enabled.
- **Property tests:**
  - physical cards are conserved;
  - no `ObjectId` is reused;
  - no SBA applies whenever a player has priority;
  - journal rollback restores the exact state hash;
  - replays round-trip;
  - `legal()` is non-empty and every element of it is accepted.
- **Fuzzing.** The DSL compiler and the engine driven by arbitrary choice indices must never panic.
- **Cross-platform determinism.** The golden replays produce identical hashes on x86-64, aarch64 and wasm32.
- **Benchmarks.** Benches verify the complexity budget (§5.9) by scaling the board and checking that costs stay flat or linear as declared. This catches asymptotic regressions, not just constant-factor ones.

---

## 13. Extension map

| Future feature | Extension point |
|---|---|
| Anthems, pumps, ability grant/removal, control change | `ApplyContinuous` / `StaticSpec::Continuous` → layers §4.4, §5.3 |
| Prevention / replacement | Replacement index + pipeline §4.3, §5.5 |
| Triggers, delayed triggers | Listener index §5.5 + on-demand LKI §4.3 |
| Activated abilities | `Activate` frames reusing `Cast` sub-steps §4.6 |
| First strike, double strike, trample, deathtouch, lifelink, menace | `KeywordRules` + TurnPlan edit + damage predicate §4.7–4.8 |
| Attack/block requirements | Requirement solver §4.7 |
| Planeswalkers, battles | Types + `Damageable` + generic damage to permanents |
| Tokens, copies | `DefRef::{Token, Copy}` + layer 1 |
| MDFC, split, adventure | `Layout` + `faces` |
| Extra turns, phases, combats | TurnPlan edits |
| Multiplayer, Commander | N players + command zone + `FormatConfig` |
| Weird one-offs | `Native` escape hatch §10.7 |

---

## 14. Milestones

| # | Content |
|---|---|
| M0 | **Skeleton.** Arena, IDs, frames, `apply()` choke point, journal, field read/write sets, PRNG and shuffle, hash, replay, decision protocol, views, `checked` oracle framework, cross-platform CI. |
| M1 | **Game flow.** Setup + mulligan, TurnPlan, priority loop, SBA registry with candidate marking, basic lands, mana pool, land drop, concession and decking. |
| M2 | **Casting and the stack.** Full 601, affordability + payment loop, 608, targets, bytecode interpreter. Vanilla creatures, Ember Bolt, Hard No. |
| M3 | **Combat.** Restriction checker, multiple blockers, damage division, the MVP keywords. |
| M4 | **DSL toolchain.** Type checker, read-set analysis, prelude, formatter, capability gating; full MVP card pool. |
| **M5** | **Architecture probe (gate).** Four cards, one for each risky subsystem: an ETB trigger, an "until end of turn" +2/+2 (layer 7c, duration), a damage-prevention shield (replacement), and a dies trigger that reads LKI. The card pool is not expanded until these pass with `checked` enabled. |
| Next | Triggers → activated abilities → continuous effects → replacement → more keywords → tokens → multiplayer. |

---

## 15. Risks and known tensions

1. **Incrementality is the main source of bugs in real engines.** Forge and XMage both have histories of stale-state bugs. The mitigation is P11: oracles in `checked` builds and coarse read sets first. Finer tracking is added only when a profile proves it necessary *and* it comes with its own oracle.
2. **The vanilla MVP validates very little of the architecture.** Bolt and a counterspell exercise the stack and priority, but not layers, replacements, triggers or LKI, which are where the redesign risk is. Hence the M5 gate.
3. **"Full CR" is a horizon, not a milestone.** Mature engines represent more than a decade of work each. The realistic, testable promise is *exactly CR-correct for every supported feature, with everything else rejected*. Capability gating and CR coverage tracking make that promise measurable.
4. **Some CR procedures are inherently non-local.** The layer dependency ordering of 613.8 and requirement maximization in combat cannot be made O(changed) in general. The spec bounds them and makes them rare (§5.3, §4.7) rather than pretending they are incremental.
5. **The DSL is a lossy encoding of Oracle text.** The escape hatch (§10.7) and vocabulary-gap tracking keep this loss explicit instead of letting it leak into the language design.

---

## 16. Architecture decision records (summary)

| ADR | Decision | Rejected alternative | Why |
|---|---|---|---|
| 001 | Explicit procedure frames | `async`/coroutines | Cannot be cloned or serialized; violates P3 |
| 002 | Command-sourced replays; event log derived and checkpointed | Pure event sourcing | Minimal data; replay validates the engine itself |
| 003 | Characteristics always derived via layers | Printed values now, layers later | "Later" means touching every rule site |
| 004 | Keywords are abilities (hooks or macros); bitset only as cache | Card bitflags as the model | Layer 6 must be able to grant or remove them |
| 005 | IR is the contract; DSL is one front-end | Engine parses DSL | Small engine, multiple front-ends, IR hash pins replays |
| 006 | Capability gating at load | Best-effort or `todo!()` | Never silently wrong |
| 007 | Atomic decisions native; composites in `tcg-assist` | Bulk decisions native | Bounded branching; helpers can't break rules |
| 008 | Sans-I/O pull API | Callbacks / agent trait in engine | Embeddable anywhere, including FFI and WASM |
| 009 | Flat arena + generational IDs + undo journal | Persistent collections (`imbl`) | Better locality and fewer pointer chases on reads, which dominate; zero deps; clone of tens of KiB is cheap enough since search parallelism is a non-goal |
| 010 | Coarse static read/write sets + indices + oracles | Recompute everything / fine-grained reactive graph | Recompute-all wastes work; fine-grained graphs are a bug farm; coarse sets are sound, cheap and verifiable |
| 011 | Zero-dependency engine, in-tree PRNG, shuffle and hash | `rand`, `blake3`, `imbl`, `rayon` | Output stability, portability (`no_std`), auditability |
| 012 | Single-threaded engine; no concurrency features | Parallel batch runner in-tree | Not a card engine's job; plain-data `Game` already lets hosts parallelize if they want |
| 013 | Native escape hatch, tracked as vocabulary gaps | Ever-growing DSL | Keeps the language small and honest |