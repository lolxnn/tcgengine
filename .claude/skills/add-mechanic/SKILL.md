---
name: add-mechanic
description: Implement a new Magic rules mechanic end to end in the tcg-engine workspace (IR, capability gate, kernel via apply(), oracles, DSL syntax, authoring docs, tests, card conversion). Use for any engine "wave" work, e.g. adding a keyword, action, cost, trigger kind, static ability or zone mechanic.
---

# Adding a mechanic (one "wave" step)

The engine is a deterministic, sans-I/O MTG rules kernel (SPEC.md). Non-negotiables: P1 (exact
CR behavior or rejected at load), P6 (one choke point for change), P10/P11 (incremental structures
each have an oracle). Work on branch `m12`, and commit once per wave after the gate passes.

## 0. Read the rules, don't recall them

The Comprehensive Rules are in `docs/cr/cr.txt` (effective Nov 6, 2026). Look up every rule you
implement or cite:

```sh
grep -n "^702.19" docs/cr/cr.txt | tr -d '\r'      # a rule and its subrules
grep -n "Handling Illegal" docs/cr/cr.txt          # find by title (it's rule 734)
```

Subrules skip the letters l and o. Things that were wrong from memory before: illegal actions
are 734, current 510.1c is a free division (no damage-assignment order), and trample's "lethal"
counts damage already assigned this step (702.19b).

## 1. IR (`crates/tcg-ir/src/card.rs`, `analysis.rs`)

- Add the enum variant (Keyword / Action / Selector / StaticSpec / …).
- **Add its `Canon` arm with a new, never-reused tag.** The card DB hash depends on it.
- Add read sets in `analysis.rs` (`selector_reads`, `action_reads`, `ability_with_info`).
- `card.rs` is not rustfmt-formatted (it's inside a `ser!` macro), but most other files are.

## 2. Capability gate + lowering (`crates/tcg-engine/src/db.rs`)

- `check()` decides supported vs `unsup(feature, "CR rule")`. Anything unimplemented must stay
  rejected, with a precise rule number.
- Lower into bytecode `Op` (`lower_stmt_in`). Object operands are `Operand::{Target, It}`.
- Static keyword-like facts go into the base `Chars` (`base_chars`).

## 3. Kernel

- **State writes only in `state/apply.rs`, through the journaled primitives** (`p_obj`,
  `p_scalars`, `p_combat`, `p_effects`, `p_triggers`, …). Module privacy enforces this. A new kind
  of state needs a primitive plus an `Undo` variant in `state/journal.rs`, and must be added to
  `State::canon` (the hash).
- Each event method ends with `commit(ev, vis)`, which handles log, invalidation, SBA candidates
  and trigger dispatch. New event kinds go in `tcg-ir/src/fields.rs` (EventKind) and
  `engine/src/event.rs` (Event, `kind()`, `write_set`).
- Characteristics are derived (P5). Keyword bits are in `chars::kw` (u32), plus protection,
  landwalk and basic_types. `chars::apply_keyword` is the single mapping used by printed
  abilities, layer-6 grants and selectors.
- Combat lives in `combat.rs`; selectors and targeting in `select.rs` (`legal` = matches +
  targetable); resolution is `game.rs::run_ops`; SBAs are in `sba.rs` (candidate-driven, with
  an oracle full scan).
- New derived or incremental data needs an oracle in `state/oracle.rs`. Abilities on the stack
  have default characteristics, and the oracle must mirror such special cases.
- Decisions must stay atomic and never trap a player: if a declaration can become illegal (e.g.
  menace), offer `Cancel`. Auto-skip decisions with a single legal response.

## 4. DSL + docs

- Syntax in `crates/tcg-dsl/src/compile.rs`, with type checks that give spanned, explanatory errors.
- **Update `docs/card-authoring.md` in the same change.** It's what the converter LLM reads.
- Add cases to `crates/tcg-dsl/tests/dsl.rs` (errors, and the fuzz test must keep passing).

## 5. Tests (see the `engine-testing` skill)

- CR scenario tests tagged `/// CR: 702.19b, …` (regenerate `docs/cr/coverage.md` with
  `scripts/cr-coverage.sh`). Use one-mana **lab cards** (`tcg_harness::lab_cards`) and
  `Driver::board(db, [&[p0 cards], &[p1 cards]], [land0, land1])`. The lands must be able to
  pay for every wanted card.
- Convert newly expressible real cards (`convert-card` skill) and run the M12 gate.

## Where things live (wave 3a)

- `abilities.rs`: `prog_of` (program of any stack object), mana abilities (`mana_options`,
  `activate_mana`, `contribution`/`profile` for affordability), `can_activate`.
- Activation reuses the `Cast` frame (`Cast.ability = Some((source, idx))`): announce →
  targets → non-mana costs ({T}, sacrifice) → mana → `AbilityActivated`. Stack objects encode
  ability kind in `Object.ability` (`NOT_ABILITY`, trigger index, or `ACTIVATED | idx`).
- Tokens: `CardDb::from_ir` derives a synthetic card per distinct `TokenDef` (`info.token`, never
  in decks). 704.5d is an SBA candidate on any token zone change.
- Selector evaluation takes the `CardDb` (`select::matches(st, db, …)`) for definition data
  such as subtypes.
- Events that name a source carry its `card: CardId` (hosts and coverage tests need names after
  the object is gone).

## Pitfalls hit before

- 115.5 is about objects *on the stack*. Before activation the "source" passed to targeting is a
  permanent, which its own abilities may target.
- In scenario tests, a player's lands untap only in *their* untap step. If they spent mana on
  their turn, play another round before expecting instant-speed activations on the opponent's turn.
- zsh: `"$r[ .]"` is an array subscript. Write `"${r}[ .]"` in `grep` loops over rule numbers.

- Python `str.replace` edits silently no-op after rustfmt reflows code. Use `assert old in s`,
  or Edit with exact text.
- New legal options (e.g. `Cancel`) change random-agent games, so stats and golden hashes move
  without any rules change. Prove it by temporarily disabling the option (see `engine-testing`).
- A scanner/reader that doesn't consume input on an unexpected char loops forever. The fuzz test
  found exactly this.
