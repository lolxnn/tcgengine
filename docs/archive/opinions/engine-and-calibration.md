# The engine, what the probing showed, and what "accurate" should mean

*Opinion, 2026-11-21. Written to be read cold. §1 states the purpose as the owner put it. §2
describes the architecture at the level a reviewer needs to judge it: what was designed, what was
found empirically, and how big each part is. §3 describes the last rounds of random and targeted
probing and what they found. §4 is the assessment, §5 what I think follows from it, §6 where I
may be wrong, §7 where to look. It follows `corpus-strategy.md` and `k9-fable.md` and does not
repeat their arguments. Nothing here is decided.*

---

## 1. Purpose

The project sits between two purposes:

- **a research instrument**: an engine exact enough, on a known set of cards and interactions, to
  run experiments on (agents that play, rules questions, simulation), deterministic and fast;
- **research on the method**: whether one of the most intricate rule systems people play can be
  mechanized by a typed card language, a kernel traceable to the Comprehensive Rules, and LLM
  agents converting card text.

A complete reference implementation of Magic is out of scope (legal reasons among others),
though a sufficiently accurate instrument could grow toward it.

Exact simulation of the whole game was given up early. Since K2–K4 the engine *bails out* on
purpose: the capability gate refuses cards whose rules aren't implemented, the compiler refuses
forms that would compile and do nothing, `Limits` end games that would not terminate, and the
known hard interactions of the stress catalog were designed for or excluded explicitly. So the
research question is double: **how to be accurate, and how to know when it isn't possible.** Both
are deliverables.

---

## 2. The architecture

### 2.1 Lineage

The design (`docs/architectures/v0.5.md`, from the research in `docs/adr/`) is not new in its
parts. It takes what independent engines converged on (`docs/archive/adr/prior-art.md`,
`representation-and-execution-model.md`):

- **a thin rules kernel and cards as data** (Arena's Game Rules Engine "knows only the basic rules";
  Argentum composes effects from small atoms), against **per-card code** (Forge's scripts with
  per-release subsystems, XMage's tens of thousands of Java classes);
- **events, not mutations**: proposed actions are visible and editable before they happen
  (Arena's "whiteboard": indestructible erases a Destroy, Unearth replaces it);
- **derived state as a projection** over base facts (the 613 layer system as a pure function);
- **resolution that pauses on decisions** instead of calling into a UI.

What is less common is the combination: all four at once, under a deterministic, snapshotable,
hash-checked state, with every rule implementation tied to a CR number, and a card language that
LLM agents write and a compiler judges.

### 2.2 The five kernel concepts (designed, and they held)

| Concept | What it is | Where, size |
|---|---|---|
| **State** | Base facts only: objects in a generational arena, zones, statuses, counters, damage, players, the turn, designations, recorded effects, links, object memory, the successor map (old id → new id at each zone change), last known information, the continuation stack, the RNG. Written only by `apply`. | `state/` (≈2,200 lines) |
| **Events** | The only way state changes. Proposed in batches by procedures and programs, they pass a replacement step, are applied, logged, and matched against triggers. | `event.rs`, `state/apply.rs`, `replace.rs`, `frames/events.rs` (≈2,500) |
| **Programs** | Card effects, costs, trigger and replacement bodies: an IR interpreted with an explicit continuation. | `interp/` (≈2,800) |
| **Rules** | Rule objects instantiated from projected static abilities and recorded effects: they modify projections (layers) or events (replacements, prohibitions). | `chars.rs` (layers), `replace.rs` |
| **Procedures** | The CR procedures in Rust: turns and steps, priority, casting and activating, combat, state-based actions, cleanup. | `frames/`, `cast/`, `combat.rs` (≈5,500) |

The kernel is about 16,500 lines of Rust in all. These concepts were designed before code
(v0.5, K0 "on paper", traced through a stress catalog of hard interactions) and none has had to
change since. That is the strongest evidence the architecture is sound: five sets and the
corpus probes and census slices since then (1,801 cards in the pool), new mechanics are new
*vocabulary* plugged into these concepts, not new concepts.

### 2.3 One continuation stack; decisions as the only suspension

Procedures and card programs are frames on one stack (`frames/mod.rs`): turn, step, priority,
cast, combat declarations, cleanup, state-based actions, program frames, and a `Propose` frame for
the event pipeline. A frame advances and returns what happens next: keep going, call a child,
replace itself, or **ask a player**. Asking is the only way the game stops. Single-option
decisions are taken automatically. So the whole game, including a replacement's own choice in the
middle of a batch, is resumable data: the state can be snapshotted at any decision, hashed,
replayed, rewound (the simulator's Ctrl+Z is a snapshot), and run identically natively and in
WebAssembly. A cast opens a journal scope, so an illegal cast is rolled back (734).

### 2.4 Events, replacement, triggers

A batch of proposed events goes through the replacement step: applicable replacement and
prevention rules are found, the affected player chooses the order (616.1), a replaced event
inherits its lineage so a rule applies once (614.5), and what a replacement does instead is a
program whose events carry the replaced event's cause (a discard exiled instead is still a
discard). The batch is applied, then matched against triggers: leaves-the-battlefield triggers
"look back" with the characteristics from before the batch (603.10a); "one or more" triggers
fire once per batch; delayed and reflexive triggers have their own lists; listeners exist on the
battlefield, in graveyards, in exile, on the stack and in the command zone only for abilities that
say so (113.6). There are 81 event kinds today, against the 25–30 the design expected; most of the
excess are kernel-only bookkeeping events (links, joining combat, marks), so the *rules-visible*
set grew less than the number suggests, but it grew.

### 2.5 Projections and the layer loop

Characteristics are never stored; they are a projection over base state (`chars.rs`): copiable
values, then the seven layers with timestamps and dependencies, from static abilities that apply
in the object's zone and from recorded effects. Characteristic-defining abilities apply in all
zones. A projection can be hypothetical (Blood Moon with Glacial Fortress) and is cached per state
epoch. Rule objects for the event step (replacements, prohibitions, cost changes) come out of the
same pass.

### 2.6 Programs, the IR and the language

A card (`cards/oracle/*.card`, 1,801 files) is an S-expression compiled by `tcg-lang` (3,700 lines)
to the IR (`tcg-ir`, 2,100). The IR: a `CardDef` with characteristics and abilities (spell,
activated, triggered with a pattern and options, static with rules, keyword); a `Program` is a
header (targets, modes, additional costs) and a body of statements; statements are verbs, choices,
conditionals, loops, effects with durations, delayed and reflexive triggers, and bindings. Bindings
come in three kinds that encode the identity rules of 400.7: **Live** (an object followed through
last known information after it moves), **Moved** (the object in its new zone), **Result** (a
value). Expressions and predicates read the projected state.

Keywords and keyword actions are not in the kernel: they are macros in `cards/prelude.card`
(419 lines; `defkeyword`, `defverb`, `defselector`) written in the card language, with hygiene,
so flashback, cycling, ninjutsu, madness, cascade, explore, goad and the rest are a few lines each.

### 2.7 What converged empirically

The concepts above were designed. Almost everything *inside* them was found by converting cards:

- **The vocabulary.** Today the IR has 45 verbs, 73 expression forms, 48 predicates, 63
  modifications, 20 statement kinds, 17 cost parts, 25 trigger event kinds. Each came from a card
  that needed it and a gap filed when it didn't exist.
- **The encoding of characteristics and objects**: face-down and its kinds, transformed faces,
  token bases, "enters with", successors, memory, links; each added when a mechanic needed it.
- **Trigger options**: per batch, per player, once each turn, the Nth event of a turn, the count
  of a batch, a zone.
- **The authoring discipline**: exact or gapped, no per-card code, the compiler as judge,
  silent-form guards.

Is the vocabulary converging? IR source grew by about 28 lines per 100 cards converted between
Nov 17 and 19, then about 45 and 50 per 100 in the next two days. That looks like divergence, but
it is confounded: the later cards were chosen *because* they needed new constructs (targeted
slices after gap rounds). The honest statement is that convergence hasn't been measured on an
unbiased sample, and it's measurable.

### 2.8 Casting, mana, decisions, players

Casting follows 601.2 step by step (announce, modes, targets, total cost, payment, become cast);
affordability is three-valued (yes, no, unknown) and computed by matching mana symbols to sources
(Hall's condition), with spending restrictions and source tracking. Decisions are typed (choose
objects, numbers, targets, attacks, orders, yes/no, payments) with a `legal` list for each, which is
what agents, the random player and the web simulator all use. The engine is N-player throughout
(multiplayer options are setup data; Commander rules are implemented).

### 2.9 Determinism, verification and the gate

PCG64 randomness, a canonical byte encoding and SipHash-128 state hashes (`tcg-base`); golden
games must hash the same natively and in WebAssembly. `scripts/check.sh commit` runs format,
clippy, every test (404) and 150 random games over the whole pool, the CR annotation check, the
golden comparison and a benchmark against a frozen pool. `cargo cr` ties code and tests to rule
numbers: 447 of 3,182 numbered rules are implemented, 407 with a test.

### 2.10 The authoring pipeline as designed, and as run

v0.5 §7 designed seven checks for converted cards:

| Check | Status |
|---|---|
| 1. Typed IR and compiler checks | runs on every card |
| 2. Capability gate | runs |
| 3. Independent double conversion | run on a sample (15 cards per slice), not on every card |
| 4. Renderer IR → Oracle-style text, as arbiter | **never built** |
| 5. Rulings as tests | **not run systematically** (some tests cite rulings; there is no pipeline) |
| 6. Behavioral coverage by random games | runs, but checks invariants (no crash, no hang, conservation, determinism), not behavior |
| 7. Deterministic artifacts | runs |

The two checks that judge *meaning* against an outside reference, the renderer and the rulings,
are exactly the two that never ran.

---

## 3. The last rounds of probing (2026-11-20 to 22)

### 3.1 Random census

Three slices of 60 cards drawn from the 26,000 never attempted (seed 20261121): 51, 44 and 49
accepted, **144 of 180 (80%)**. Sonnet agents convert in batches of 20 from the raw Oracle text and
rulings; a reviewer reads every file, reads or tests every doubt the agents raise, and compares a
blind second conversion of a sample. A converted card costs about 7,500 tokens. The three slices
agreed closely; the playable share of untried cards is known to within a few points.

### 3.2 Gap rounds and targeted slices

About forty gaps were built: trigger options, predicates, prelude keywords and keyword actions, and
kernel pieces (extra turns, entering transformed or attacking a given player, moving counters,
casting for a stated cost, exile-zone triggers). After each round a targeted slice converted
untried cards using what was built: 31/43, 12/27, 29/45, 38/60, and 26 of 27 cards earlier slices
had blocked. The blind second runs were identical on about three cards in four and gave an
equivalent reading on most of the rest; about one card per slice was changed after comparing.

Playable cards went from 1,600 to 1,842 (the 1,801 card files plus 41 vanilla cards, which are
played from their raw Oracle data and need no file); cards blocked by a known gap from 4,401 to
3,893.

### 3.3 What was found

| Defect | Blast radius | Found by |
|---|---|---|
| Tokens never triggered "enters" abilities | ~290 pooled cards with an enters trigger | a test written for a new gap |
| A free cast skipped commander tax and cost increases | every free cast of a commander | a doubt |
| Commander "dies" triggers never fired | commanders with a dies trigger | a doubt |
| "Can't cast" didn't apply to casts during resolution | free casts, cascade | a doubt |
| A discard replaced by exile wasn't a discard | madness; any discard exiled instead | a doubt |
| "+X/+X where X is …" re-read X on every layer pass (611.2c) | 8 pooled cards | the blind second run |
| Mana of a chosen color dropped its spending restriction | Jeweled Lotus and kin | a doubt |
| Creature types were the subtypes seen on creature cards | latent (reconfigure Equipment) | an agent's gap report |
| The importer dropped color indicators | Rograkh was colorless | a doubt |
| `:attacking` silently swallowed the next option | latent | an agent's report |
| Macro hygiene renamed a subtype word | latent | writing a prelude verb |

Three things stand out:

1. **None was caught by the checks that run on every card** (compiler, gate, random games).
   Every one surfaced when someone looked at what a card *does*.
2. **None was in the territory the K2–K4 bail-outs were designed around.** They are ordinary
   mechanics (tokens entering, a discard, a "+X/+X") meeting each other.
3. **Several were silently wrong across many cards already counted as playable.**

The rounds also showed drift in the kernel's shape: the kernel matches the keyword name
`changeling` (so a granted changeling did nothing), `modified` was built as a mechanic-shaped
predicate where a general "has an attached object matching P" was the reusable piece, and two
checks read an expression's debug text instead of walking it. Small individually; together, the
shape a gap-per-round process takes under time pressure.

---

## 4. Assessment

### 4.1 The architecture is not the problem

The five concepts held through five sets and a corpus probe; the defects of §3.3 were in
vocabulary and wiring, fixed locally, without touching the concepts. Nothing found suggests the
event / projection / continuation design is wrong. The risk the earlier opinions named, a late
architectural surprise, hasn't appeared.

### 4.2 What the numbers measure

Every headline number (cards playable, gaps open, census acceptance) measures whether a card can be
*written*, and whether the pool survives random play. None measures whether a card *behaves* as its
text says. "Playable" is a coverage number. Given §3.3, the share of playable cards that misbehave
is unknown and not obviously small.

### 4.3 Accurate is the wrong target; calibrated is the right one

For an instrument that admits it can't be exact, every outcome is one of three:

| | |
|---|---|
| **correct** | the engine does what the rules say |
| **flagged** | it refuses, bails out, or the card is gapped or gated: honest, costs coverage |
| **silently wrong** | it plays on and does the wrong thing: costs trust in every result built on it |

The instrument is usable for research when the silently wrong share is small *and known*, and the
method's contribution is the boundary between the first two and the third. The bail-outs designed
in K2–K4 drew that boundary a priori around the known hard interactions. §3.3 says the real
silent failures are elsewhere, in ordinary mechanics meeting each other. I don't think the
boundary *can* be drawn a priori; it has to be found empirically and kept up to date as mechanisms
are added. The compiler guards added in these rounds (stun counters before they were built, a
player's protection from a quality, the hygiene leak, the `:attacking` flag) were already this:
turning a silent failure into a flagged one. It hasn't been named or measured as the goal.

### 4.4 Planning building blocks versus sampling the corpus

Both answer *what is missing*. Families of primitives designed from gap descriptions (the stack
remembering how a spell was cast; richer events; choices; entering the battlefield) are a good
map of recent cards, but designing a building block before its cases are in hand risks the wrong
abstraction, and building for whichever card a sampler surfaces risks the special case. Neither
asks *what is wrong*, which §4.2 and §4.3 say is the question that matters now.

---

## 5. What follows

Not a plan; what the analysis points to.

- **Measure the silently wrong rate against an outside oracle.** The 1,801 pooled cards carry
  **4,187 Scryfall rulings**. A ruling is an authoritative statement of behavior, usually a
  ready-made scenario. Running them is the pipeline's unbuilt step 5. A pilot of about 30 random
  rulings would give three numbers: the share that can become a runnable test, the pass rate, and
  for failures the split between a bad conversion, a missing piece and a kernel defect. Those
  numbers decide most of what comes next, including whether coverage work should resume as it was.
- **Make each silent failure found either fixed or flagged.** A fix where the mechanism is
  understood; otherwise a guard (compiler refusal, kernel bail-out with a reason) so the failure
  becomes visible. Track both.
- **Build the renderer.** IR back to Oracle-style English (step 4) catches the other kind of
  silent failure, a well-typed card that says something else, mechanically and on every card.
  Rulings test the kernel; the renderer tests the conversion.
- **Measure vocabulary convergence on an unbiased sample:** new constructs per 100 cards drawn at
  random, not after a gap round. It answers whether the language is converging or is per-card
  code written slowly.
- **Correct the drift of §3.3** (changeling in the prelude; a general attachment predicate; an
  expression walker) and audit the kernel's shape every few rounds.

---

## 6. Where I may be wrong

- **Rulings may not mechanize well.** Many describe timing awkward to set up, or state the
  obvious. If fewer than about a third become tests, rulings are too expensive as the main
  instrument and the renderer plus targeted doubt-testing is better.
- **The pass rate could be high.** If the pilot passes 90% or more, §4.2 is overstated and the
  defects of §3.3 were the tail.
- **Per-ruling is not per-game.** For an instrument, what matters is whether a whole game contains
  a silent error; rulings probe single interactions. A good ruling pass rate is necessary, not
  sufficient. A per-game measurement needs a whole-game oracle, which raises its own accuracy and
  legal questions.
- **Coverage has value this discounts.** A larger pool exercises more interactions in random play,
  and some defects (the hung games) were found that way.
- **Eleven defects is anecdote.** Every claim above about their pattern (ordinary mechanics, never
  caught by the gate) rests on a small, non-random set: they were found by the review practices of
  these particular rounds.

---

## 7. Where to look

- Architecture: `docs/architectures/v0.5.md` (§5 kernel, §7 authoring pipeline, §9.4 evidence),
  `docs/architectures/ir-v2.md` (the language), `docs/archive/adr/prior-art.md`.
- Code: `docs/code-map.md`, then the files it points to.
- The rounds: `docs/archive/reports/2026-11-21-overnight.md`; census reviews `cards/census/review-*.md`;
  costs `cards/census/costs.tsv`; gaps `cards/gaps.tsv`.
- Rulings: `cards/rulings/*.txt`; tests per rule: `cargo cr refs RULE`.
- Earlier opinions: `docs/archive/opinions/corpus-strategy.md`, `docs/archive/opinions/k9-fable.md`.

---

## Review (2026-11-21)

An outside read (Fable, without the code) agreed with the diagnosis and corrected it in six
places. What each became, measured the same day:

1. **A conversion-error estimate already exists.** Cards changed after a blind second run: about
   4 in 100 across the slices (a floor: two runs can misread alike). Double-converting the whole
   pool costs about 13.5M tokens; the real cost is reviewing the ~25% of cards whose two
   conversions differ, mostly in equivalent ways. Sampling check 3 was a false economy. *Not yet
   done.*
2. **The defects have a shape: a second code path to one rules event that lost a property of the
   first** (token creation vs entering, the free cast vs the full cast, chosen- vs fixed-color
   mana, a replacement's substitute move). Unlike "ordinary mechanics meeting", **this boundary
   can be drawn a priori**, which contradicts §4.3 in part. *Done:* an audit of every
   rules-visible event's producers (`docs/archive/reports/2026-11-21-path-audit.md`,
   `scripts/event-producers.py`) found nine suspects; the five tested were all real and are
   fixed (tokens now enter the battlefield by the same move as everything else; tap/untap
   respect state; land mana obeys "can't activate"; "can't win" is enforced; life can't be paid
   while it can't change). Four remain open.
3. **A 30-ruling pilot can't decide its own thresholds** (27/30 is 74–97% at 95%; ~100 runnable
   rulings are needed to separate 90% from 75%), rulings must be deduplicated, and **rulings
   find bugs well but estimate the silent-wrong rate badly** (they exist where behavior
   surprised someone). The two goals are kept separate.
4. **XMage's test suite** (formal scenarios written from real games; MIT-licensed per several
   sources, the LICENSE file to be read before use) may be a cheaper oracle than prose rulings.
   Approved by the owner; disagreements are triage items, not verdicts.
5. **Firing coverage**, the missing step between invariants and behavior. *Done:* `tcg fired`
   records, over random games, which triggered abilities were present and which ever fired.
   Its first run (3,000 games) found **a whole class of silently dead triggers**: predicates
   (`owned-by`, `token`, `tapped`) read the live object, which a creature that just died no
   longer is, so "whenever a nontoken creature you own dies" never triggered (Nim Deathmantle,
   Mimic Vat, Gutter Grime, Scrapheap and others, at least 12 pooled cards), and `token` was
   wrongly true for a dying token. Fixed through last known information. It also found a game
   that never ended (a mana-neutral ability activated inside its own payment by the random
   player). Zero hits can also mean the random player never sets the situation up (the
   Shrines): a list to inspect, not verdicts.
6. **Convergence is measurable today.** *Done:* inside the pool, distinct IR constructs grow as
   n^0.20 (35 new per 100 cards early, under 3 per 100 at 1,700): the language converges, but
   partly by construction, since a card is in the pool only if the language could express it.
   On the unbiased side, each random 60-card slice blocked on 9 to 20 distinct gaps, almost none
   repeated from earlier slices, 4 to 7 new to the gap list: the frontier is a long tail.

And one structural suggestion, adopted in principle: **calibration per card, not pool-wide**:
each card gets a verification tier (compiled; double-converted; scenario-tested) and an
experiment declares the minimum tier it trusts.

Two nits fixed: the pool is 1,801 files plus 41 vanilla cards played from raw data (1,842); the
date.
