# Representation and execution model: convergence proposal

> **Superseded by `docs/architectures/v0.5.md`** (2026-11-17). Kept as history.

Status: proposal for discussion. It precedes code. Inputs: `architecture-review-wave3.md`,
`prior-art.md` and the additional research below. Once agreed, it becomes SPEC v0.4 §4 and §10.

---

## 1. What the research converges on

Independent projects reached the same few conclusions:

| Finding | Evidence |
|---|---|
| **Card text is a precise, constrained language.** It can be compiled with reference resolution ("it", "that creature") and a semantic stage; this isn't free English. | Arena: grammar-based syntax trees plus first-order-logic semantics, deterministic, regenerated every release, 75–80% of cards automatic. Ironsmith: lexer → grammar → AST → **resolve** → semantic → lowering. |
| **The engine knows only the base rules. Cards are data composed of small reusable atoms, not per-card types.** | Arena GRE ("knows only the basic rules"). Argentum: "compose complex effects from small reusable atoms rather than a one-off type per card". Forge and XMage are the counter-examples (separate subsystems grown per release; 31k Java classes). |
| **Events, not mutations.** Proposed actions are visible and editable before they happen. | Arena's whiteboard (indestructible erases Destroy, Unearth replaces it, Meddling Mage removes actions). Argentum: "events-not-mutations". Ironsmith: one typed event envelope feeding replacement, prevention and trigger matching. |
| **Derived state is a projection.** | Argentum: "projected state". Rummage/Argentum/Ironsmith all implement 613 layers with timestamps and dependencies as a projection over base state. |
| **Resolution pauses on pending decisions.** | Argentum: the engine "pauses on PendingDecisions (scry, targets, search, distribute…)". Simple decisions fit a numeric action space, complex ones get a structured channel. |
| **Round-trip verification of compiled cards.** | Ironsmith renders compiled cards back to English and scores them against the Oracle text. |
| **Magic is Turing-complete.** No algorithm checks move legality in general, but the next-state function is computable. | Churchill, Biderman, Herrick (FUN 2021). The engine must handle unbounded loops by rule (104.4b draws for mandatory loops, 732 shortcuts) rather than assume termination. |

None of this contradicts SPEC v0.3's principles (P1–P12). It tells us how to meet them.

---

## 2. Representation: three levels

```
Oracle text ──(LLM, checked)──▶ IR (typed, declarative, with bindings)
            ──(compiler)──────▶ Program (bytecode + rule objects, in CardDb)
            ◀──(renderer)────── IR → Oracle-style text, verified against the real text
```

### 2.1 IR: what a card *says*

A card is faces; a face has characteristics and **abilities**, using exactly CR 113's kinds:

| Ability kind | IR | Meaning at runtime |
|---|---|---|
| Spell ability | `Effect` | A program run when the spell resolves |
| Activated | `Cost` + `Effect` + timing | A program pair (cost program, effect program) |
| Triggered | `Trigger` (event pattern + optional intervening-if) + `Effect` | Listener plus program |
| Static | `Rule` (see §3.2) | A modifier on one projection |
| Keyword | Expands to the kinds above (macros in the prelude), except a few intrinsic rule keywords | Keeps keywords as abilities (ADR-004) |

`Effect` is a small **effect language**:

- **Statements**: actions (verbs from CR 701 plus damage/life/draw/move…), `for-each`, `if`,
  `may`, choose-mode, choose-objects, repeat.
- **Bindings (new)**: every statement can bind its result to a name, which later statements
  reference: "the sacrificed creature", "the exiled card", "damage dealt this way", "that
  player". This is where the compiler pipelines put reference resolution. Bindings say whether
  they hold an **object reference** (subject to 400.7) or a **captured value** (power, mana
  value, count). This is the distinction Arena's Living Breakthrough bug was about.
- **Expressions**: quantities (constants, counts, characteristics of bound objects, X), and
  selectors (predicates over objects and players, evaluated against projected characteristics
  only, never printed data).

The IR stays declarative and close to card meaning. It doesn't encode control flow
mechanisms.

### 2.2 Program: how the engine runs it

The compiler lowers each `Effect` and `Cost` to **flat bytecode** for one resumable VM (SPEC
§4.2/§5.8):

- **State** (in the frame, plain data, snapshot-safe): pc, typed registers (object, player,
  number, object set, player set, captured value), loop stack, pending decision.
- **Instructions**: a handful of control ops (jump, branch, loop) and data ops (`Collect` a fixed
  set per 611.2c, evaluate quantity, bind). **Every action is a `Propose` of events** into the
  event pipeline (§3.1), never a direct mutation. There is one generic `Decide` op (choose
  objects/players/number/mode/yes-no/order/pay) that suspends the VM.
- Discard, sacrifice, search, distribute, "each player…" and "you may…" are **compositions**,
  with 101.4 APNAP-then-simultaneous emerging from compilation order.
- **Costs** use the same VM inside the casting journal, so a failed or cancelled payment rolls
  back exactly (734), and cost results (sacrificed creature, X) are bindings the effect can read.

Statics compile to **rule objects** (§3.2), not bytecode.

### 2.3 Identity

- `DefRef`: Card+face | Token(def) | Ability{source def, index, kind} | Copy(of values). This
  replaces today's ad-hoc `ability` flag bits.
- Objects follow 400.7 (a new object on a zone change). LKI is kept on demand by reference count
  (already built). Bindings make value capture explicit.

---

## 3. Execution: the kernel

The kernel knows the base rules (turn structure, priority, casting/activation procedure, combat
procedure, SBAs, the layer algorithm, the replacement algorithm) and nothing about specific
cards. It runs **procedures** (the existing frame interpreter) and maintains **projections**.

### 3.1 The event pipeline: events, not mutations

```
VM / turn-based action / SBA / cost  ──Propose(batch of events)──▶
   replacement & prevention step (614–616; the affected player chooses the order: a Decide)
   ──▶ apply (the only writer; journaled) ──▶ log ──▶ invalidate projections
   ──▶ SBA candidate marking ──▶ trigger matching (listener index by event kind)
```

- A **batch** is one simultaneous event set (all combat damage, "destroy all creatures").
  Replacements apply per event in the batch, each at most once (614.5), and self-replacements
  first (614.15).
- The step is a **kernel frame**, so a replacement choice suspends the game like any decision.
- The typed **event envelope** is shared by replacement matching, trigger matching, the log and
  the per-audience views (one representation, as in Ironsmith).

### 3.2 Projections: the "whiteboards"

Each projection is a pure function of base state plus **active rule objects**, cached and
invalidated by field read/write sets (P10), each with a from-scratch oracle (P11):

| Projection | Rules that modify it | CR |
|---|---|---|
| **Characteristics** of every object (including controller, name, mana value, types, subtypes, colors, abilities, P/T) | Continuous effects: layers 1–7 with sublayers, timestamps, dependencies; dynamic affected sets from selectors | 613 |
| **Legal actions** of the deciding player | Restrictions and permissions (can't cast/attack/block/activate, may play from X, extra land drops, timing changes) | 101.2, 117, 305.2, 508–509, 601–602 |
| **Costs** of a spell or ability | Increases, reductions, additional and alternative costs | 601.2f, 118 |
| **Turn structure** | Skip/extra turn/phase/step, "end the turn" | 500.7–500.11, 712 |
| **Game-rule modifiers** | "can't lose", max hand size, damage can't be prevented, … | 101.1, 104, 119, 402.2 |

Replacement and prevention rules live with the event pipeline (§3.1). A **rule object** is
uniform: `(source, applicability predicate, modification, duration, timestamp, dependency
info)`. Static abilities, resolved "until end of turn" effects and Auras/Equipment all produce
rule objects. Only their lifetime differs. Indexing rule objects by the projection and event
kind they touch keeps everything O(relevant rules).

### 3.3 Triggers

A trigger is `(event kind, payload pattern as selectors, look-back flag per 603.10, optional
intervening-if, controller rule)`. Dispatch is O(listeners for that kind). Delayed triggers
(603.7) are listener rule objects with a lifetime. State triggers (603.8) are checked with SBAs.

### 3.4 Decisions

One protocol: `Pending { player, kind }`, with a small closed set of kinds:

- choose objects/players (min/max, from a set)
- number
- mode
- yes/no
- order (triggers, replacements, library)
- pay (the mana payment sub-loop, reusable outside casting: "unless pays {3}")
- declare (attackers/blockers, validated as a whole with the requirement solver)

New mechanics reuse these. `legal()` stays canonical and complete.

### 3.5 Loops and termination

The engine never assumes termination (Turing completeness). Two rules:
- **Mandatory loops**: a repeated state hash with no player choice in between → the game is a
  draw (104.4b). We already have a canonical state hash.
- **Optional loops**: the 732 shortcut protocol is a later protocol extension. Until then, step
  limits are host policy, not engine semantics.

---

## 4. Authoring pipeline (our novel part)

Arena compiles Oracle text with a hand-built grammar and first-order-logic semantics
(deterministic, 75–80% automatic). We use an **LLM as the front-end**, and make its output
trustworthy the same way compilers do:

1. **Typed IR + compiler checks** (exists): ill-typed or undefined references are rejected with
   spans.
2. **Capability gate** (exists): unimplemented rules are rejected with the CR section.
3. **Renderer round-trip (new)**: render IR → Oracle-style text and compare with the real Oracle
   text after normalization. A mismatch flags the card for review. This catches the
   failure type checks can't: a well-typed card that means something else.
4. **Behavioral coverage** (exists): every converted card is played, activated and triggered in
   random games with all oracles on.
5. **Artifacts are deterministic**: `.card` files are the checked-in compiled output (like
   Ironsmith's catalogue); LLM nondeterminism never reaches the engine.

Over time the corpus of verified `.card` files could train or validate a deterministic parser.
The LLM is a bootstrap, not a runtime dependency.

---

## 5. What changes in the current code (mapping)

| Today | Becomes |
|---|---|
| `ev_*` mutate immediately; prevention hard-coded in `ev_damage` | VM/procedures `Propose` events; kernel replacement step; `ev_*` remain the apply stage |
| `run_ops` recursive op tree; special-cased ops | Flat bytecode + resumable VM with registers and `Decide` |
| `CostProg { mana, tap, sacrifice_self }` | Cost programs on the same VM |
| `Chars` partial; selectors read printed subtypes and object controller | Full characteristics projection; selectors read only the projection |
| `ContinuousEffect` with locked sets; statics only shields | Uniform rule objects for all projections; dynamic affected sets |
| `Object.ability` flag bits; tokens as synthetic `CardId` | `DefRef` |
| Hand-matched ETB/dies triggers | Data triggers: event pattern + look-back + intervening-if |
| Special `Response` variants growing per mechanic | Closed decision vocabulary (§3.4) |

Unchanged: the frame interpreter, journal/rollback, arena and 400.7 identities, oracles, hidden
information, replays and hashes, the S-expression DSL as the IR's surface syntax, Oracle-ID
identity, the capability gate and the coverage gates.

---

## 6. How we validate before coding

1. **Stress catalog** (`docs/architectures/stress-catalog.md`): about 40 hard cards, each written on paper
   in the IR and traced through the kernel. A card that needs a *new mechanism* rather than new
   *vocabulary* means the model is wrong; fix the model, not the card. Candidates:
   - Humility + Opalescence (layer dependencies)
   - Blood Moon (layer 4 on lands)
   - Doubling Season, Panharmonicon, Torpor Orb (replacement/trigger modifiers)
   - Mindslaver and Emrakul (controlling a player's turn)
   - Sundial, Time Stop (end the turn)
   - Teferi's Protection (phasing, "can't lose")
   - Platinum Angel, Lich's Mirror
   - Fling, Living Death
   - Mana Leak (pay inside resolution)
   - Reverberate (copy a spell, new targets)
   - Phantasmal Image (copy + additional text)
   - Lure (requirements)
   - Sylvan Library
   - Split Second
   - Hall of the Bandit Lord
   - Thalia (cost increase)
   - Worldslayer
   - Scrambleverse
2. **Corpus analysis**: measure keyword and template frequency across all Oracle cards to size the
   vocabulary and order the work.
3. **Behavior-preserving refactor** of the current engine onto the model. All 82 M12 cards and
   every test must pass unchanged.

## 7. Open questions

1. Rule objects for statics: one generic structure with the projection as a field (above), or
   typed per projection with a shared header? (Typed is safer; generic is smaller.)
2. Dependency ordering (613.8): implement the general algorithm from the start, or detect
   "dependency-capable" rule objects and fall back to full recomputation (SPEC §5.3)?
3. Should the legal-actions projection be computed eagerly (cached per priority) or lazily per
   query? It affects `legal()` cost bounds in SPEC §5.9.
4. Renderer round-trip: exact templated match, or normalized similarity with human review above
   a threshold?
5. Do we keep the per-set wave plan, or switch to "mechanism coverage" ordering from the corpus
   analysis, with M12 as the integration test?

## Sources

- WotC, "On Whiteboards, Naps, and Living Breakthrough": https://magic.wizards.com/en/news/mtg-arena/on-whiteboards-naps-and-living-breakthrough
- Arena GRE/GRP discussion (WotC staff comments): https://tildes.net/~comp/14xt/why_i_decided_not_to_do_emrakul_and_how_we_shipped_it_anyway , https://devtrackers.gg/magic-arena/reddit?page=14
- Ironsmith: https://github.com/Chiplis/ironsmith/wiki
- Argentum Engine: https://github.com/rwaldron/argentum-engine
- Rummage layer system: https://tyler274.github.io/rummage/mtg_rules/layer_system.html
- Phase (Rust engine): https://github.com/lgray/phase
- Churchill, Biderman, Herrick, "Magic: The Gathering is Turing Complete" (FUN 2021): https://arxiv.org/abs/1904.09828
- Forge scripting: https://github.com/Card-Forge/forge/wiki/Card-scripting-API
