# Plan: K9, all of Magic — draft, revision 2

Status: **draft for decision** (2026-11-19). This is the strategy for the rest of the project: how
about 31,400 more Oracle cards become playable or are rejected with a named gap. It rests on
K8's measurements (`docs/plans/k8-corpus-analysis.md`, `cards/probe/`,
`scripts/corpus-estimate.py`) and on the outside review (`docs/opinions/corpus-strategy.md`, the
question; `docs/opinions/corpus-strategy-fable.md`, the answer). Revision 2 adds the
reasoning, the alternatives, the wave plan and the quality system in detail.

**How to read it.** §1 is the decision in a paragraph. §2 is what we know, with the evidence. §3
compares the ways K9 could be run. §4–§9 are the plan. §10–§12 are what could go wrong and when to
stop. §13 lists the decisions that are yours.

## 1. The decision in a paragraph

Run K9 as **waves over the corpus**, not set by set. Before the first wave, build the checks
that scale (a renderer that compares each card's meaning with its Oracle text, mechanism tests
for every construct) and run **spikes** on the kernel's assumptions, because the probe showed
that the expensive failures are wrong constructs, not misread cards. Then **census** the 25,320
cards that have no certain gap, era by era, highest yield first: about 70% of them convert with
today's language (about 17,500 cards, the bulk of K9), and the blocked attempts produce the gap
labels the build order needs. In between, build constructs in order of **cards unlocked per unit
of kernel work**: the certain gaps from exact corpus counts (hybrid mana, cycling, kicker, morph,
sagas, Commander), the prose gaps by recurrence. After each wave, re-estimate everything and
revise the order; stop and redesign on the criteria of §12.

## 2. What we know

### 2.1 The corpus and where we stand

- Corpus: `legal:commander OR restricted:vintage`, **32,659** Oracle cards. Playable now: **1,231**
  card files (Magic 2012, Scars of Mirrodin, Mirrodin Besieged, New Phyrexia, Innistrad, and the
  probe's 222 playable cards), plus vanilla and basic cards. Left: about **31,400**.
- By first printing, 43% of the corpus is from the 2020s; our five sets are 2010–2011, 9% of it.
- **Certain gaps** — known from structured fields, exactly, card by card: an unmodelled layout, a
  keyword ability or action (CR 702, 701) the language lacks, a mana symbol the cost parser
  rejects (hybrid, `{C}`, snow, energy, untap), a card type the gate rejects (kindred, battle).
  **7,045 cards**, 215 gaps; the top 25 cover 49% of their occurrences, the top 100 81%.
- **Prose gaps** — everything else, visible only by attempting the card. 99 seen in the probe;
  the corpus holds **at least 352** (Chao2 lower bound: 78 seen once, 12 seen twice).

### 2.2 The probe (405 cards, stratified by era, drawn with a fixed seed)

| Measure | Value | Evidence |
|---|---|---|
| Cards with no certain gap, playable today | **69.7% ± 4.9%** (about 17,600 of 25,320) | probe A, 320 cards |
| … by era | 1993–2002 72%, 2003–09 85%, 2010–14 77%, 2015–19 78%, **2020s 57%** | |
| Certain-gap cards with no other gap | **68%** (58–77%) | probe B, 85 cards |
| Half 1 predicts half 2 | 70.9% vs 68.6% overall; 4 of 5 era intervals contain half 2 | M1 |
| A prose gap in a new card is unseen | **about two thirds**: Good–Turing from half 1 predicted 68%, half 2 measured 68% | |
| New prose gaps per 100 cards | 2020s **37–39** in both halves; older eras 6–24 | discovery curve |
| Two independent conversions agree | outcomes 81/81 (kappa 1.00); gap ids 94% once names are merged | instrument check |
| Cost of an attempt | 5,843 tokens on average (97k–152k per batch of about 20) | `cards/probe/costs.tsv` |

### 2.3 Where defects come from

On the day of the probe, the following were found in code and cards that had passed every
test: setting a creature type wiped other subtypes (205.1a); Tezzeret had no starting loyalty;
morbid ignored creature tokens that died (turn history read the card a permanent became, not
its last known information); "same name as" read printed names (Evil Twin couldn't target what
it copied); cost discards weren't discards (701.9a); "only once each turn" ignored which object
granted the ability (Dionus); six cards couldn't target planeswalkers; Lightning Blow
approximated "the next turn's upkeep". Two compiler holes were closed: counters with
unimplemented rules, and triggers in zones the kernel never listens to.

A random review of 20 playable probe cards found **2 defects (10%, interval about 3–30%), both
in constructs**, none in the agents' reading of the cards. **None of the day's defects was
caught by the existing tests; all were found by reading the rules closely.** This is the
central fact for K9's design: the risk is construct behaviour, and it must be checked by
something that scales (§8).

### 2.4 What we don't know yet

- **The effort of a construct.** Not measured; it, not conversion, decides K9's length. The
  effort ledger (K8 T7) must exist before the forecast of §9 means anything.
- **Whether the discovery curve falls** once a wave's constructs are built (it hasn't had the
  chance: no constructs were built between the probe's halves).
- **The defect rate at scale.** Twenty cards is a small sample.
- **How the 2020s behave under construction.** They are 43% of the corpus with the highest gap
  rate; their constructs (Commander, sagas, adventures, modal double-faced cards, prepare) are
  the most structural.

## 3. The options

| Option | What it is | For | Against |
|---|---|---|---|
| **A. Set by set** (as in K7) | import a set, convert, build its gaps, next set | coherent sets for the simulator; proven in K7 | orders work by release, not by value; every set re-meets the same gaps; the 2020s' structural gaps arrive in random order |
| **B. Constructs first** | build the top constructs, then convert what they unlock | fewer failed attempts | unlock estimates from a sample are noise below the top few (§7); delays the 17,500 cards that need no construct |
| **C. Census first, by era (recommended)** | attempt every card without a certain gap once, era by era; build constructs between waves; retry blocked cards when their gaps close | converts the bulk early; every blocked attempt produces a gap label, so the build order sharpens with real data; highest-yield eras first keep failures cheap | ~44M tokens of blocked attempts (§9); sets are complete only at the end |
| **D. Model first** | train or prompt a triage model to predict coverage, convert only predicted-playable cards | cheaper attempts | the backtest showed text features can't tell what the engine supports (slot predictor recall 68–87%, precision 21–32%); the review agreed: invest nothing in predicting coverage |

C wins because the probe measured what decides between B and C (K8 §5): about 70% of the cards
without a certain gap need no construct, and a blocked attempt costs the same as a successful
one (about 5,800 tokens) while yielding the data B would have to guess. A's coherence is still
available: `tcg set SET` reports any set's status at any time, and a set can be finished on
purpose when the simulator needs it.

## 4. Before the first wave: entry conditions

### 4.1 The renderer (K8 T8)

- **What:** each IR construct gets an English template in Oracle style; a card's IR renders to
  text, normalized like `oracle-analysis.py` (names → ~, numbers, mana) and diffed against the
  card's Oracle text, ability by ability. A mismatch is a review item, not an error: some
  templates are paraphrases.
- **Why:** the defects of §2.3 were well-typed cards and constructs that meant something
  different from the text. The compiler can't see that; a renderer can, for every card, every
  time.
- **Acceptance:** renders all 1,231 converted cards; the mismatches are reviewed; the
  false-playable rate is measured. **Stop threshold (review): more than 2–3%.**
- **Order:** start with the constructs that the most cards use (`scripts/constructs.py` gives the
  usage counts: 386 constructs, 78 used by one card only).

### 4.2 Invariant spikes (K8 T9)

Each spike is time-capped and ends in a **failing test and a diff estimate** (files, constructs,
existing cards affected). Ranked by blast radius: a change confined to the kernel costs the same
at any card count; a change to the language surface or a construct's meaning grows with every
card converted on it.

| Invariant the kernel assumes | Breaks it (CR) | Corpus | Example cards (most played first) |
|---|---|---:|---|
| One object is one card with one face | split cards (709), adventures (716), modal double-faced cards (712), flip (710), meld (713), mutate (702.140), prototype (719), prepare (723) | 123 / 150 / 98 / 19 / 21 / 34 / 19 / 72 | Dusk // Dawn; Midgar, City of Mako; Sink into Stupor; Gemrazer; Steel Seraph |
| A permanent's rules come from its card | sagas (715, lore counters, chapters), classes (717), levelers (711) | 194 / 34 / 25 | Urza's Saga; Wizard Class; Joraga Treespeaker |
| A player sees only their own hidden information | controlling another player (724): decisions already go to the controller (724.1); what the controller may see (724.4) doesn't | few | Mindslaver-like cards |
| The turn structure is fixed | extra turns (500.7), extra combats and phases (500.8); ending the turn (725) is already implemented | 59 / 46 | Final Fortune; Aggravated Assault |
| Characteristics come from layers 1–7 as implemented | text-changing effects (layer 3, 612) | 13 | Exchange of Words |
| One game | restarting the game (728), subgames (730) | 1 | Karn Liberated (quarantined) |
| Two players | removed (800–803; commits `46519c4`, `533ef0d`, `5c4b5d7`) | — | open: team variants, range of influence (801) |
| The game has no command-zone permanents from outside | Commander (903): the command zone, commander tax, designation | 239 mention "commander" | Command Tower; Arcane Signet |

Two assumptions the review asked about are already handled and need no spike: ending the turn
(725, implemented) and backing out of a cast whose payment fails (rollback scopes, v0.5 Q2). The
two-player assumption was the first one found and is removed; its open parts are in the CR notes
of 800.4.

### 4.3 Provenance in card files (K8 T11)

Each `.card` records the hash of the Oracle text it was converted from and the version of each
construct it uses. When a construct's meaning changes, every card using it is flagged for
re-review; when Scryfall's Oracle text changes (errata), the card is flagged for re-conversion.

### 4.4 Derived state encoding

Today each recorded fact needs a hand-written encoding line and, often, a golden re-pin (three
times on the day of the probe). The encoding should be derived from the state's types, so
adding a fact is one field.

### 4.5 Card layout for scale (K8 T2)

`cards/{oracle,raw,rulings}/<first letter>/…` and sets in folders, before the bulk write; every
reader walks subdirectories.

### 4.6 Effort ledger (K8 T7)

Per construct: the kernel and language lines changed, tests added, time, and the cards it
unlocked. Without it the forecast of §9 is a guess.

## 5. The wave cycle

**Roles.** The *coordinator* (a Claude Code session) runs the tools, launches agents, builds
constructs, merges gaps and reports. *Conversion agents* convert batches and may not change the
language. A *reviewer agent* reviews samples it didn't produce. The *owner* decides the order,
the thresholds, and anything §13 lists.

**One wave, step by step.**

1. **Plan.** Pick the cards (a census slice, or the cards a new construct unblocks) and the
   constructs to build. Record the plan in the wave's report.
2. **Build constructs.** For each: the general construct named after the rules concept, with CR
   notes (`cargo cr annotate`), a mechanism test that fails before and passes after, a renderer
   template, and the effort ledger row. Kernel changes keep two-player and n-player behaviour
   tested (the property tests run 2–6 players).
3. **Convert.** Batches of about 20 similar cards (`scripts/probe.py`'s batching, generalized),
   with the probe's prompt rules: every gap of a blocked card named by registry id (masking),
   claims that a part composes compile-tested in scratch, `tcg check` including printed fields
   on every file, the batch's own cards excluded from a second run's searches.
4. **Check.** The renderer on every new card; 10% of batches converted twice; a random review
   sample (§8); the full gate (tests with 150 random games, clippy, `cargo cr check`, golden
   native == wasm, bench).
5. **Merge.** New gaps into `cards/gaps.tsv` with patterns and corpus counts; every merge
   decision into `cards/gap-aliases.tsv`; the agents' doubts into the review list.
6. **Re-estimate.** `scripts/corpus-estimate.py`: playable share, discovery curve per era,
   defect rate, cost per card; revise the order.
7. **Report.** One page per wave: cards converted, blocked, gaps new and closed, defects, cost,
   the next wave's plan.

## 6. The wave plan

**Wave 0 — entry (§4).** Renderer, spikes, provenance, derived encoding, layout, ledger. No bulk
conversion.

**Census waves** (cards with no certain gap; tokens at 5,843 per attempt):

| Wave | Era | Cards | Expected playable | Expected blocked | Tokens | Of which blocked attempts |
|---|---|---:|---:|---:|---:|---:|
| C1 | 2003–2009 | 3,631 | ~3,080 (85%) | ~550 | 21M | 3M |
| C2 | 2015–2019 | 4,022 | ~3,150 (78%) | ~870 | 24M | 5M |
| C3 | 2010–2014 | 2,380 | ~1,830 (77%) | ~550 | 14M | 3M |
| C4 | 1993–2002 | 5,400 | ~3,890 (72%) | ~1,510 | 32M | 9M |
| C5 | 2020–2026 | 9,887 | ~5,620 (57%) | ~4,270 | 58M | 25M |
| | **total** | **25,320** | **~17,570** | **~7,750** | **148M** | **44M** |

Each census wave is cut into slices of about 1,000 cards (50 batches), so the cycle of §5
(check, merge, re-estimate) turns often and a bad slice stops the wave early.

**Construct waves** run between census slices, in the order of §7. After each, the blocked cards
whose gaps have all closed are retried (a retry wave).

## 7. Build order

The order is by **cards unlocked per unit of kernel work**. Cards unlocked are measured;
kernel work isn't yet (§4.6), so the first waves use the counts and the coordinator's judgement
of size, and the ledger replaces the judgement as it fills. The order is redone after every
wave; beyond the first 20–30 constructs it is noise (review).

### 7.1 Certain gaps, by exact corpus counts

Cards for which the gap is the only certain gap, times the probe's 68% (58–77%):

| # | Construct | CR | Expected unlocked | Notes |
|---:|---|---|---:|---|
| 1 | Hybrid mana symbols | 107.4e, 202.2d | ~360 (300–400) | the cost model, paying, colors, mana value, auto-pay; devotion (61 cards) depends on it; Phyrexian mana (107.4f) was the first step |
| 2 | Cycling and its variants | 702.29 | ~250 | an ability activated from the hand; the cycle trigger (87 cards) with it |
| 3 | Kicker, multikicker | 702.33 | ~170 | an optional additional cost and "if kicked"; times kicked |
| 4 | Morph, megamorph, disguise | 702.37, 702.168 | ~130 | face down exists; the turned-face-up trigger (119 cards) with it |
| 5 | Sagas | 715 | ~120 | spike first (§4.2): lore counters, chapter abilities, sacrifice |
| 6 | Partner and Commander | 702.124, 903 | ~120 + | the command zone, commander designation (39 cards), "can be your commander" (32) |
| 7 | Crew and Vehicles | 702.122 | ~105 | |
| 8 | Ward | 702.21 | ~95 | a triggered keyword: counter unless its cost is paid |
| 9 | Adventures | 716 | ~95 | spike first: one card, two characteristics sets |
| 10 | Devoid, convoke, affinity, prowess, cumulative upkeep, goad, suspend, madness, unearth, foretell, explore, echo | various | 30–65 each | mostly small keywords; several compose in the prelude (the agents proposed prowess, adapt and affinity as compositions) |
| 11 | Modal double-faced cards, split cards | 712, 709 | ~57, ~33 | the same spike as adventures |

### 7.2 Prose gaps, by recurrence

Seen on 3 or more probe cards, with their patterns' corpus counts: the Nth event each turn (8
cards; 93 by pattern), cast from a zone (5), turned face up (4; 119), reflexive triggers (4;
365), the monarch (3; 63), copies with exceptions (3; 213), Commander designation (3; 39),
a spell's own cast trigger (3; 88), card types among cards (3; 85). The census will sharpen
this list more than anything else; it is the main reason the census comes first.

### 7.3 Dependencies

Devotion after hybrid; ward and other "unless pays" keywords share the payment machinery;
adventures, split and modal double-faced cards share the object-model spike; the cycle trigger
after cycling; the turned-face-up trigger with morph; the monarch and initiative with
designations.

## 8. The quality system

| Layer | Catches | Runs |
|---|---|---|
| Compiler and capability gate | malformed cards, unknown forms, rejected forms (with the rule named) | every card |
| `tcg check` printed fields | loyalty, power/toughness, mana cost against the raw file | every card |
| Renderer (§4.1) | a well-typed card that says something else | every card |
| Mechanism tests | a construct that behaves wrongly | every construct |
| Random games, 2–6 players | crashes, card conservation, termination, replays | every commit |
| Double conversion | instrument error (agents disagreeing) | 10% of batches |
| Review sample | what the rest misses; the defect rate | every wave |
| Simulator play | interaction and labels | sets finished on purpose |

**Review sample size.** The first sample's rate (10%, 2 of 20) is above the 2–3% threshold.
Until the renderer runs, review 20 random new playable cards per wave and fix every defect at its
construct. Once it runs, size the sample to bound the residual rate: with zero defects found, 150
cards bound it under 2% at 95% confidence.

## 9. Forecast

| | Low | Expected | High |
|---|---:|---:|---:|
| Census tokens | 140M | 148M | 160M |
| Retries after constructs | 30M | 45M | 70M |
| Certain-gap cards (converted after their constructs) | 35M | 41M | 50M |
| Reviews, double runs | 10M | 20M | 30M |
| **Conversion total** | **~215M** | **~255M** | **~310M** |
| Constructs | 215 certain + at least 352 prose; effort unmeasured (§4.6) | | |

At about 15 agent-seconds per card, conversion is about 130 agent-hours, in parallel. The
constructs decide the calendar; the forecast will be redone once the ledger has data from the
first construct wave.

**The tail.** About two thirds of the gaps in a new card are unseen ones. The last few percent
of the corpus will cost one construct for a handful of cards each. A construct that would serve
one card leaves that card gapped or quarantined (`docs/corpus/problematic-cards.md`), by
decision, with the reason recorded.

## 10. Risks

| Risk | Signal | Response |
|---|---|---|
| A wrong construct spreads to thousands of cards | renderer mismatches, review defects concentrated on a construct | provenance flags its users; fix once, re-review the flagged cards |
| The object model can't take multi-face cards without rewriting cards | the §4.2 spike | redesign before the 2020s census (C5) |
| The 2020s' gap rate doesn't fall | discovery curve flat over two C5 slices | re-plan C5 around its structural constructs; consider quarantining sub-families |
| Agents drift (prompt or model changes) | double-run agreement falls | stop the wave; recalibrate on a known batch |
| Oracle errata | provenance hash mismatch | re-convert the flagged cards |
| Costs exceed the forecast | ledger, `costs.tsv` | re-plan after each wave |
| Performance degrades as the pool grows | the bench | profile; derived caches |

## 11. Out of scope

- Cards outside `legal:commander OR restricted:vintage` (un-sets, Shahrazad, …).
- Cards quarantined by decision (`docs/corpus/problematic-cards.md`: Karn Liberated, Bludgeon
  Brawl, …), revisited only on purpose.
- The team variants (807–811) and limited range of influence (801), until decided.
- Digital-only mechanics (seek, perpetual, …) as they appear: by decision when met.

## 12. Stop and redesign if

- the renderer or a review finds more than 2–3% false-playables among converted cards;
- double-run agreement falls under kappa 0.6, or gap ids under 70%;
- a spike shows the object model can't express one card with several faces, or one permanent
  made of several cards, without changing existing card files;
- the discovery curve doesn't fall over two waves of the same era once their constructs are
  built;
- kernel lines per 100 cards, on a 2020s wave, return to SOM levels (about 680).

## 13. Decisions for you

1. **Entry conditions (§4):** all of them before the first census wave (recommended: the
   defects of §2.3 say checks first), or start C1 with the renderer in progress.
2. **Census order (§6):** highest yield first (recommended), or the 2020s first (most cards and
   Commander's era, but the highest failure rate before any construct exists).
3. **Commander as a format** (command zone, designation, partner, color identity, 903): in the
   first construct waves (recommended: the corpus is Commander-legal) or later.
4. **Review threshold:** the review's 2–3% false-playables, or another figure.
5. **Forge and XMage data** (K8 T12), as analysis input only and scored by the backtest: build it
   in wave 0 (it may sharpen the prose order before the census does), or skip it.
6. **Sets in the simulator:** finish a set on purpose when the simulator needs one (recommended),
   or keep set completeness as a secondary goal of every wave.
