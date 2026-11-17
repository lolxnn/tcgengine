# Architecture review after wave 3a (M12, 82/234 cards)

> **Superseded by `docs/architectures/v0.5.md`** (2026-11-17). Kept as history.

Status: discussion draft. The working tree has an unfinished wave 3b that doesn't build; the last
good commit is `dd3cddc` (wave 3a).

The question: which choices made so far won't survive tens of thousands of cards? M12 is a
simple core set, and it is already exposing them. Findings are ordered by how expensive they
get the longer we wait.

---

## 1. Mutations can't suspend: `apply()` is synchronous (critical)

**Now.** Every `ev_*` method mutates immediately. Replacement effects are a hard-coded
prevention loop inside `ev_damage`. Nothing between "an event is proposed" and "it happens" can
ask a player anything.

**Why it breaks.** 616.1: when two or more replacement or prevention effects apply, the affected
player chooses the order, in the middle of an event. Many replacements also need choices of their
own ("you may …", "instead …"). Over the full card pool, replacements are everywhere: enters
tapped / with counters / as a copy, "if it would die, exile it instead", damage redirection,
draw replacement, skip, etc. The spec's P6 pipeline (proposed event → replacement pipeline →
apply → log → triggers) only works if the kernel can stop between "proposed" and "applied".

**Proposal.** Effects, turn-based actions, SBAs and costs *propose* events into a queue, and a
kernel frame (`ApplyEvents`) drains it: replacement lookup by event kind → (decision if more
than one applies, 616.1) → apply → log → invalidate → SBA marks → trigger dispatch. The current
`ev_*` primitives become the "apply" stage and stay the only writers. Simultaneous events
(combat damage, "destroy all") are proposed as one batch.

## 2. Effect execution is not a general, resumable program (critical, the cause of the stop)

**Now.** `run_ops` executes a recursive op tree in one go. Wave 3b was about to add special
cases: choices allowed only at top level or in `may`, not in `for-each`; `Who::Each` and a "you
choose" flag on discard; "dealt damage this way" as an ad-hoc list.

**Why it breaks.** Card text routinely chains choices, loops and back-references ("each player
sacrifices a creature, then …", "for each creature, its controller may …", "return the exiled
card", "deals damage equal to the sacrificed creature's power", "if you do, …").

**Proposal (SPEC §4.2/§5.8).**
- IR effects are compiled at load into **flat bytecode**, run by a **resumable VM** whose state
  (pc, typed registers, loop stack, pending choice) lives in the `Resolve` frame as plain data.
- **Any instruction may suspend** for a decision. There are a few general primitives: `Collect`
  (fixed set, 611.2c), `Choose` (one generic atomic choice), loops, conditional jumps, and
  effect instructions that write their results to registers.
- Discard, sacrifice, search, "each player …" and "you may" become compositions, not engine
  features. APNAP-then-simultaneous (101.4) comes from how the compiler orders the code.
- **The IR needs bindings**: named results that later statements can refer to ("that card",
  "the sacrificed creature", "this way"). Without them, the IR grows one ad-hoc flag per card
  pattern (as `CantBeRegenerated { if_damaged }` already did).

## 3. Costs are fixed fields (high)

**Now.** `CostProg { mana, tap, sacrifice_self }`.

**Why it breaks.** Real costs: sacrifice a creature / Goblin, discard, exile cards from your
graveyard, remove counters, pay life, X, {Q}, additional costs on spells (Fling), alternative
costs, cost increases and reductions (601.2f).

**Proposal.** Costs are a list of cost components, paid through the **same VM** (choices,
registers so "the sacrificed creature" can be read by the effect), inside the existing
journal so an illegal or cancelled payment rolls back exactly (734).

## 4. Characteristics are incomplete, which violates P5 (high)

**Now.** `Chars` holds types, colors, P/T, keyword bits, protection and landwalk. **Controller,
subtypes, name and mana value are read from the object or the printed definition.** Wave 3a
already added a selector that reads printed subtypes.

**Why it breaks.** Layer 2 changes control (Mind Control, Act of Treason are in M12). Layer 4
changes types and subtypes (Turn to Frog, Adaptive Automaton, lords keyed on creature type).
Layer 1 copies everything (Phantasmal Image). Anything that reads printed values gives wrong
answers once these exist, and fixing each read site later is exactly what ADR-003 warns about.

**Proposal.** `Chars` becomes the only source of truth for every characteristic: controller,
name, mana cost/value, supertypes, types, subtypes (interned set), colors, P/T, abilities. It is
computed by the layer system, including dependencies (613.8) and dynamic affected sets for
static abilities (lords, anthems) maintained through the indices (§5.3, §5.7). No rules code
reads the definition directly.

## 5. Object definition identity is encoded ad hoc (medium)

**Now.** `Object.def: CardId` plus `ability: u16`, where a flag bit means "activated". Tokens are
synthetic `CardId`s appended to the card DB.

**Proposal.** `DefRef` as in the spec (Card+face | Token | Ability{source, index, kind} | Copy).
Copiable values (layer 1) come from the `DefRef`. Synthetic token entries may remain as storage,
but behind `DefRef::Token`.

## 6. Triggers are hand-matched (medium)

**Now.** Only "this enters" and "this dies", matched in `dispatch` by hand, plus a special
look-back list.

**Why it breaks.** M12 alone has triggers on: attacks, blocks, casting a spell (by color or
type), upkeep, end step, becomes target, becomes tapped, damage dealt, other creatures entering
or dying, draw, and leaves the battlefield. Delayed triggers and intervening-if (603.4) are also
needed.

**Proposal.** A trigger is data: event kind + a pattern over the event payload (selectors on the
objects/players involved, evaluated with look-back when 603.10 says so) + an optional
intervening-if condition. Dispatch stays O(listeners for that kind). Delayed triggers are
registered listeners with a lifetime.

## 7. Protocol details that won't scale (medium)

- `ActivateMana { source, mana }` picks "the first mana ability that can make this type". It
  must name the ability (sources with several mana abilities, or mana abilities with costs).
- Mana abilities with costs, and mana payment inside resolution ("unless its controller pays
  {3}", Mana Leak), need the payment loop to be reusable outside casting. It should be a VM
  primitive like other choices.
- The response vocabulary should stay small and generic (choose object/player/number/yes-no/
  mode, pay, done, cancel). Every new card mechanic should reuse it.

## 8. Combat declarations (medium, can wait for wave 5)

Menace is handled with a "restart" option. Attack and block **requirements** (Lure, Alluring
Siren, Gideon) need the declaration to be validated as a whole against restrictions and
maximized requirements (508.1c-d, 509.1c-d). The atomic-pairs protocol is fine, but validation
must move to a proper checker with the requirement solver from the spec.

## 9. Acceptable for now (noted, no action)

- Counters are a linear side table; selector evaluation scans instead of using indices; listener
  maintenance is O(listeners) per zone change. These are performance items with oracles, fixable
  locally later.
- The S-expression DSL, Oracle-ID identity, the capability gate, the oracles, the random-play
  coverage gate and the golden hashes all hold up. Keep them.

---

## Proposed order

Before converting more cards: **1 (event pipeline) → 2 (VM + IR bindings) → 3 (costs on the VM)
→ 4 (complete characteristics)**. Then 5–6 while doing triggers (old wave 4), and 8 with
requirements (old wave 5). Each step is judged by the existing gates. The 82 converted cards and
every existing test should keep passing unchanged, which shows the refactor didn't change
behavior.

## Questions to decide

1. Event pipeline (1): adopt the proposal/queue design now, before more mechanics?
2. VM + IR bindings (2): agreed as the effect model? Should costs (3) share it?
3. Characteristics (4): do the full `Chars` + layers 1–7 (with dependencies) as one step, or
   first the data model (all characteristics derived), and dynamic statics/dependencies when
   the first lords are converted?
4. The unfinished 3b work in the tree: discard it (reset to `dd3cddc`) and re-do it on the new
   foundations, or keep the IR additions (counters, search, discard, bindings-free) as a
   starting point?
