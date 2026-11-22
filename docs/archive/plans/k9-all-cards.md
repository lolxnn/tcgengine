# Plan: K9, all of Magic — revision 3

Status: **draft for decision** (2026-11-20). The strategy for the rest of the project: how about
31,500 more Oracle cards become playable or are rejected with a named gap, and when the work is
done. Revision 3 takes in the second outside review (`docs/archive/opinions/k9-fable.md`, of
`docs/archive/k9-briefing.md`) and the coordinator's assessment of it, and corrects the numbers of
revision 2, which mixed two versions of the certain-gap detector.

Sources: K8's measurements (`docs/archive/plans/k8-corpus-analysis.md`, `cards/probe/`,
`scripts/corpus-estimate.py`); the reviews (`docs/archive/opinions/corpus-strategy-fable.md`,
`docs/archive/opinions/k9-fable.md`).

**How to read it.** §1 is the decision. §2 is what we know. §3 is what changed since revision 2
and why. §4 compares the options. §5–§11 are the plan, in the order it runs. §12–§15 are
stopping, risks, scope and the decisions that are the owner's.

## 1. The decision

K9 converts the corpus by **census, in slices**, building constructs between slices. Three
things change from revision 2:

1. **Measure before committing (phase M, §5).** Build about ten constructs and retry the cards
   they unblock; measure the renderer's recall by mutation; backtest Forge's card data. These
   settle the largest unknowns (construct effort, whether gap lists are complete, whether the
   renderer works, whether prose gaps can be counted corpus-wide) before the plan's numbers are
   trusted.
2. **Attempting is separated from accepting (§6).** Conversion attempts start right away and
   produce gap data; their files are held as *candidates*. A candidate becomes *accepted* (in the
   pool, the simulator, the counts) only when the acceptance checks exist and pass.
3. **The quality system aims at construct behaviour (§9)**, where the probe found most defects,
   while keeping card-level checks, which the newest defects show are still needed. And K9 gets
   a **finish line**: a coverage figure plus a published quarantine list, under an explicit rule
   (§11).

## 2. What we know

### 2.1 The corpus and where we stand

- Corpus `legal:commander OR restricted:vintage`: **32,659** Oracle cards. *(2026-11-20: the
  scope is now `game:paper (legal:vintage OR restricted:vintage)`, 32,495 cards: 187 un-cards and
  digital-only cards out, 23 cards banned in Commander but legal in Vintage in. The figures below
  were measured on the earlier scope.)* Playable: 1,231 card
  files (the five K7 sets, the probe's playable cards) and vanilla and basic cards. Remaining, by
  the corpus store: **31,497** (the store predates the probe's second half; about 100 of these
  are already converted).
- **Certain gaps** (current detector: layouts, keywords, mana symbols, card types): **7,045
  cards**, 215 gaps; the top 25 cover 49% of their occurrences, the top 100 81%.
- **No certain gap: 24,452 cards.** By era: 1993–2002 5,373; 2003–09 3,297; 2010–14 2,337;
  2015–19 3,913; 2020s 9,532.
- **About 2,000 new Oracle cards a year** (1,927 first printed in 2025, 2,530 in 2026), almost all
  in the hardest stratum.

### 2.2 The probe, with the current detector

The 405 sample cards, classified by today's detector (311 with no certain gap, 94 with one; 9 of
the original probe A cards now have a certain gap: hybrid, energy, battle, untap):

| Measure | Value |
|---|---|
| No certain gap, playable today | **71.3% ± 4.9%**, about 17,400 cards |
| … by era | 1993–2002 72% (60–81), 2003–09 87% (74–94), 2010–14 79% (62–90), 2015–19 83% (70–91), **2020s 59% (50–67)** |
| Certain-gap cards with no other gap | **69%** (59–78%) |
| Remaining corpus playable with today's language, once converted | **about 55%** |
| **Popular cards** (EDHREC top 5,000) | **24 of 59 playable (41%)**: harder than average |
| Prose gaps | 99 seen, at least 352 in the corpus (Chao2, a lower bound, unstable at 78 seen once and 12 twice) |
| A prose gap in a new card is unseen | about 68% (Good–Turing from half 1, observed 68% in half 2) |
| Cost of an attempt | about 5,843 tokens |

### 2.3 Defects, by where they live

Everything found from the probe until now, with the check that would catch each kind:

| Level | Defects | Would catch it |
|---|---|---|
| **Construct behaviour** (the kernel does the wrong thing behind a correct card) | subtypes wiped by a creature type (205.1a); morbid ignoring dead tokens, revolt reading the owner (608.2h); "same name" reading printed names (201.2); cost discards not discards (701.9a); "once each turn" ignoring the granting object (603.2h) | conformance tests across axes (§9.2); not the renderer |
| **Composition** (the agent picked a form that means something slightly different) | six cards targeting only players; Lightning Blow's "next upkeep"; five cards putting counters one at a time instead of at once (found by comparing two runs' compiled IR) | the renderer; comparing two independent runs' IR; lints (§9.4) |
| **Card data** | Tezzeret without starting loyalty | `tcg check`'s printed-field comparison (done) |
| **Silent acceptance** (the compiler accepted a form the kernel ignores) | counters with unimplemented rules; triggers in zones never listened to | an allowlist gate (§9.3) |

A random review of 20 cards found 2 defects (10%, interval 3–30%); comparing the compiled IR of
the 45 cards both runs of four doubled batches called playable found 4 that compile differently,
2 of them wrong in the pool, and the same pattern in 3 more cards. **Agreement on verdicts
(kappa 1.00) was blind to all of this.**

### 2.4 What we don't know

The effort of a construct; whether a batch's "every gap named" lists are complete (the unlock
order rests on it, and it has never been tested by building the gaps and retrying); whether the
discovery curve falls once constructs exist; the renderer's recall; the defect rate at scale;
how the 2020s behave under construction.

## 3. What changed since revision 2, and why

| Revision 2 said | Revision 3 says | Because |
|---|---|---|
| 25,320 cards with no certain gap, 69.7% playable | 24,452, 71.3% | two detector versions were mixed (review §6); the probe drew only unconverted cards |
| The renderer is the check that scales | the renderer covers composition; construct behaviour needs conformance tests | the review (§1): most defects were behind correct card files; confirmed by §2.3 |
| Agreement measured by kappa | agreement measured by compiled IR; second runs by a different model or prompt | kappa 1.00 coexisted with a 10% defect rate; IR comparison found 5 defects at once; same-model runs share their blind spots |
| All entry conditions before the first wave | attempts start now, acceptance waits for the checks | attempts need no checks to produce gap data (review §3) |
| Census by yield, 2020s last | one 2020s slice first, for information, then yield order | the 2020s carry the stop criteria and most of the risk (review §3); yield order still pays because constructs built between slices lower later failure rates |
| Stop at 2–3% false-playables | thresholds per check, with an action for every count | the old threshold fired in slice 1 against today's 10% and had no action for 1–8 defects (review §2) |
| No finish line | coverage plus a published quarantine list, by rule | under exact-or-nothing the tail never ends by itself; about 2,000 cards arrive a year (review §2) |
| Spikes on eight invariants | a revised list (§7.2) | review §5; several of its additions are already partly handled |

**Where the review was not taken as written.** (1) Card-level checks stay: the composition
defects of §2.3 are card-level, and at 30,000 agent-written cards they will grow. (2) The
allowlist gate is taken in a lighter form (§9.3): an exact (node × context) coverage gate would
be heavy infrastructure and could block thousands of correct cards. (3) "Total failed attempts
are the same in any order" holds only if nothing is built between slices; the conclusion (one
2020s slice early) is kept, the reasoning isn't. (4) The Forge backtest is run, but as a
hypothesis: Forge's scripts describe Forge's mechanisms, and mapping them to this engine's gaps
needs a crosswalk trained on our labelled cards.

## 4. The options

| Option | Verdict |
|---|---|
| A. Set by set | rejected: orders by release date; sets re-meet the same gaps |
| B. Constructs first | rejected as the main mode: unlock estimates from the sample are noise below the top few; used in phase M for ten constructs |
| **C. Census in slices, attempting separated from accepting** | **recommended** |
| D. Predict coverage from text | rejected: the backtest showed text can't (recall 68–87%, precision 21–32%); Forge's data is tested as a structured predictor, not text |

## 5. Phase M: measure before committing

Three experiments and one tool, each with what it decides.

| Experiment | What | Decides |
|---|---|---|
| **M1. Ten constructs, then retry** | build about ten constructs that together close **every** named gap of some probe-blocked cards, mixing kinds: a cost-parser change (hybrid mana), prelude compositions (cycling, prowess), kernel features (reflexive triggers, the turned-face-up trigger), a layout (sagas or adventures, after its spike). Record each in the effort ledger; retry their blocked cards | the effort per construct (the calendar); whether gap lists were complete (cards that stay blocked after all their named gaps close mean they weren't); whether churn stays low (§11) |
| **M2. Renderer recall by mutation** | build the renderer for the constructs the most cards use; seed mutations into the 1,231 cards (you/owner/controller, target/each, may/must, durations, creature/permanent, one event vs a loop); count the mutations it flags and its false alarms on unmutated files | whether the renderer can be an acceptance check, and at what measured recall |
| **M3. Forge backtest** | read Forge's card scripts as structured fields; train a crosswalk on our ~1,600 labelled cards; score it with the existing backtest | whether prose gaps can be counted corpus-wide (what option B lacked); if not, it is dropped |
| **M4. IR comparison of double runs** | done (§2.3) | adopted as the agreement measure |

**M3, done (2026-11-20, `scripts/forge-survey.py`, report in `target/corpus/forge-survey.md`).**
Forge scripts 32,620 of the 32,659 corpus cards, with a different decomposition: 661 coarse
features (182 effect types, 126 trigger modes, 79 static modes, 34 replacement events, 240
keywords), and about 5,700 once the parameter names are counted, where much of the meaning
lives; ours is 386 finer constructs. As a predictor of our blocked cards it is **no better than
our own text analysis**: on the probe's half 2 cards with no certain gap, recall 64% and
precision 46%, against 87% and 47% for the text-slot predictor on the same split. (The text
predictor's earlier 21–32% precision came from a backtest with far fewer known cards.) Its use is
narrower: where Forge has a dedicated mechanism, it counts our gaps independently, and the counts
agree closely (turned face up 121 against our 119, the monarch 61/63, rolling dice 89/89,
skipping steps 18/18, extra turns 56/53, voting 33/35), which validates the agents' patterns;
reflexive triggers differ (292 against 365), so that pattern over-counts. **Decision: Forge stays
a cross-check of gap counts, not a predictor.** Its files stay in `target/` (GPL), never in the
repository, never read by conversion agents.

Phase M also runs **one census slice of about 1,000 2020s cards**, as attempts (§6): the era's
gap rate and structure measured early.

## 6. Attempting and accepting

- An **attempt** converts a card under the probe's rules; its output is a **candidate** file
  (`cards/candidate/…`) or a blocked record with every gap named. Attempts need only the
  compiler and `tcg check`; they start in phase M.
- A candidate is **accepted** (moved to `cards/oracle/`, entering the pool, the simulator and the
  counts) when it passes the acceptance checks of §9 that exist at that time, and is re-checked
  when a new check comes online.
- A construct that changes meaning flags the accepted cards using it back to candidate (§8.3).

## 7. Entry conditions for acceptance at scale

### 7.1 Infrastructure

1. **Conformance tests across axes (§9.2)**, for the constructs most cards use.
2. **The renderer**, with recall measured by M2.
3. **Provenance in card files**: the Oracle text hash, and **two version numbers per construct**:
   a *meaning* version (a change flags the cards for review) and an *implementation* version (a
   fix doesn't: otherwise one fix to a common construct flags thousands of files, review §1).
4. **Derived state encoding**: a new recorded fact is one field, not a hand-written encoding line
   and a golden re-pin.
5. **Card folders split for scale**, before the bulk write.
6. **The effort ledger**, filled by M1.

### 7.2 Invariant spikes

Each time-capped, ending in a failing test and a diff estimate; ranked by blast radius (a change
to the card file format or to a construct's meaning is the most expensive). The multi-face spike
is the one that can change the file format, so it comes first.

| Invariant | Breaks it | State today |
|---|---|---|
| One object is one card with one face | split (709), adventure (716), modal double-faced (712), flip, meld, mutate, prototype, prepare | transform cards work; the others are gated |
| A permanent's rules come from its card | sagas (715), classes (717), levelers (711) | gated |
| Visibility | face-down permanents and spells, face-down exile you may look at, secret simultaneous choices | per-object, per-player knowledge exists (`known_to`); face-down exile exists; secret choices don't |
| Mana carries provenance and riders | snow mana, "spend only…", "if mana from a Treasure was spent", colours spent, mana that doesn't empty | units remember their source and spending restrictions exist; colours spent, source-type conditions and non-emptying mana don't |
| Objects from outside the game, non-card objects | wishes, companion, lessons, dungeons, the Ring | gated (the outside-the-game gap: 53 cards) |
| Continuous effects off the battlefield and on rules | abilities granted to cards in hand or graveyard, effects on players and game rules | partial; the "triggers in zones never listened to" hole shows this area is soft |
| The card-name universe | "choose a card name" over cards the engine doesn't implement | names come from the pool |
| Termination and number bounds | mandatory loops, doubling past fixed-width integers, across platforms | declared limits end a game in a draw (v0.5 §5.12); overflow in doubling not audited |
| The turn structure is fixed | extra turns (500.7), extra combats and phases (500.8) | ending the turn (725) works |
| Characteristics from the implemented layers | text-changing effects (612) | not implemented |
| Damage assigned by its controller | banding (702.22) | a quarantine candidate |
| Commander as a format | the command zone, commander tax, designation, partner, colour identity (903) | spike now (the review): it exercises a zone-change replacement, a cost increase and cast-from-a-zone, already a top prose gap |

Dropped from revision 2: "one game" (restarting is only Karn Liberated, quarantined; subgames
only Shahrazad, outside the corpus). Already handled: ending the turn, backing out of a failed
cast, two players.

## 8. The wave cycle

### 8.1 Roles

The **coordinator** runs the tools, launches agents, builds constructs, merges gaps and reports.
**Conversion agents** attempt batches and may not change the language. **Second-run agents**
use a different model or a different prompt from the first run, so their errors aren't shared.
A **reviewer agent** reviews samples it didn't produce. The **owner** decides order,
thresholds, quarantine and anything in §15.

### 8.2 One slice (about 1,000 cards)

1. **Plan:** the cards, and the constructs to build first.
2. **Build constructs**, each with: CR notes; a conformance test across the axes of §9.2 that
   fails before and passes after; a renderer template; a ledger row; lints for the trap it
   invites, if any (§9.4).
3. **Attempt** in batches of about 20 similar cards, with the probe's rules. Required outputs per
   batch: every gap of a blocked card by registry id; scratch proofs of composable parts; the
   agent's **doubts**, which feed the review list and the conformance tests.
4. **Check and accept:** the checks of §9; candidates that pass are accepted.
5. **Merge** new gaps (decisions recorded in `cards/gap-aliases.tsv`).
6. **Re-estimate:** shares, the discovery curve, defect rates by level, churn, cost, throughput
   against inflow.
7. **Report** one page.

### 8.3 Retries and flags

After each construct, the blocked cards whose gaps have all closed are retried. A card that stays
blocked after all its named gaps close is counted: it measures the completeness of gap lists.

## 9. Quality system

### 9.1 By defect level (§2.3)

| Level | Checks |
|---|---|
| Construct behaviour | conformance tests (§9.2); Scryfall rulings as test sources; the agents' engine doubts as tests |
| Composition | the renderer; IR comparison of double runs; lints |
| Card data | `tcg check` printed fields |
| Silent acceptance | the allowlist gate (§9.3) |
| Everything | random games, 2–6 players with concessions; the review sample |

### 9.2 Conformance tests across axes

The construct-behaviour defects fall on a few axes: **token vs card; owner vs controller;
printed vs current characteristics; cost vs effect; which object granted an ability; on the
battlefield vs last known information.** A generic harness runs each selector, condition and
trigger pattern across these axes, so one harness covers many constructs. Built first for the
constructs most cards use (`scripts/constructs.py` has the counts); a construct used at scale
must have one.

### 9.3 The allowlist gate (light form)

Coverage is tracked per construct: which contexts (zone, object kind, event kind) its tests
exercise. A construct with no test in a context an accepted card uses is flagged, and the card
stays a candidate until a test covers it. This is the review's allowlist idea at the granularity
of constructs rather than every (node × context) pair.

### 9.4 Lints

Some defects are better prevented than detected. The counter-loop defect exists because the
language offers two ways to write "on each creature" that differ subtly. Lints flag known traps
(a `for-each` around one verb that takes a set; a delayed trigger on "the next step" where the
text says "next turn"), and where possible the right form becomes the only easy one.

### 9.5 Review and double runs, with actions

- **Double runs:** 10% of batches, second run by a different model or prompt; compared by
  compiled IR. Every IR difference is resolved (equivalent, or one side wrong) before the batch's
  cards are accepted.
- **Review sample:** 20 random accepted cards per slice, by a reviewer agent. Actions by count:
  0 defects: continue; 1–2: fix each at its root (construct, lint or card) and continue; 3 or
  more: stop the slice, find the shared cause, re-check the slice's accepted cards. The rate is
  tracked across slices with its interval; acceptance at scale needs the cumulative rate under
  the threshold of §12 with its upper bound.

## 10. The wave plan

**Phase M** (§5), with the 2020s slice of about 1,000 cards as attempts.

**Census** of the cards with no certain gap, in slices of about 1,000, by expected yield; each
era's figures are by the current detector:

| Era | Cards | Expected playable now | Tokens | Of which failed attempts |
|---|---:|---:|---:|---:|
| 2003–2009 | 3,297 | ~2,860 (87%) | 19M | 3M |
| 2015–2019 | 3,913 | ~3,260 (83%) | 23M | 4M |
| 2010–2014 | 2,337 | ~1,850 (79%) | 14M | 3M |
| 1993–2002 | 5,373 | ~3,870 (72%) | 31M | 9M |
| 2020–2026 | 9,532 | ~5,590 (59%) | 56M | 23M |
| **total** | **24,452** | **~17,440** | **143M** | **42M** |

Expected playable rises as constructs are built between slices; the table is today's language.
Certain-gap cards (7,045) are attempted when their constructs exist.

**Popularity.** Popular cards are harder (41% of the sample's EDHREC top 5,000 are playable).
Within each slice, cards are not reordered by popularity; but the build order (§11) may weigh a
construct's popular cards if the owner decides so (§15).

## 11. Build order and the finish line

### 11.1 Order

By cards unlocked per unit of kernel work, costs put on the **mechanism** (one mechanism often
closes several gaps), revised after every slice; beyond the top 20–30 it is noise. Today's top,
by exact corpus counts times 69%: hybrid mana (~360 cards), cycling (~255), kicker (~170), morph
(~125), sagas (~120), partner and Commander (~120 and more), crew (~105), ward (~95),
adventures (~95). Recurring prose gaps: the Nth event each turn, cast from a zone, turned face
up, reflexive triggers, the monarch, copies with exceptions, the Commander designation, a
spell's own cast trigger, card types among cards. Dependencies: devotion after hybrid; the
multi-face layouts after their spike; the cycle trigger with cycling; the turned-face-up trigger
with morph.

### 11.2 The finish line

K9 is **done** when every corpus card is accepted or listed, with its reason, in a **published
quarantine list**, and the coverage figure is reported. The quarantine rule (thresholds for the
owner, §15): a gap is quarantined when its construct would unlock fewer than *k* cards and isn't
a composition of existing constructs, or would cost more than *x* (kernel lines or days, from
the ledger); each quarantined card names its gap. The list is reviewed when a construct built
for other reasons would close a quarantined gap. Without this rule, "done" and "stalled" look the
same.

### 11.3 Inflow and churn

- **Inflow:** about 2,000 new cards a year. Construct and conversion throughput, per slice, is
  reported against it; K9 is sustainable only if accepted cards per month exceed new cards per
  month.
- **Churn:** per construct added, how many existing constructs and accepted card files changed.
  It is the direct measure of whether composition holds as the vocabulary grows from 386 to
  1,000 and more.

## 12. Stop and redesign if

| Criterion | Measured on | Action |
|---|---|---|
| Review sample: cumulative defect rate's upper bound stays above 3% after phase M's fixes | the slices' review samples | stop acceptance; root-cause by level (§9.1) |
| IR differences between double runs that are real defects exceed 5% of double-run cards | each slice's double runs | stop the slice; find the shared cause |
| Cards still blocked after all their named gaps close exceed 10% of retries | retries (§8.3) | the gap lists aren't complete; fix the agents' rules before trusting the order |
| The discovery curve (new kernel-touching gaps per 100 cards) doesn't fall over three consecutive slices of the same era, once their constructs are built | slices | re-plan that era; consider quarantining sub-families |
| Churn per construct rises over three slices | the ledger | composition is breaking down: redesign the constructs concerned |
| Accepted cards per month below inflow for three months | throughput | re-plan scope or capacity |
| The multi-face spike shows existing card files must change | the spike | redesign before the 2020s census |

## 13. Risks

| Risk | Signal | Response |
|---|---|---|
| A wrong construct spreads | conformance failures, review defects on one construct | meaning-version flags its users; fix once, re-check |
| Agents share a blind spot | double runs agree but the review finds defects | different model or prompt for second runs |
| The gap lists are incomplete | retries stay blocked (§12) | fix the masking rule; re-attempt |
| The 2020s don't converge | discovery curve, phase M's slice | re-plan C5; quarantine sub-families |
| Inflow outruns throughput | §11.3 | scope or capacity |
| Oracle errata | the provenance hash | re-attempt the card |
| Performance as the pool grows | the bench | profile; derived caches |

## 14. Out of scope

Cards outside the corpus; quarantined cards (Karn Liberated, Bludgeon Brawl, and those the rule of
§11.2 adds); team variants and limited range of influence until decided; digital-only mechanics,
by decision when met.

## 15. Decisions for the owner

1. **Phase M as described** (ten constructs and retries, renderer recall, Forge backtest, a 2020s
   slice) before committing to the census (recommended).
2. **The quarantine rule's thresholds** *k* (cards a construct must unlock) and *x* (cost) (§11.2).
3. **Second runs by a different model or prompt** (recommended) or the same.
4. **Popularity** in the build order: none (as now), or weighting constructs by their popular
   cards (EDHREC rank).
5. **Commander**: spike in phase M (recommended), build by unlock rank.
6. **Forge data** for analysis only, never code (M3; Forge is GPL-licensed).
7. **Sets in the simulator:** finished on purpose when needed (recommended).
