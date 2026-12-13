# Code structure: a principled pass (draft, 2026-12-13)

A draft for the owner. Nothing is decided until the owner approves it. It replaces the size-driven split proposed earlier
in the session: the earlier split (2026-11-19, commits `2925202f`, `4707b512`, `7fc5af19`) cut files by size, and the
pieces grew back about threefold in a month (`interp/eval.rs` 513 → 1,596, `interp/verbs.rs` 584 → 1,567). Splitting
by size doesn't stop growth. Splitting by concept does: a file then grows only when its concept grows.

It doesn't rely on `docs/architectures/v0.5.md`, which may be stale. Its principles come from the code as it is:
the families of the card language (generated from the compiler by `scripts/lang-ref.py`, so they can't go out of date)
and what the kernel actually does.

## What is wrong today (measured: `wc -l`, and an item listing of each file)

1. **Families cut across files, under different names in each crate.** The language has ten families (card
   fields, abilities, rules, statements, verbs, costs, expressions, predicates, modifications, patterns).
   - **The IR** puts all of them in one file, `tcg-ir/src/prog.rs` (2,314 lines).
   - **The compiler** has one file per family, but under other names: `programs.rs` holds the statements, and
     `exprs.rs` holds both the expressions and the predicates.
   - **The kernel** has a third layout:
     - expressions and predicates are both in `interp/eval.rs`;
     - modifications are in `chars.rs` (`apply_layer`);
     - patterns are in two places (point 2);
     - costs are in `cast/pay.rs`.

   The question "how does form X work, end to end?" has no single answer.
2. **Event patterns are matched twice.** `triggers.rs::event_matches` (496 lines) matches an `EventPattern` against
   an event that happened. `replace.rs::pattern_env_in` (185 lines) matches one against a proposed event. They differ
   in what they read objects through (look-back and history, or a hypothetical projection), not in what a pattern
   means. Two implementations can disagree: a pattern option added to one and not the other is a latent bug.
3. **Giant dispatch functions.**
   - `interp/verbs.rs` is one function: `verb`, a single 1,437-line `match`.
   - `interp/eval.rs::eval_in` is 884 lines.
   - Each new form adds an arm to these. No file split can contain that growth, because the function itself is the
     growth.
4. **Mixed files.** `chars.rs` (2,348) holds the printed characteristics, the projection driver, the layers, copy
   values and ability costs. `cast/check.rs` (2,092) holds castability, permissions, the cost of each way to cast
   and activation.

## Principles

- **P1. One family, one name, in every crate.** The ten family names of the language reference are the file (or
  directory) names in `tcg-ir`, `tcg-lang/src/compile` and the kernel's interpreter. Finding a form means the same
  path three times: its IR variant, its compile arm, its kernel arm.
- **P2. One concept, one implementation.** A concept implemented twice is merged behind one function. Event-pattern
  matching is the case found; the pass looks for others as it moves code (`ast-grep` for twin shapes).
- **P3. Dispatch by subfamily.** A family's big `match` becomes a short dispatcher over subfamilies. Each subfamily
  is its own file with its own `match`, grouped the way the rules group them (zones, counters, damage and life,
  tokens and copies, players' cards, the stack, control and attachment, combat, designations). The language
  reference can show the same subfamilies.
- **P4. Procedures stay where the game's procedures are.** `frames/` (turn, priority, combat, state-based actions)
  and `cast/` (casting and activating) already follow the game's procedures. Within `cast/`, a file is one step of
  the procedure: legality, permissions, the cost of each way, payment, resolution.
- **P5. Size is a symptom, watched by the gate.** The gate warns about a non-test source file over a limit and lists
  it, with explicit exceptions that each carry a reason. The limit is the owner's choice; 1,200 lines is suggested.
  It is a smell detector, not a rule to split by.
- **P6. Behaviour never changes in this pass.** Every step is either a pure move or a mechanical change: a dispatcher,
  a shared matcher. The gate runs after each step, and the bench is measured on a quiet machine before and after the
  dispatcher steps.

## Target layout (names are proposals)

### The ten families across the three crates

| Family | `tcg-ir/src/prog/` | `tcg-lang/src/compile/` | Kernel |
|---|---|---|---|
| card fields | `card.rs` | `mod.rs` (as now) | `db.rs` (as now) |
| abilities | `abilities.rs` | `abilities.rs` | `chars/abilities.rs` |
| rules | `rules.rs` | *(to locate; see below)* | `chars/rules.rs` (rule objects), `events/` (applying them) |
| statements | `statements.rs` | `statements.rs` (from `programs.rs`) | `interp/statements.rs` (from `exec.rs`) |
| verbs | `verbs.rs` | `verbs.rs` | `interp/verbs/` by subfamily (P3) |
| costs | `costs.rs` | *(to locate)* | `cast/pay.rs` (as now) |
| expressions | `expressions.rs` | `expressions.rs` (from `exprs.rs`) | `interp/expressions/` by subfamily (P3) |
| predicates | `predicates.rs` | `predicates.rs` (out of `exprs.rs`) | `interp/predicates.rs` (`matches_in`, `turn_matches`) |
| modifications | `modifications.rs` | `modifications.rs` (from `mods.rs`) | `chars/layers.rs` (`apply_layer`) |
| patterns | `patterns.rs` | `patterns.rs` | `patterns.rs`: one matcher (P2) |

The two cells marked *to locate* are what the first step settles: a pure listing, no decision.

### The kernel around the families

- **`chars/`** (from `chars.rs`): the projection.
  - `mod.rs`: types and `chars()`.
  - `base.rs`: the printed characteristics.
  - `project.rs`: `project_now`, `instantiate`, `recorded`, `depends`.
  - `layers.rs`: the modifications.
  - `rules.rs`: rule objects and the counter rules.
  - `copy.rs`: copiable values and exceptions.
  - `abilities.rs`: ability instances, identity and ability costs.
- **`events/`** (from `replace.rs` and `event.rs`): the event pipeline.
  - `mod.rs`: the event types.
  - `propose.rs`: the frame, `step_propose`, `handle_propose`.
  - `replace.rs`: finding the replacements and choosing among them.
  - `modify.rs`: `replace_first`, shields, joins and companion events.
  - `damage.rs`: damage results.
- **`patterns.rs`**: one `matches(pattern, event, view)`. The view says how objects are read: live, looked back on,
  from the history, or through a hypothetical projection. Triggers and replacements both call it.
- **`triggers/`**: `listen.rs` (the listeners), `collect.rs` (`match_triggers`), `history.rs`, `delayed.rs`, `tests.rs`.
- **`cast/`**:
  - `check.rs`: legality only.
  - `permissions.rs`: where a card can be cast or played from.
  - `ways.rs`: `cast_modes` and the cost of each way to cast.
  - `activate.rs`.
  - `mana/`: `sources.rs` (what can be made) and `afford.rs` (finding a payment).
  - The other files as now.
- **Unchanged:** `state/` (as now; `apply` stays the only writer), `frames/`, `interp/mod.rs`.

### Not in this pass

- **Single functions that are long but hold one procedure each:**
  - `step_propose` (419 lines)
  - `match_triggers` (443)
  - `afford_env` (545)
  - `apply_layer` (355)
  - `cast_modes` (379)

  Breaking any of them up is a change of code, one function at a time, after this pass, and each is its own proposal.
- **The harness:** `tcg-harness/src/xmage.rs` (2,589 lines) and the test files. A later pass, on the same principles.

## Order of work

Each step is one commit, and the gate runs after each:

1. **Listing:** where `rules` and `costs` compile, and how each family's arms fall into subfamilies. No code changes.
2. **IR:** `prog.rs` becomes `prog/` by family. A pure move: every crate imports through the same paths.
3. **Compiler:** files renamed and split to the family names. The language reference and the generated
   `signatures.rs` and `forms.rs` must come out unchanged apart from paths.
4. **Kernel, pure moves:** `chars/`, `events/`, `triggers/`, the files in `cast/`, `interp/predicates.rs`. The CR
   annotations' code paths are updated with `scripts/repoint-cr-notes.py`, then `cargo cr check` and the code map.
5. **The shared pattern matcher (P2):** the two matchers become one. The 168 + 142 round-11 scenarios and the XMage
   ratchet guard it.
6. **The dispatchers (P3):** `verbs` and then `expressions`, with the bench measured on a quiet machine before and
   after each.
7. **The size warning in the gate (P5)**, with its list of exceptions.

When: on master, with no builders or batches in flight (every move conflicts with work on other branches), and after
the bench has been measured on a quiet machine, so that step 6's cost can be seen.

## The owner's decisions (2026-12-13)

1. **Names:** the ten family names of the language reference become the file names in all three crates, renames
   included (`programs.rs` → `statements.rs`, `mods.rs` → `modifications.rs`, `exprs.rs` split into `expressions.rs`
   and `predicates.rs`).
2. **Pattern matchers:** merged into one matcher with a view parameter (step 5).
3. **Dispatchers:** yes, after the bench has a clean baseline on a quiet machine, measured before and after each
   (step 6).
4. **Size check:** the gate warns at 1,200 lines for non-test source files, with an exceptions list carrying
   reasons. It doesn't fail (step 7).
