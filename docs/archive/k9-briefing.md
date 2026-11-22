# Briefing: a Magic: The Gathering rules engine, and the plan to cover every card (K9)

*Written 2026-11-19 to be read without any other document. It describes the project, what has
been measured and how, and the plan under decision, so that a reader (a person or a language
model) can understand and criticize the plan without guessing. File paths are given only for
traceability; nothing here requires opening them. Where something is not known, §11 says so.*

---

## 1. Glossary

| Term | Meaning |
|---|---|
| **CR** | The *Magic: The Gathering Comprehensive Rules*, the official rulebook (edition effective Nov 6, 2026). Rules are cited by number: 613.1 is a rule, 613.1a a sub-rule. |
| **Oracle text** | The official, current wording of a card, maintained by the game's publisher; the engine implements Oracle text, not the printed text. |
| **Oracle card** | One card identity (by its Oracle ID), regardless of how many times it was printed. Reprints share one Oracle card. |
| **Corpus** | The cards in scope: Scryfall's query `game:paper (legal:vintage OR restricted:vintage)`, **32,495 Oracle cards** (since 2026-11-20; it was `legal:commander OR restricted:vintage`, 32,659, when the figures in this briefing were measured). It excludes joke sets, digital-only cards and cards like Shahrazad. |
| **Scryfall** | A public card database; its bulk data files are the source of card text, rulings and printings. |
| **Kernel** | The engine's core in Rust: game state, rules procedures, events. |
| **Card language** | The project's own language in which each card is written (S-expressions, one file per card). |
| **IR** | Intermediate representation: the typed form a card file compiles to, which the kernel interprets. |
| **Prelude** | A file of definitions in the card language itself (keywords, keyword actions, selectors) built by composing existing forms. |
| **Construct** | Any form the language offers: a verb, an expression, a selector, a trigger pattern, a keyword, a prelude definition. 386 exist today. |
| **Gap** | A construct a card needs that doesn't exist yet. A card with a gap is *blocked*; it is not written. |
| **Certain gap** | A gap known exactly from Scryfall's structured fields, without reading the text: an unmodelled card layout, a keyword the language lacks, a mana symbol the cost parser rejects, a card type the engine rejects. |
| **Prose gap** | Any other gap; visible only by trying to write the card. |
| **Playable** | A card whose file compiles, passes the capability gate and the checks of §3.4. |
| **P1** | The project's principle "never approximate": a card that can't be expressed exactly is not written. |
| **Agent** | A language-model instance (Claude) given a batch of cards to convert, under fixed rules (§6.3). |
| **Coordinator** | The language-model session that runs the tools, launches agents, builds constructs and reports to the owner. |
| **Owner** | The person who owns the project and makes the decisions. |
| **K0 … K9** | The project's milestones (§4). K8 is the analysis just completed; K9 is the plan under decision. |
| **LKI** | Last known information (CR 608.2h): an object's characteristics as it last existed before it left a zone. |
| **Kappa** | Cohen's kappa: agreement between two raters corrected for chance; 1.0 is perfect agreement. |
| **Wilson interval** | A confidence interval for a proportion that behaves well for small samples. |
| **Good–Turing, Chao2** | Estimators of unseen species from a sample: Good–Turing gives the probability that the next observation is new; Chao2 a lower bound on the number of distinct kinds. |

## 2. The project

### 2.1 Goal and principles

A rules engine for Magic: The Gathering that implements the CR **exactly**, for every card in the
corpus, deterministically (same inputs, same game, same state hash on x86-64, aarch64 and
WebAssembly). The principles that constrain everything below:

1. **Exact or not at all (P1).** A card is implemented exactly or rejected with a named gap. No
   approximation, ever.
2. **No per-card code.** No card name or ID appears in the engine. A card's behaviour is data (its
   card file); missing behaviour is a general construct, named after the rules concept, usable by
   every card that needs it.
3. **Composition before vocabulary.** A card is written with existing constructs; a new construct
   is a prelude definition if it can be composed, a kernel feature only if it can't.
4. **The CR decides.** Rules questions are settled by looking the rule up (a tool, `cargo cr`,
   searches and annotates the CR), not from memory.
5. **N players.** The engine assumes nothing about the number of players; two is the case n = 2.

### 2.2 Architecture

- **Kernel** (Rust): one continuation stack of frames (turns, steps, priority, casting, payment,
  combat, resolution); every state change is an **event** that passes through a replacement step
  (CR 614–616) before it is applied; triggered abilities are matched against applied events
  (603), with look-back for leaving-the-battlefield triggers (603.10a); characteristics are
  computed by a **layer loop** (613); the state is hashed, snapshotted and replayable.
- **Card language → IR → kernel.** A card file is compiled against the prelude into typed IR; the
  kernel interprets the IR. A **capability gate** rejects cards using IR the kernel doesn't
  implement, naming the reason.
- **Intrinsic keywords.** A few keywords are read by kernel procedures because composing them
  would be fragile (first strike, double strike, trample, deathtouch, lifelink, haste, infect,
  wither, vigilance, flash); the rest are prelude definitions.
- **Tools.** `tcg check FILE` compiles a card, checks its Oracle ID and printed fields (loyalty,
  power and toughness, mana cost) against the raw card data, and reports `playable` or the gap.
  A **gate** runs before every commit: formatting, lints, all tests (including 150 random games),
  CR-note consistency, native-equals-WebAssembly hashes, a speed benchmark.
- **Simulator** (web): one person plays both sides through the engine's public protocol, to test
  rules by hand.

### 2.3 A card, before and after

The raw card data (from Scryfall), `cards/raw/abattoir-ghoul--2b21….txt`:

```
name: Abattoir Ghoul
oracle_id: 2b211adb-de44-4468-b65d-907a09aa7e9d
layout: normal
mana_cost: {3}{B}
type_line: Creature — Zombie
power/toughness: 3/2
oracle_text:
  First strike
  Whenever a creature dealt damage by this creature this turn dies, you gain life equal to that creature's toughness.
keywords: First strike
```

Its conversion, `cards/oracle/abattoir-ghoul--2b21….card` (Oracle text kept as comments):

```
(card "Abattoir Ghoul"
  (oracle-id "2b211adb-de44-4468-b65d-907a09aa7e9d")
  (cost {3}{B})
  (types creature)
  (subtypes zombie)
  (pt 3 2)
  ; First strike
  (keyword first-strike)
  ; Whenever a creature dealt damage by this creature this turn dies, you gain life equal to that creature's toughness.
  (triggered (dies x (and creature (dealt-damage-by this))) (gain-life you (toughness x))))
```

A prelude definition, composed from existing forms:

```
; "target creature": a creature permanent (a creature spell is not a creature permanent).
(defselector creature-permanent () (permanents creature))
```

### 2.4 How cards are converted

Cards are converted by **language-model agents**, about 20 cards per agent, following a written
skill (how to find existing constructs, the composition-first rule, the file format). An agent
may not change the language; for each card it either writes a file that `tcg check` reports
`playable`, or reports the card blocked with every missing construct. The coordinator turns
recurring gaps into constructs (with a test each) and the agents' blocked cards are retried
later. A card that compiles may still be wrong; §7 is about that.

## 3. History and status

### 3.1 Milestones

| | What | Result |
|---|---|---|
| K0–K5 | A full rewrite of the engine from an architecture document: kernel, language, layers, events, combat | the architecture in §2.2 |
| K6 | Magic 2012 re-converted as the integration test | 234 of 234 cards |
| K7 | Scars of Mirrodin, Innistrad, Mirrodin Besieged, New Phyrexia, set by set | closed as the "MVP": about 1,000 cards, playable in the simulator |
| K8 | Analysis: tools and statistics to decide how to do all of Magic | completed in this phase; §5–§7 |
| K9 | All cards | **the plan under decision** (§8) |

### 3.2 Status now

- **1,231 card files** playable (the five K7 sets and 222 cards converted during K8's probe), plus
  vanilla and basic cards read directly from their raw data. **About 31,400** Oracle cards remain.
- **N players:** during K8 the engine was found to gate games to two players. Combat had a single
  defending player and leaving the game was unimplemented. Both were fixed (CR 800–803): any
  number of players from 2 to 64, attack options as setup data, each attacker with its own
  defending player, blocks per defending player in turn order, a full "leave the game" procedure.
  Open parts are recorded (team variants and limited range of influence are not modelled).
- The CR notes record, per rule, whether it is implemented, partial (and what's missing), or
  needed. 287 rules are annotated.

## 4. What K8 set out to answer

How should ~31,400 cards be converted, in what order, at what cost, and with what checks, given
that: the five converted sets are from one era (2010–2011) while 43% of the corpus is from the
2020s; most cards need no new construct but some need deep kernel changes; and a mistake in a
construct spreads to every card built on it?

## 5. What K8 measured, and how

### 5.1 Text analysis cannot predict what the engine supports

- Whole ability lines don't repeat: after normalizing names, numbers, mana, colours and types,
  the corpus has 30,006 distinct lines, 26,010 on one card each. Converting "by template" is not
  possible.
- **Backtest.** For two past sets, predict each set's *first-pass blocked cards* (recorded in the
  repository's history) from only the sets converted before it, using text features. Results:
  predicting from unseen lines or sentences flags 80–85% of cards (100% recall, 19–26%
  precision); predicting from unseen "slots" (trigger, cost, verb, layer…) gives recall 68–87%,
  precision 21–32%. Calibrated, the signal moves the blocked probability only from 10% to 30%.
- **Conclusion:** only the compiler can judge; conversion attempts are the measuring instrument.

### 5.2 Certain gaps

From Scryfall's structured fields, exactly:

- an unmodelled layout (the engine models normal and transform cards): saga, adventure, split,
  modal double-faced, prepare, class, mutate, leveler, meld, flip, prototype, case;
- a keyword ability (CR 702) or keyword action (701) the language lacks (ability words and
  flavor words have no rules and don't count);
- a mana symbol the cost parser rejects: hybrid (`{W/U}`), colorless `{C}`, snow, energy, untap;
- a card type the capability gate rejects: kindred, battle.

**7,045 cards (22%)** have a certain gap; there are **215 distinct ones**; the top 25 cover 49%
of their occurrences, the top 100 81%. Hybrid mana is the largest (684 cards).

### 5.3 The probe

- **Design.** A stratified random sample of **405 cards**, drawn once with a fixed seed:
  *probe A*, 320 cards with no certain gap, in proportion to the corpus by era (first-printing
  date: 1993–2002, 2003–09, 2010–14, 2015–19, 2020–26), at least 30 per era; *probe B*, 85 cards
  with a certain gap, to see whether they also have prose gaps. Each era group was split into
  two halves; half 1's estimates were then checked against half 2.
- **The instrument.** 20 batches of about 20 cards, one agent each, converting under these rules:
  no language changes; every playable card checked by `tcg check`; for a blocked card, **every**
  missing construct named (after the first gap, keep reading as if it were filled), by an ID from
  the gap registry or as a new gap with a proposed ID, the CR rule, and a regular expression
  matching the same template, counted over the corpus; a card's known certain gap named in the
  prompt, so the agent looks only for others; any claim that part of a blocked card *can* be
  written proved by a compiled scratch file. Four batches were converted twice by independent
  agents.
- **The registry.** Every gap has a stable ID (`keyword/cycling`, `cost/hybrid`,
  `prose/reflexive-trigger`, …), CR rule, corpus count and the cards known to be blocked by it.
  Different names agents gave the same gap are merged by recorded decision (an alias file with
  the reason for each merge). 328 gaps are registered.

### 5.4 Results

| Measure | Value |
|---|---|
| Cards with no certain gap, playable with today's language | **69.7% ± 4.9%**, about 17,600 of 25,320 |
| … by era | 1993–2002 **72%**, 2003–09 **85%**, 2010–14 **77%**, 2015–19 **78%**, 2020s **57%** |
| Certain-gap cards with no other gap | **68%** (95% interval 58–77%) |
| Remaining corpus playable once converted, with today's language | **about 56%** |
| Half 1 predicting half 2 | 70.9% vs 68.6% overall; 4 of 5 era intervals contain half 2's value (about 4.75 expected) |
| Distinct prose gaps seen | 99; corpus total **at least 352** (Chao2: 78 seen once, 12 twice) |
| Chance a prose gap in a new card is unseen | **about 68%**, predicted by Good–Turing from half 1 and observed exactly in half 2 |
| New prose gaps per 100 cards | **37–39 for the 2020s** in both halves; 6–24 for older eras |
| Two independent agents agree | outcome (playable vs blocked) on **81 of 81** cards (kappa 1.00); the same gap IDs on **94%** of cards both called blocked |
| Cost per conversion attempt | about **5,843 tokens** (97k–152k per batch of about 20 cards) |

The largest gaps by expected cards unlocked (cards for which it is the only certain gap, times
68%): hybrid mana ~360, cycling ~250, kicker ~170, morph ~130, sagas ~120, partner ~120, crew
~105, ward ~95, adventures ~95. The recurring prose gaps: "the Nth event each turn" triggers
(8 probe cards; 93 by pattern), cast from a zone, turned-face-up triggers (119 by pattern),
reflexive "when you do" triggers (365), the monarch (63), copies with exceptions (213), the
Commander designation (39), a spell's own cast trigger (88), card types among cards (85).

## 6. Defects found during K8

### 6.1 The list

All of these had passed every existing test:

| Defect | Rule | Found by |
|---|---|---|
| Setting a creature type wiped other subtypes (an Equipment made a Frog lost "Equipment") | 205.1a | a conversion agent's doubt |
| Tezzeret, Agent of Bolas had no starting loyalty (died on entering) | 306.5b | a new test |
| "A creature died this turn" ignored creature tokens; "you controlled" read the owner | 608.2h | two agents' doubts, then a test |
| "Same name as" read printed names (Evil Twin couldn't target what it copied) | 201.2, 707.2 | an agent's doubt, then a test |
| A discard paid as a cost wasn't a discard | 701.9a | a test of an agent's doubt |
| "Only once each turn" ignored which object granted the ability (Dionus) | 603.2h | a random review |
| Six cards couldn't target planeswalkers where the text says "player or planeswalker" | P1 | an agent |
| Lightning Blow approximated "the next turn's upkeep" | P1 | a random review |
| The compiler accepted counters with unimplemented rules, and triggers in zones never listened to | 122.1, 113.6 | agents |

### 6.2 What it means

A random review of 20 playable probe cards found **2 defects (10%; interval about 3–30%), both
in constructs, none in the agents' reading of the cards**. The probe's other defects had the same
shape. **The risk is construct behaviour, not misread cards, and no existing test caught any of
it.** K9's checks are designed around that (§8.5).

## 7. The decision K9 must make

How to run the conversion of ~31,400 cards: in what unit (sets, constructs, eras), in what order,
with which checks first, and when to stop and redesign. Four options were compared:

| Option | For | Against |
|---|---|---|
| A. Set by set (as in K7) | coherent sets for the simulator | orders work by release date, not value; sets re-meet the same gaps |
| B. Constructs first, convert after | fewer failed attempts | unlock estimates from a sample are noise below the top few gaps; delays the ~17,500 cards that need no construct |
| C. Census first, by era (**recommended**) | converts the bulk early; every failed attempt yields gap data for the order; highest-yield eras first keep failures cheap | ~44M tokens of failed attempts; sets complete only at the end |
| D. Predict first (a model triages cards) | cheaper attempts | text can't predict coverage (§5.1); an outside reviewer advised against it |

## 8. The plan (recommended)

### 8.1 Entry conditions, before any bulk conversion

1. **A renderer**: each construct has an English template; a card's compiled form is rendered to
   Oracle-style text and compared with its Oracle text. It is the check that scales to every card.
   Stop threshold: more than 2–3% false-playables among converted cards.
2. **Invariant spikes**: for each assumption the kernel makes, one time-capped experiment ending
   in a failing test and an estimate of the change. The assumptions: one object is one card with
   one face (split, adventure, modal double-faced, meld, mutate, prototype, prepare cards); a
   permanent's rules come from its card (sagas, classes, levelers); a player sees only their own
   hidden information (controlling another player, CR 724.4); the turn structure is fixed (extra
   turns and combats); characteristics come from the implemented layers (text-changing effects);
   one game (restarting, subgames); Commander's command zone and designation (903). Already
   handled, no spike: ending the turn, backing out of a failed cast, two players.
3. **Provenance in card files**: each card records the hash of its Oracle text and the versions of
   the constructs it uses, so a changed construct flags its cards for review.
4. **Derived state encoding**: adding a recorded fact should not need hand-written encoding.
5. **Card folders split for scale**, before writing tens of thousands of files.
6. **An effort ledger**: per construct, the code changed, tests, time and cards unlocked. Without
   it, the calendar can't be forecast.

### 8.2 The wave cycle

Each wave: (1) plan the cards and constructs; (2) build constructs, each with CR notes, a test
that fails before and passes after, a renderer template and a ledger row; (3) convert in batches
under the probe's rules; (4) check: the renderer on every new card, 10% of batches converted
twice, a random review sample, the full gate; (5) merge new gaps into the registry, with merge
decisions recorded; (6) re-estimate shares, the discovery curve, the defect rate and cost; (7)
report.

### 8.3 The waves

Census of the 25,320 cards with no certain gap, by era, highest yield first, each wave cut into
slices of about 1,000 cards:

| Wave | Era | Cards | Expected playable | Tokens | Of which failed attempts |
|---|---|---:|---:|---:|---:|
| C1 | 2003–2009 | 3,631 | ~3,080 | 21M | 3M |
| C2 | 2015–2019 | 4,022 | ~3,150 | 24M | 5M |
| C3 | 2010–2014 | 2,380 | ~1,830 | 14M | 3M |
| C4 | 1993–2002 | 5,400 | ~3,890 | 32M | 9M |
| C5 | 2020–2026 | 9,887 | ~5,620 | 58M | 25M |
| | | **25,320** | **~17,570** | **148M** | **44M** |

Construct waves run between census slices, in order of cards unlocked per unit of kernel work
(§5.4's list first); after each, blocked cards whose gaps have all closed are retried.
Dependencies: devotion after hybrid mana; the multi-face layouts after their spike; the cycle
trigger with cycling; the turned-face-up trigger with morph.

### 8.4 Forecast

| | Low | Expected | High |
|---|---:|---:|---:|
| Census | 140M | 148M | 160M |
| Retries after constructs | 30M | 45M | 70M |
| Certain-gap cards, after their constructs | 35M | 41M | 50M |
| Reviews and double runs | 10M | 20M | 30M |
| **Conversion tokens** | **~215M** | **~255M** | **~310M** |

Constructs: 215 certain gaps and at least 352 prose gaps; their effort is **not measured** and
decides the calendar.

### 8.5 Quality system

Compiler and capability gate (every card); printed-field check against the raw data (every
card); renderer (every card); mechanism test (every construct); random games with 2 to 6
players, including random concessions (every commit); double conversion (10% of batches); a
random review sample (every wave: 20 cards until the renderer runs, then sized so that zero
defects in the sample bounds the rate under 2% at 95% confidence, about 150 cards).

### 8.6 Stop and redesign if

- the renderer or a review finds more than 2–3% false-playables;
- double-conversion agreement falls under kappa 0.6, or gap IDs under 70%;
- a spike shows the object model can't express multi-face cards without changing existing card
  files;
- the discovery curve (new kernel-touching gaps per 100 cards) doesn't fall over two waves of the
  same era once their constructs are built;
- kernel lines changed per 100 cards on a 2020s wave return to the K7 Scars of Mirrodin level
  (about 680).

### 8.7 Out of scope

Cards outside the corpus; cards quarantined by decision (Karn Liberated restarts the game;
Bludgeon Brawl needs machinery no other card needs); team variants and limited range of
influence until decided; digital-only mechanics, by decision when met.

## 9. Decisions pending with the owner

1. All entry conditions before the first census wave, or start the census alongside the renderer.
2. Census order: highest yield first, or the 2020s first.
3. Commander as a format (command zone, designation, partner, color identity) in the first
   construct waves, or later.
4. The review threshold (2–3% false-playables, or another figure).
5. Mining two open-source engines' card data (Forge, GPL-licensed; XMage, MIT) as analysis input
   only, scored like any other predictor: before K9, or not at all. Nothing of their code enters
   this engine.
6. Sets in the simulator: finish a set on purpose when needed, or make set completeness a goal of
   every wave.

## 10. Prior outside review

An earlier version of this analysis was reviewed by another model. Its main points, all adopted:
engine change was not shown to decline across unrelated sets (the reduction seen was within one
block); token cost doesn't decide the strategy, the effort of constructs does; missing recorded
facts are only one of three classes of dangerous gap (the others: broken kernel invariants, and
effects on rules objects such as text changes); the CR is not a good key for gaps (one rule
covers hundreds of capabilities), so gap IDs are; a renderer is the scalable check for
well-typed wrong cards; spikes on the kernel's invariants should come before bulk conversion;
agents must list every gap of a blocked card; two-run agreement measures the instrument.

## 11. What is not known (don't assume it)

- **The effort of a construct.** No per-construct measurement exists yet.
- **Whether the discovery curve falls** once constructs are built; no constructs were built
  between the probe's halves.
- **The defect rate at scale.** It rests on a 20-card review.
- **How the 2020s behave under construction**, beyond their 57% playable share and their gap rate.
- **Whether the renderer can be made precise enough** to be a stop criterion: it has not been
  built.
- **The token cost of constructs and reviews**, beyond the conversion figures above.
- The figures in §5 are for the corpus as of 2026-11-19; new card releases add to it.

## 12. If you are asked for an opinion

The most useful feedback concerns: whether the census-first decision (§7) follows from the
measurements (§5); whether the entry conditions (§8.1) are the right ones and complete; whether
the stop criteria (§8.6) would catch the failures that matter; which kernel assumptions are
missing from the spike list; and whether anything in §11 should be measured before deciding
rather than during K9.
