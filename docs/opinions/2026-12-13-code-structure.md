# Code structure: a principled pass (draft, 2026-12-13; revised the same day with step 1's listing)

A draft for the owner. The owner's decisions so far are at the end; the rest waits for approval. It replaces the size-driven split proposed earlier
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

## Step 1: the listing (done, 2026-12-13, at `8f6ba3f7`)

Measured with scratch scripts over the sources (`fns.py`: each function's length to the next `fn`; `arms.py`: the
arms of one `match` and their lengths) and with `scripts/lang-ref.py`'s `FAMILIES` table, which says which compiler
function each family's forms are matched in.

**Where each family compiles.** The two cells left open below are settled: **rules** compile in `abilities.rs::rule`
(544 lines), **costs** in `programs.rs::cost` (297). The forms per family, from `docs/language-reference.md`:

| Family | Forms | Compiler function (lines) | Kernel (lines) |
|---|---|---|---|
| card fields | 26 | `mod.rs::compile_card_inner` (312) | `db.rs` |
| abilities | 6 | `abilities.rs::ability_body` (470) | `chars.rs`, `triggers.rs` |
| rules | 12 | `abilities.rs::rule` (544) | `chars.rs`, `replace.rs` |
| statements | 26 | `programs.rs::stmt` (932) | `interp/exec.rs::exec` (408) |
| verbs | 66 | `verbs.rs::verb` | `interp/verbs.rs::verb` (1,440) |
| costs | 20 | `programs.rs::cost` (297) | `cast/pay.rs` |
| expressions | 98 | `exprs.rs::expr` (810) | `interp/eval.rs::eval_in` (890) |
| predicates | 75 | `exprs.rs::pred` (386) | `interp/eval.rs::matches_in` (358) |
| modifications | 89 | `mods.rs::modification` (957) | `chars.rs::apply_layer` (359) |
| patterns | 40 | `patterns.rs::pattern` | `triggers.rs::event_matches` (496), `replace.rs::pattern_env_in` (185) |

**The verbs' subfamilies (P3)**, from the 68 arms of the kernel's `verb` (1,498 lines in arms; two of them,
`AddMana` 253 and `Move` 167, are a quarter):

| Subfamily | Verbs | Lines |
|---|---|---|
| zones | `Move`, `Destroy`, `Sacrifice`, `Discard`, `Draw`, `ExileLinked`, `ExileUntil`, `Shuffle`, `Reveal`, `LookAt`, `CraftReturn`, `Foretell`, `Plot`, `Warp`, `EnterTapped`, `EnterWithCounters` | ≈370 |
| mana | `AddMana` | 253 |
| faces and status | `Transform`, `TurnFace`, `PutFaceDown`, `PhaseOut`, `Tap`, `Untap`, `Prepare`, `Unprepare`, `UnlockDoor`, `Encode` | ≈200 |
| counters | `PutCounters`, `RemoveCounters`, `MoveCounters`, `DoubleCounters`, `PutCountersOf`, `AddCounterOfEachKind` | ≈140 |
| the stack | `Counter`, `Retarget`, `CastPaying`, `PlayFree` | ≈135 |
| tokens and copies | `CreateTokens`, `CreateTokensWithCounters`, `CreateTokenCopy`, `CreateEmblem`, `CopyCard`, `CopySpell` | ≈130 |
| damage and life | `Damage`, `GainLife`, `LoseLife`, `RemoveDamage`, `LoseGame`, `WinGame` | ≈85 |
| control and attachment | `Attach`, `Unattach`, `Pair`, `ControlNextTurn` | ≈80 |
| designations and chance | `Designate`, `BecomeMonarch`, `GetCityBlessing`, `BecomeDayNight`, `KeywordAction`, `FlipCoin`, `RollDie` | ≈70 |
| turn and combat | `ExtraTurn`, `EndTurn`, `AddPhases`, `SkipNextCombat`, `RemoveFromCombat`, `BecomeSaddled` | ≈60 |

The expressions' 104 arms of `eval_in` are short (only 3 over 30 lines): their subfamilies are grouping, not size,
and are listed when step 6 reaches them.

**Grown since the first draft, or missed by it** (functions of 900 lines or more, each one `match`):

- the compiler's own dispatchers: `stmt` 932, `modification` 957, `expr` 810. P3 applies to them as to the kernel's.
- `cast/casting.rs::step_cast` 988: one function for every step of casting a spell (601.2a–i).
- `state/apply.rs::State::apply` 1,282: the only writer of the state (one arm per `Event`); it stays the only writer,
  but its arms can be dispatched by the same subfamilies as the verbs that cause them.

## What the refactor gains besides clarity

Moving code between files and modules of one crate doesn't change what the compiler emits: steps 2–4 are expected to
leave the bench where it is, and the dispatchers of step 6 may cost or gain a little from inlining (measured). The
gain is what the new layout makes visible and possible. The profile after `8f6ba3f7` (samply, the bench's 80 games,
16,813 samples, 10,972 decisions/s under the profiler):

| Where | Inclusive | What the refactor does to it |
|---|---|---|
| `apply_events_after` → `with_projection` → `project_now` | **47.9%** | After each batch of events the cache is stale (it is keyed by the log's length), so the whole projection is recomputed: every effect instantiated again, every object's characteristics rebuilt. `chars/project.rs` isolates this so that a dependency-tracked projection (recompute only what an event can change) becomes a contained change. That is a design of its own, proposed after this pass. |
| `instantiate` | 31.0% | Inside the above. `unhidden` alone is 2.6% here: each ability's definition is unwrapped again for every recompute. |
| event-pattern matching, twice | (small) | Step 5's shared matcher removes the risk of the two disagreeing; speed is a side effect. |
| string formatting in `ident` | 0.6% | The granted path of the rule identity still formats; with `chars/abilities.rs` it can hash bytes as the printed path does (changes granted rules' keys, so the gate's golden check must agree). |
| `with_keywords`, `color_identity`, compiling the pool | ≈2% | Loading the card database, once per run: not per decision. |

So the clearest structural gain is the projection. Recomputing it after every batch is about half of all time, and
step 4's `chars/` split is what makes replacing it tractable. That replacement is not part of this pass (P6: behaviour
and performance work stay out of pure moves), but it is the reason to do step 4 early.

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
| rules | `rules.rs` | `rules.rs` (out of `abilities.rs::rule`) | `chars/rules.rs` (rule objects), `events/` (applying them) |
| statements | `statements.rs` | `statements.rs` (from `programs.rs`) | `interp/statements.rs` (from `exec.rs`) |
| verbs | `verbs.rs` | `verbs.rs` | `interp/verbs/` by subfamily (P3) |
| costs | `costs.rs` | `costs.rs` (out of `programs.rs::cost`) | `cast/pay.rs` (as now) |
| expressions | `expressions.rs` | `expressions.rs` (from `exprs.rs`) | `interp/expressions/` by subfamily (P3) |
| predicates | `predicates.rs` | `predicates.rs` (out of `exprs.rs`) | `interp/predicates.rs` (`matches_in`, `turn_matches`) |
| modifications | `modifications.rs` | `modifications.rs` (from `mods.rs`) | `chars/layers.rs` (`apply_layer`) |
| patterns | `patterns.rs` | `patterns.rs` | `patterns.rs`: one matcher (P2) |

(The two compiler cells for rules and costs were open in the first draft; step 1 settled them.)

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
  - `step_cast` (988) and `handle_pay` (440): one procedure each, but `step_cast` is long enough that its steps
    (601.2a–i) are the obvious first proposal after this pass.

  Breaking any of them up is a change of code, one function at a time, after this pass, and each is its own proposal.
- **The harness:** `tcg-harness/src/xmage.rs` (2,589 lines) and the test files. A later pass, on the same principles.

## Order of work

Each step is one commit, and the gate runs after each:

1. **Listing:** done (above).
2. **IR:** `prog.rs` becomes `prog/` by family. A pure move: every crate imports through the same paths.
3. **Compiler:** files renamed and split to the family names. The language reference and the generated
   `signatures.rs` and `forms.rs` must come out unchanged apart from paths.
4. **Kernel, pure moves:** `chars/`, `events/`, `triggers/`, the files in `cast/`, `interp/predicates.rs`. The CR
   annotations' code paths are updated with `scripts/repoint-cr-notes.py`, then `cargo cr check` and the code map.
5. **The shared pattern matcher (P2):** the two matchers become one. The 168 + 142 round-11 scenarios and the XMage
   ratchet guard it.
   *Done 2026-12-13:* `tcg-kernel/src/patterns.rs::pattern_matches` with `View::Proposed(hyp)` / `View::Applied(seen)`.
   The two did differ in more than how they read objects (premise 2 above): causes (`Regenerable`, `DestroyByEffect`,
   `UntapStep` only on the replacement side, `Sacrifice` only on the trigger side), the drawn card, the `:token` form.
   Each difference is gated by the compiler (`:regeneration` and `:untap-step` refused outside `replace`/`forbid`,
   `sacrificed` and `:under` refused in them, the forms marked "Triggers only") or by the kernel (`DestroyByEffect` is
   only its shield-counter replacement), so the merged matcher checks the union of causes and no pattern that can
   exist changes meaning. Lifting a refusal (`sacrificed` in a replacement) is now a compiler change only.
6. **The dispatchers (P3):** the kernel's `verbs` (by the subfamilies above) and then `expressions`, with the bench
   measured on a quiet machine before and after each. Then, if the owner agrees, the compiler's `stmt`,
   `modification` and `expr`, and `State::apply` by the verbs' subfamilies.
   *Kernel verbs done 2026-12-13:* `interp/verbs/` (`mod.rs` the dispatcher and the shared tail `verb_events`, one
   file per subfamily of the table above). Each subfamily function opens with the same helpers (the `verb_kit!`
   macro) and ends in `verb_events`, so the arms moved byte for byte, `return` and `?` included. The bench, A/B of
   non-incremental builds (the bench's own build since `09787f4d`): 11,220–11,383 before, 11,295–11,388 after.
   *Compiler verbs done 2026-12-13:* `compile/verbs/` with the same ten files; each `verb_SUBFAMILY` returns
   `Result<Option<Verb>, Error>` and `verb` tries them in turn, so a form's name is written once (its arm). The
   language reference groups the verbs under the subfamilies' titles (decision 5); `lang-ref.py` reads a family
   given as a directory, `signatures.rs` is unchanged and the construct inventory identical.
   *Kernel expressions done 2026-12-13:* `interp/eval.rs` becomes `interp/expressions/` with seven subfamilies (owner's
   choice): values, players, objects, characteristics, history, casting, votes. The bench, A/B: 11,537–11,578 before,
   11,503–11,607 after. Found on the way: `scripts/repoint-cr-notes.py` dropped the split file itself from a note
   when that file stayed (steps 4d and 4e lost 47 links to `cast/check.rs` and `interp/eval.rs`; `cargo cr check`
   doesn't read code paths). Fixed, and the links restored from the notes as they were before step 4d.
   *Compiler expressions done 2026-12-13:* `compile/expressions/` with the same seven files; `mod.rs` keeps the atoms
   (`this`, `x`, `you`…, "Atoms" in the reference), bindings, selectors and the dispatcher. One arm names three forms
   (`some-player`, `max-over`, `sum-over`), so `some-player` is under values here and `SomePlayer` under players in the
   kernel. 670 forms, `signatures.rs` unchanged, the construct inventory identical.
   *Compiler modifications done 2026-12-13:* `compile/modifications/`, the layered forms by their layer (613.1, as
   `Mod::layer` says): copy and control, types and colors, abilities, power and toughness; then the rules that
   aren't layered: combat, rules on objects (`permissions.rs`), rules on players (the `PLAYERS_ONLY` list and the
   doc lines that begin "Players:"). The kernel's `apply_layer` has no subfamilies yet; this grouping is the one it
   would take. 670 forms, the construct inventory identical.
   *Compiler statements done 2026-12-13:* `compile/statements/`: bindings (`as`, `let`, `yield`, `remember`,
   `each-may`), choices, control flow (`may`, `if`, `for-each`, `together`, `pay`, `cascade-actions`), effects and
   later abilities (`effect`, `delayed`, `reflexive`); anything else is a verb. `(as NAME (vote …))` writes several
   statements, so it is an `if` before the dispatch, as `move-counters` already was. 670 forms, inventory identical.
   *`State::apply` and `some-player` done 2026-12-13 (decisions 8 and 10):* `state/apply/` with thirteen
   subfamilies, the verbs' ten (zones, mana, faces with tapped/untapped, counters, stack, tokens, damage, control,
   designations, turn) and combat, effects and triggers, the game. Each `apply_SUB` keeps its own `visibility` and
   `hidden_move` (the arms that set them are unchanged) and returns them, or `None` where an arm left no log entry
   (`return Ok(())` became `return Ok(None)`); `apply` dispatches and keeps the log tail. The bench, A/B of six pairs
   on non-incremental builds: before 11,347–11,464, after 11,300–11,422 and one outlier at 10,412 (medians 11,372
   and 11,362: noise). `some-player` has its own arm under players in the compiler.
7. **The size warning in the gate (P5)**, with its list of exceptions.
   *Done 2026-12-13:* `scripts/file-sizes.py`, a step of `check.sh commit` that never fails; the exceptions in
   `scripts/file-sizes-exceptions.tsv` (path, tab, reason), empty for now: the owner gives the reasons. It warns
   about 8 files (`xmage.rs` 2,589, `state/apply.rs` 1,518, `cast/casting.rs` 1,376, `normal.rs` 1,334,
   `interp/exec.rs` 1,292, `db.rs` 1,269, `cast/pay.rs` 1,222, `compile/mod.rs` 1,219).

When: on master, with no builders or batches in flight (every move conflicts with work on other branches). The bench
has a clean baseline (11,000, raised on 2026-12-13 after `8f6ba3f7`), so step 6's cost can be seen.

After the pass, proposals of their own, in this order: a dependency-tracked projection (≈48% of the bench's time is
the full recompute), then `step_cast` by step.

The order the owner chose (decision 7 below), each step one commit with the gate after it: **1** (done), **4**
(kernel moves), **2** (IR), **3** (compiler), **5** (shared matcher), **6** (dispatchers), **7** (size warning).

## The owner's decisions (2026-12-13)

1. **Names:** the ten family names of the language reference become the file names in all three crates, renames
   included (`programs.rs` → `statements.rs`, `mods.rs` → `modifications.rs`, `exprs.rs` split into `expressions.rs`
   and `predicates.rs`).
2. **Pattern matchers:** merged into one matcher with a view parameter (step 5).
3. **Dispatchers:** yes, after the bench has a clean baseline on a quiet machine, measured before and after each
   (step 6).
4. **Size check:** the gate warns at 1,200 lines for non-test source files, with an exceptions list carrying
   reasons. It doesn't fail (step 7).

From the second questionnaire (2026-12-13, on the listing):

5. **Verb files:** the ten subfamilies become `interp/verbs/` files: `zones.rs`, `mana.rs`, `faces.rs`,
   `counters.rs`, `stack.rs`, `tokens.rs`, `damage.rs`, `control.rs`, `designations.rs`, `turn.rs`; `verb()` becomes
   a short dispatcher. The language reference groups the verbs under the same ten headings.
6. **More dispatchers in step 6:** the compiler's `stmt`, `modification` and `expr`, and `State::apply` (still the
   only writer), by the same subfamilies.
7. **Kernel first:** step 4 comes right after the listing, so the projection work can start sooner; the IR and
   compiler moves follow.

From the third questionnaire (2026-12-13, after step 7):

8. **`State::apply`:** split like the verbs (plus combat, effects and triggers, the game's start and end), the
   shared locals in one small struct; committed only if an A/B bench shows no loss.
9. **The files the size warning lists:** split candidates, each split when next touched, by the same principle; no
   exceptions for now.
10. **`some-player`:** its own arm under players in the compiler, as in the kernel.
11. **After the refactor:** the dependency-tracked projection, with a design drafted for the owner first.
